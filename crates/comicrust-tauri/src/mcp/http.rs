//! Serveur HTTP minimal (transport MCP « Streamable HTTP » sans flux SSE) et
//! client utilisé par la passerelle stdio.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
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

/// Lance l'écoute sur 127.0.0.1 ; renvoie l'adresse réelle.
pub fn serve(server: Server) -> io::Result<SocketAddr> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, server.options().port))?;
    let addr = listener.local_addr()?;
    let server = Arc::new(server);
    std::thread::Builder::new().name("mcp-http".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let server = server.clone();
            let _ = std::thread::Builder::new().name("mcp-conn".into()).spawn(move || {
                let _ = handle(stream, &server);
            });
        }
    })?;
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
    stream.set_read_timeout(Some(Duration::from_secs(120)))?;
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

    #[test]
    fn flux_vide() {
        assert!(lire(b"").unwrap().is_none());
    }
}
