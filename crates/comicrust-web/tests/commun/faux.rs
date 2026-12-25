//! Faux serveur HTTP local (dépôt de scripts, service de traduction).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Default)]
pub struct Requete {
    pub chemin: String,
    /// En minuscules.
    pub entetes: String,
    pub corps: String,
}

/// Statut, en-têtes en plus, corps.
pub type Page = (u16, String, Vec<u8>);

/// Chaque connexion a son fil : une réponse lente ne bloque pas les autres. Rend l'adresse (sans `/` final) et les requêtes
/// reçues.
pub fn serveur(f: impl Fn(&Requete) -> Page + Send + Sync + 'static) -> (String, Arc<Mutex<Vec<Requete>>>) {
    let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
    let adresse = format!("http://{}", ecoute.local_addr().unwrap());
    let recues: Arc<Mutex<Vec<Requete>>> = Arc::default();
    let (f, r) = (Arc::new(f), recues.clone());
    std::thread::spawn(move || {
        for flux in ecoute.incoming() {
            let Ok(mut flux) = flux else { continue };
            let (f, r) = (f.clone(), r.clone());
            std::thread::spawn(move || {
                let mut l = BufReader::new(flux.try_clone().unwrap());
                let mut q = Requete::default();
                let mut ligne = String::new();
                let _ = l.read_line(&mut ligne);
                q.chemin = ligne.split_whitespace().nth(1).unwrap_or("/").to_string();
                let mut longueur = 0;
                loop {
                    ligne.clear();
                    if l.read_line(&mut ligne).unwrap_or(0) == 0 || ligne.trim().is_empty() {
                        break;
                    }
                    if let Some(n) = ligne.to_lowercase().strip_prefix("content-length:") {
                        longueur = n.trim().parse().unwrap_or(0);
                    }
                    q.entetes.push_str(&ligne);
                }
                let mut corps = vec![0; longueur];
                let _ = l.read_exact(&mut corps);
                q.corps = String::from_utf8_lossy(&corps).into_owned();
                r.lock().unwrap().push(q.clone());
                let (statut, entetes, corps) = f(&q);
                let _ = write!(
                    flux,
                    "HTTP/1.1 {statut} X\r\n{entetes}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    corps.len()
                );
                let _ = flux.write_all(&corps);
            });
        }
    });
    (adresse, recues)
}
