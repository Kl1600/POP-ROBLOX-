//! Serveur de POP Roblox dans l'application (BRIEF §6, étape 1) : `pop-server` tourne dans le processus, sur
//! `127.0.0.1:8190`, avec sa base dans `%LOCALAPPDATA%\app.pop.roblox` (jamais celle de POP Forge). La fenêtre
//! entre sur le compte local par un jeton à usage unique, tiré au hasard à chaque ouverture.
use std::{sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager, Url};

/// Où en est le serveur intégré.
#[derive(Clone, Debug, PartialEq)]
enum Etat {
    Demarrage,
    Pret,
    Erreur(String),
}

pub struct Serveur(Mutex<Etat>);

impl Default for Serveur {
    fn default() -> Self {
        Serveur(Mutex::new(Etat::Demarrage))
    }
}

/// Adresse du serveur intégré, avec `/` final.
pub fn adresse() -> Url {
    Url::parse(&format!("http://127.0.0.1:{}/", pop_server::PORT_DEFAUT)).expect("adresse locale")
}

/// Dossier de l'interface : les ressources de l'installateur, ou `web/dist` du dépôt en développement.
fn dossier_web(app: &AppHandle) -> std::path::PathBuf {
    let installe = app.path().resource_dir().map(|d| d.join("web"));
    match installe {
        Ok(d) if d.join("index.html").exists() => d,
        _ => std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../web/dist")),
    }
}

/// Lance le serveur (au démarrage de l'application). Une erreur (port déjà pris, base illisible) est gardée et
/// affichée par la page locale.
pub fn demarrer(app: &AppHandle) {
    let donnees = match app.path().app_local_data_dir() {
        Ok(d) => d,
        Err(e) => {
            noter(
                app,
                Etat::Erreur(format!("Dossier des données introuvable : {e}")),
            );
            return;
        }
    };
    let cfg = pop_server::Config {
        base: donnees.join("pop-roblox.db"),
        web: dossier_web(app),
        port: pop_server::PORT_DEFAUT,
        jeton_local: None,
        sauvegardes: Some(donnees.join("sauvegardes")),
    };
    pop_link::journal::info(
        "forge",
        &format!("serveur local : base {}", cfg.base.display()),
    );
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let h2 = h.clone();
        tauri::async_runtime::spawn(async move {
            if rx.await.is_ok() {
                noter(&h2, Etat::Pret);
            }
        });
        if let Err(e) = pop_server::run(cfg, Some(tx)).await {
            let texte = if format!("{e:#}").to_lowercase().contains("address")
                || format!("{e:#}").contains("10048")
            {
                format!(
                    "Le port {} est déjà pris : POP Roblox est peut-être déjà ouvert, ou un autre programme l'utilise.",
                    pop_server::PORT_DEFAUT
                )
            } else {
                format!("Le serveur de POP Roblox s'est arrêté : {e:#}")
            };
            pop_link::journal::erreur("forge", &texte);
            noter(&h, Etat::Erreur(texte));
        }
    });
}

fn noter(app: &AppHandle, e: Etat) {
    *app.state::<Serveur>().0.lock().unwrap() = e;
}

/// Attend que le serveur réponde (30 s au plus).
pub async fn attendre(app: &AppHandle) -> Result<(), String> {
    for _ in 0..300 {
        let e = app.state::<Serveur>().0.lock().unwrap().clone();
        match e {
            Etat::Pret => return Ok(()),
            Etat::Erreur(t) => return Err(t),
            Etat::Demarrage => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
    Err("Le serveur de POP Roblox n'a pas démarré en 30 secondes.".into())
}

/// Jeton d'entrée : 32 octets aléatoires en hexadécimal.
fn jeton() -> String {
    use rand::RngCore;
    let mut b = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Adresse d'entrée sur le compte local, puis l'écran `/forge` (avec la requête `cible` d'un lien reçu).
pub fn entree(cible: Option<&str>) -> Url {
    let j = jeton();
    pop_server::armer_entree(&j);
    let vers = match cible {
        Some(q) => format!("/forge?{q}"),
        None => "/forge".into(),
    };
    let mut u = adresse().join("api/local/entrer").expect("adresse locale");
    u.query_pairs_mut()
        .append_pair("jeton", &j)
        .append_pair("vers", &vers);
    u
}

#[cfg(test)]
mod tests {
    #[test]
    fn entree_locale() {
        let u = super::entree(Some("map=12&tache=3"));
        assert_eq!(u.host_str(), Some("127.0.0.1"));
        assert_eq!(u.port(), Some(pop_server::PORT_DEFAUT));
        assert_eq!(u.path(), "/api/local/entrer");
        let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!(q["jeton"].len(), 64);
        assert_eq!(q["vers"], "/forge?map=12&tache=3");
        assert_ne!(super::jeton(), super::jeton());
    }
}
