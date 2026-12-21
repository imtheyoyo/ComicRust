//! Serveur HTTP minimal (transport MCP « Streamable HTTP » sans flux SSE) et
//! client utilisé par la passerelle stdio.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use super::protocol::Server;
use crate::garde_mcp;

/// Taille maximale d'un corps de requête (les messages JSON-RPC d'outils tiennent en quelques Ko ;
/// `eval_js` et `type_text` portent le plus de texte).
const MAX_BODY: usize = 1024 * 1024;
/// Longueur maximale d'une ligne de requête ou d'en-tête (octets, fin de ligne comprise).
const MAX_LIGNE: u64 = 8 * 1024;
/// Nombre maximal d'en-têtes d'une requête.
const MAX_ENTETES: usize = 64;
/// Nombre maximal de connexions simultanées ; au-delà, réponse 503 puis fermeture. Les clients MCP
/// habituels n'en ouvrent qu'une ou deux.
const MAX_CONNEXIONS: usize = 8;
/// Délai de lecture d'une connexion : une connexion muette ou trop lente libère son emplacement.
const DELAI_LECTURE: Duration = Duration::from_secs(30);
/// Délai d'écriture de la réponse 503 envoyée aux connexions refusées.
const DELAI_REFUS: Duration = Duration::from_secs(1);

/// Emplacement de connexion occupé. Le compteur est décrémenté à la destruction, quelle que soit la
/// sortie du fil de connexion (fin normale, erreur ou panique).
struct Emplacement(Arc<AtomicUsize>);

impl Emplacement {
    /// Réserve un emplacement, ou `None` si `max` connexions sont déjà actives.
    fn prendre(compteur: &Arc<AtomicUsize>, max: usize) -> Option<Self> {
        // Boucle de comparaison-échange : `fetch_update` a été renommé selon les versions de Rust.
        let mut actuel = compteur.load(Ordering::Acquire);
        loop {
            if actuel >= max {
                return None;
            }
            match compteur.compare_exchange_weak(actuel, actuel + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return Some(Self(compteur.clone())),
                Err(n) => actuel = n,
            }
        }
    }
}

impl Drop for Emplacement {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Boucle d'acceptation : chaque connexion acceptée reçoit un fil et un [`Emplacement`] ; au-delà de
/// `max`, elle est refusée (503) sans bloquer l'écoute.
fn accepter(
    listener: TcpListener,
    max: usize,
    compteur: Arc<AtomicUsize>,
    gestion: Arc<dyn Fn(TcpStream) + Send + Sync>,
) {
    for mut stream in listener.incoming().flatten() {
        let Some(emplacement) = Emplacement::prendre(&compteur, max) else {
            let _ = stream.set_write_timeout(Some(DELAI_REFUS));
            let _ = respond(&mut stream, "503 Service Unavailable", "text/plain", b"trop de connexions", false);
            continue; // `stream` fermé ici
        };
        let gestion = gestion.clone();
        // Si la création du fil échoue, la fermeture (et donc l'emplacement) est détruite.
        let _ = std::thread::Builder::new().name("mcp-conn".into()).spawn(move || {
            let _emplacement = emplacement;
            gestion(stream);
        });
    }
}

/// Lance l'écoute sur 127.0.0.1 ; renvoie l'adresse réelle.
pub fn serve(server: Server) -> io::Result<SocketAddr> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, server.options().port))?;
    let addr = listener.local_addr()?;
    let server = Arc::new(server);
    let gestion: Arc<dyn Fn(TcpStream) + Send + Sync> = Arc::new(move |stream| {
        let _ = handle(stream, &server);
    });
    let compteur = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new()
        .name("mcp-http".into())
        .spawn(move || accepter(listener, MAX_CONNEXIONS, compteur, gestion))?;
    Ok(addr)
}

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

/// Lit une ligne d'au plus [`MAX_LIGNE`] octets ; `Ok(None)` en fin de flux. Une ligne plus
/// longue (sans fin de ligne dans la limite) est refusée : la mémoire reste bornée.
fn lire_ligne<R: BufRead>(flux: &mut R) -> io::Result<Option<String>> {
    let mut brut = Vec::new();
    let n = flux.by_ref().take(MAX_LIGNE).read_until(b'\n', &mut brut)?;
    if n == 0 {
        return Ok(None);
    }
    if brut.last() != Some(&b'\n') && n as u64 >= MAX_LIGNE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "ligne de requête trop longue"));
    }
    Ok(Some(String::from_utf8_lossy(&brut).into_owned()))
}

fn read_request<R: BufRead>(stream: &mut R) -> io::Result<Option<Request>> {
    let Some(line) = lire_ligne(stream)? else { return Ok(None) };
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();
    let mut headers = HashMap::new();
    let mut nb = 0;
    while let Some(h) = lire_ligne(stream)? {
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        nb += 1;
        if nb > MAX_ENTETES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "trop d'en-têtes"));
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if len > MAX_BODY {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "corps trop volumineux"));
    }
    let mut body = vec![0; len];
    stream.read_exact(&mut body)?;
    Ok(Some(Request { method, path, headers, body }))
}

fn respond(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8], keep: bool) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Allow: POST, OPTIONS\r\nConnection: {}\r\n\r\n",
        body.len(),
        if keep { "keep-alive" } else { "close" }
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn handle(stream: TcpStream, server: &Server) -> io::Result<()> {
    stream.set_read_timeout(Some(DELAI_LECTURE))?;
    let mut writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    while let Some(req) = read_request(&mut reader)? {
        let keep = !req.headers.get("connection").is_some_and(|c| c.eq_ignore_ascii_case("close"));
        let json = "application/json";
        // Origine, hôte, jeton (facultatif) et type du corps : voir `crate::garde_mcp`.
        if let Err(refus) = garde_mcp::controler(&req.method, &req.headers, server.options().token.as_deref()) {
            respond(&mut writer, refus.statut, "text/plain", refus.message.as_bytes(), false)?;
            return Ok(());
        }
        let path = req.path.split('?').next().unwrap_or_default();
        if path != "/mcp" && path != "/" {
            respond(&mut writer, "404 Not Found", "text/plain", b"utiliser /mcp", keep)?;
        } else {
            match req.method.as_str() {
                "POST" => match serde_json::from_slice::<Value>(&req.body) {
                    Ok(msg) => match server.handle(msg) {
                        Some(out) => {
                            let body = serde_json::to_vec(&out).unwrap_or_default();
                            respond(&mut writer, "200 OK", json, &body, keep)?;
                        }
                        None => respond(&mut writer, "202 Accepted", json, b"", keep)?,
                    },
                    Err(e) => {
                        let body = serde_json::json!({
                            "jsonrpc": "2.0", "id": null,
                            "error": { "code": -32700, "message": format!("JSON invalide : {e}") }
                        });
                        respond(&mut writer, "400 Bad Request", json, body.to_string().as_bytes(), keep)?;
                    }
                },
                "OPTIONS" => respond(&mut writer, "204 No Content", "text/plain", b"", keep)?,
                "DELETE" => respond(&mut writer, "200 OK", "text/plain", b"", keep)?,
                // Pas de flux d'événements côté serveur.
                _ => respond(&mut writer, "405 Method Not Allowed", "text/plain", b"", keep)?,
            }
        }
        if !keep {
            break;
        }
    }
    Ok(())
}

/// Envoie un message JSON-RPC au serveur ; renvoie (code HTTP, corps).
pub fn post(addr: SocketAddr, token: Option<&str>, body: &str) -> io::Result<(u16, String)> {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
    stream.set_read_timeout(Some(Duration::from_secs(90)))?;
    let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\n{auth}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    Ok((status, body.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lire(brut: &[u8]) -> io::Result<Option<Request>> {
        read_request(&mut BufReader::new(brut))
    }

    #[test]
    fn requete_normale() {
        let r = lire(b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\n\r\n{}").unwrap().unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str(), r.body.as_slice()), ("POST", "/mcp", &b"{}"[..]));
    }

    #[test]
    fn corps_trop_gros_refuse_sans_allocation() {
        let req = format!("POST /mcp HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1);
        assert!(lire(req.as_bytes()).is_err());
        let req = "POST /mcp HTTP/1.1\r\nContent-Length: 99999999999\r\n\r\n";
        assert!(lire(req.as_bytes()).is_err());
    }

    #[test]
    fn ligne_ou_entetes_demesures_refuses() {
        let longue = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(MAX_LIGNE as usize));
        assert!(lire(longue.as_bytes()).is_err());
        let mut req = String::from("GET / HTTP/1.1\r\n");
        for i in 0..=MAX_ENTETES {
            req.push_str(&format!("X-{i}: v\r\n"));
        }
        req.push_str("\r\n");
        assert!(lire(req.as_bytes()).is_err());
    }

    /// Lance une boucle d'acceptation (limite `max`) dont le gestionnaire lit jusqu'à la fermeture
    /// côté client ; renvoie l'adresse et le compteur.
    fn serveur_test(max: usize, panique: bool) -> (SocketAddr, Arc<AtomicUsize>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let compteur = Arc::new(AtomicUsize::new(0));
        let c = compteur.clone();
        let gestion: Arc<dyn Fn(TcpStream) + Send + Sync> = Arc::new(move |mut s| {
            let mut tampon = [0u8; 16];
            let _ = s.read(&mut tampon);
            assert!(!panique, "panique volontaire du fil de connexion");
        });
        std::thread::spawn(move || accepter(listener, max, c, gestion));
        (addr, compteur)
    }

    fn attendre(compteur: &AtomicUsize, valeur: usize) -> bool {
        for _ in 0..200 {
            if compteur.load(Ordering::Acquire) == valeur {
                return true;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        false
    }

    fn refusee(addr: SocketAddr) -> bool {
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut reponse = String::new();
        let _ = s.read_to_string(&mut reponse);
        reponse.starts_with("HTTP/1.1 503")
    }

    #[test]
    fn neuvieme_connexion_refusee_puis_acceptee_apres_liberation() {
        let (addr, compteur) = serveur_test(MAX_CONNEXIONS, false);
        let mut tenues: Vec<TcpStream> = (0..MAX_CONNEXIONS).map(|_| TcpStream::connect(addr).unwrap()).collect();
        assert!(attendre(&compteur, MAX_CONNEXIONS));
        assert!(refusee(addr), "la 9e connexion doit recevoir un 503");
        assert_eq!(compteur.load(Ordering::Acquire), MAX_CONNEXIONS, "un refus ne consomme aucun emplacement");
        // Fermeture d'une connexion : l'emplacement se libère et une nouvelle connexion est acceptée.
        drop(tenues.pop());
        assert!(attendre(&compteur, MAX_CONNEXIONS - 1));
        let _nouvelle = TcpStream::connect(addr).unwrap();
        assert!(attendre(&compteur, MAX_CONNEXIONS));
        drop(tenues);
        drop(_nouvelle);
        assert!(attendre(&compteur, 0));
    }

    #[test]
    fn compteur_revient_a_zero_apres_panique() {
        let (addr, compteur) = serveur_test(MAX_CONNEXIONS, true);
        for _ in 0..3 {
            let mut s = TcpStream::connect(addr).unwrap();
            s.write_all(b"x").unwrap();
        }
        assert!(attendre(&compteur, 0));
        // Le serveur continue d'accepter après les paniques.
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(b"x").unwrap();
        assert!(attendre(&compteur, 0));
    }

    #[test]
    fn emplacement_libere_a_la_destruction() {
        let c = Arc::new(AtomicUsize::new(0));
        let a = Emplacement::prendre(&c, 1).unwrap();
        assert!(Emplacement::prendre(&c, 1).is_none());
        drop(a);
        assert_eq!(c.load(Ordering::Acquire), 0);
        assert!(Emplacement::prendre(&c, 1).is_some());
    }

    #[test]
    fn flux_vide() {
        assert!(lire(b"").unwrap().is_none());
    }
}
