//! Point d'accès MCP (`docs/docker/API.md`, section 9) : « Streamable HTTP », JSON-RPC 2.0,
//! réponses JSON. Authentification par jeton ; mêmes commandes et mêmes refus que l'API, sans les
//! commandes de comptes et de jetons.

use crate::commandes;
use crate::comptes::Utilisateur;
use crate::http::Serveur;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};
use std::sync::Arc;

const VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

fn outils() -> Value {
    json!([
        {
            "name": "lister_commandes",
            "description": "Liste les commandes de ComicRust disponibles (nom, description, arguments, écriture ou non).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "executer_commande",
            "description": "Exécute une commande de ComicRust avec ses arguments (objet JSON).",
            "inputSchema": {
                "type": "object",
                "properties": { "nom": { "type": "string" }, "arguments": { "type": "object" } },
                "required": ["nom"]
            }
        }
    ])
}

fn liste_commandes() -> Value {
    let mut liste: Vec<Value> = commandes::AUTORISEES
        .iter()
        .filter_map(|n| commandes::autorisee(n))
        .map(|d| {
            let arguments: Vec<String> = d.arguments.iter().map(|a| camel(a)).collect();
            json!({
                "nom": d.nom,
                "description": format!("Commande « {} » (famille {}).", d.nom, d.famille),
                "arguments": arguments,
                "ecriture": d.ecrit,
            })
        })
        .collect();
    liste.push(json!({
        "nom": "capacites", "description": "Version, racines et commandes indisponibles.",
        "arguments": [], "ecriture": false
    }));
    liste.push(json!({
        "nom": "lister_repertoire", "description": "Contenu d'un dossier du serveur (racines autorisées).",
        "arguments": ["chemin"], "ecriture": false
    }));
    Value::Array(liste)
}

fn camel(nom: &str) -> String {
    let mut s = String::new();
    let mut majuscule = false;
    for c in nom.chars() {
        if c == '_' {
            majuscule = true;
        } else if majuscule {
            s.extend(c.to_uppercase());
            majuscule = false;
        } else {
            s.push(c);
        }
    }
    s
}

fn contenu(texte: String, erreur: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": texte }], "isError": erreur })
}

async fn appel(s: &Arc<Serveur>, u: Utilisateur, params: &Value) -> Result<Value, (i64, &'static str)> {
    let args = params.get("arguments").cloned().unwrap_or(Value::Null);
    match params.get("name").and_then(Value::as_str) {
        Some("lister_commandes") => Ok(contenu(liste_commandes().to_string(), false)),
        Some("executer_commande") => {
            let nom = args.get("nom").and_then(Value::as_str).ok_or((-32602, "« nom » manquant"))?.to_string();
            if commandes::COMMANDES_COMPTES.contains(&nom.as_str()) {
                return Ok(contenu("403 : les comptes et les jetons ne sont pas accessibles par MCP.".into(), true));
            }
            if crate::base_commune::est_commande(&nom) {
                return Ok(contenu("403 : la base commune ne se règle pas par MCP.".into(), true));
            }
            if crate::scripts::est_commande(&nom) {
                return Ok(contenu("403 : les scripts ne sont pas accessibles par MCP.".into(), true));
            }
            let a = args.get("arguments").cloned().unwrap_or(Value::Null);
            let capacites = nom == "capacites";
            if nom == "annuler_derniere_action" {
                // Annuler un script remettrait des fichiers de livres à leur place.
                let etat = s.commande(u.clone(), "etat_historique".into(), Value::Null).await;
                let libelle = etat.ok().and_then(|e| Some(e.get("libelle")?.as_str()?.to_string()));
                if libelle.is_some_and(|l| l.starts_with(comicrust_tauri::historique_fiches::LIBELLE_SCRIPT)) {
                    return Ok(contenu("403 : l'application d'un script ne s'annule pas par MCP.".into(), true));
                }
            }
            Ok(match s.commande(u, nom, a).await {
                Ok(mut v) if capacites => {
                    v["scriptsActifs"] = json!(false);
                    v["scripts"] = Value::Null;
                    v["indisponibles"] = json!(commandes::noms_application()
                        .filter(|n| commandes::autorisee(n).is_none())
                        .collect::<Vec<_>>());
                    contenu(v.to_string(), false)
                }
                Ok(v) => contenu(v.to_string(), false),
                Err(e) => contenu(format!("{} : {}", e.statut, e.message), true),
            })
        }
        _ => Err((-32602, "outil inconnu")),
    }
}

/// Compte du jeton porté par la requête.
pub fn utilisateur(s: &Serveur, entetes: &HeaderMap) -> Option<Utilisateur> {
    let (schema, jeton) = entetes.get(header::AUTHORIZATION)?.to_str().ok()?.split_once(' ')?;
    s.magasin.compte_du_jeton(jeton.trim()).filter(|_| schema.eq_ignore_ascii_case("bearer"))
}

/// `POST /mcp`.
pub async fn traiter(State(s): State<Arc<Serveur>>, entetes: HeaderMap, corps: Bytes) -> Response {
    let Some(u) = utilisateur(&s, &entetes) else {
        return (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Bearer")], "Jeton absent ou inconnu.")
            .into_response();
    };
    let Ok(message) = serde_json::from_slice::<Value>(&corps) else {
        return reponse(&Value::Null, Err((-32700, "JSON invalide")));
    };
    let Some(methode) = message.get("method").and_then(Value::as_str) else {
        return reponse(&Value::Null, Err((-32600, "requête invalide")));
    };
    // Notification : aucune réponse attendue.
    let Some(id) = message.get("id") else { return StatusCode::ACCEPTED.into_response() };
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let resultat = match methode {
        "initialize" => {
            let demandee = params.get("protocolVersion").and_then(Value::as_str);
            let version = demandee.filter(|v| VERSIONS.contains(v)).unwrap_or(VERSIONS[0]);
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "comicrust-web", "version": env!("CARGO_PKG_VERSION") }
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": outils() })),
        "tools/call" => appel(&s, u, &params).await,
        _ => Err((-32601, "méthode inconnue")),
    };
    reponse(id, resultat)
}

fn reponse(id: &Value, resultat: Result<Value, (i64, &'static str)>) -> Response {
    let corps = match resultat {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    };
    ([(header::CONTENT_TYPE, "application/json")], corps.to_string()).into_response()
}
