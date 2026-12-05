//! UEFN Link dans Forge (#77) : le relais tourne dans le processus de Forge, avec la même configuration que
//! `pop-link.exe` (`%APPDATA%\pop-roblox-link\config.json`). Si un `pop-link.exe` est déjà ouvert (port 47900 pris),
//! Forge ne lance pas un second relais et le dit.
use std::{collections::HashSet, sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager};

/// Port de la page d'état du relais, le même que `pop-link.exe`.
pub const PORT: u16 = 47900;

#[derive(Clone)]
enum Etat {
    NonRelie,
    Ailleurs,
    Erreur(String),
    Actif,
}

pub struct Relay {
    etat: Mutex<Etat>,
    handle: Mutex<Option<(pop_link::Handle, tokio::task::JoinHandle<()>)>>,
}

impl Default for Relay {
    fn default() -> Self {
        Relay {
            etat: Mutex::new(Etat::NonRelie),
            handle: Mutex::new(None),
        }
    }
}

/// Réserve le port de la page d'état ; quelques essais, le temps qu'un relais arrêté le libère.
async fn reserver() -> Option<std::net::TcpListener> {
    for _ in 0..5 {
        if let Ok(l) = std::net::TcpListener::bind(("127.0.0.1", PORT)) {
            return Some(l);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    None
}

/// (Re)démarre le relais d'après la configuration de pop-link.
pub async fn demarrer(app: &AppHandle) {
    // POP sait que ce relais est celui de Forge, pas un ancien pop-link.exe (#404).
    pop_link::set_app("forge");
    let r = app.state::<Relay>();
    let ancien = r.handle.lock().unwrap().take();
    if let Some((h, page)) = ancien {
        h.stop();
        page.abort();
    }
    let etat = match pop_link::load() {
        Err(_) => Etat::NonRelie,
        Ok(cfg) => match reserver().await {
            None => Etat::Ailleurs,
            Some(l) => {
                // `start` et `serve_status` lancent des tâches tokio : on les appelle dans le runtime de Tauri.
                let res = tauri::async_runtime::spawn(async move {
                    pop_link::start(cfg).map(|h| {
                        let page = h.serve_status(l);
                        (h, page)
                    })
                })
                .await;
                match res {
                    Ok(Ok((h, page))) => {
                        *r.handle.lock().unwrap() = Some((h, page));
                        Etat::Actif
                    }
                    Ok(Err(e)) => Etat::Erreur(format!("{e:#}")),
                    Err(e) => Etat::Erreur(e.to_string()),
                }
            }
        },
    };
    match &etat {
        Etat::NonRelie => pop_link::journal::info("relais", "aucun projet UEFN relié"),
        Etat::Ailleurs => pop_link::journal::info(
            "relais",
            "port 47900 déjà pris : relais ouvert dans pop-link.exe",
        ),
        Etat::Erreur(e) => {
            pop_link::journal::erreur("relais", &format!("démarrage impossible : {e}"))
        }
        Etat::Actif => {}
    }
    *r.etat.lock().unwrap() = etat;
}

/// État en quelques mots, pour le titre de la fenêtre et la page locale.
pub fn libelle(app: &AppHandle) -> String {
    let r = app.state::<Relay>();
    let etat = r.etat.lock().unwrap().clone();
    match etat {
        Etat::NonRelie => "UEFN non relié".into(),
        Etat::Ailleurs => "relais déjà ouvert dans pop-link.exe".into(),
        Etat::Erreur(e) => format!("relais en erreur : {e}"),
        Etat::Actif => {
            let st = r
                .handle
                .lock()
                .unwrap()
                .as_ref()
                .map(|(h, _)| h.status())
                .unwrap_or_default();
            libelle_actif(&st)
        }
    }
}

/// Voyant d'un relais démarré (#602) : sans liaison, « UEFN non relié » (et non « hors ligne ») ; hors ligne, la
/// cause de la première liaison en échec dit quoi faire.
fn libelle_actif(st: &[pop_link::Ui]) -> String {
    if st.is_empty() {
        "UEFN non relié".into()
    } else if st.iter().any(|u| u.uefn == "connecté") {
        "UEFN connecté".into()
    } else if st.iter().all(|u| u.relay != "connecté") {
        match st.iter().map(|u| u.cause.as_str()).find(|c| !c.is_empty()) {
            Some("certificat") => "relais hors ligne (ancienne adresse de POP ?)".into(),
            Some("refusee") => "relais hors ligne (liaison refusée : reliez de nouveau)".into(),
            _ => "relais hors ligne (POP injoignable)".into(),
        }
    } else {
        "UEFN fermé".into()
    }
}

/// « Utiliser <adresse de Forge> » (#602) : le relais vise une autre adresse de POP que Forge (ancienne adresse
/// d'avant pop-uefn.com, IP…). On change seulement `server` dans la configuration du relais, en gardant les
/// liaisons, leurs jetons et les projets ignorés, puis on redémarre le relais.
pub async fn corriger_adresse(app: &AppHandle, forge: &str) -> Result<String, String> {
    let mut c =
        pop_link::load().map_err(|e| format!("Configuration du relais illisible : {e:#}"))?;
    c.server = forge.trim_end_matches('/').to_string();
    pop_link::save(&c).map_err(|e| format!("Configuration non enregistrée : {e:#}"))?;
    pop_link::journal::info("relais", &format!("adresse de POP corrigée : {}", c.server));
    demarrer(app).await;
    Ok(libelle(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui(relay: &str, uefn: &str, cause: &str) -> pop_link::Ui {
        pop_link::Ui {
            relay: relay.into(),
            uefn: uefn.into(),
            cause: cause.into(),
            ..Default::default()
        }
    }

    /// #602 : le voyant dit la cause d'un relais hors ligne, et rien de relié n'est pas « hors ligne ».
    #[test]
    fn voyant() {
        assert_eq!(libelle_actif(&[]), "UEFN non relié");
        assert_eq!(
            libelle_actif(&[
                ui("hors ligne", "?", "certificat"),
                ui("hors ligne", "?", "reseau")
            ]),
            "relais hors ligne (ancienne adresse de POP ?)"
        );
        assert_eq!(
            libelle_actif(&[ui("hors ligne", "?", "refusee")]),
            "relais hors ligne (liaison refusée : reliez de nouveau)"
        );
        assert_eq!(
            libelle_actif(&[ui("connexion…", "?", "")]),
            "relais hors ligne (POP injoignable)"
        );
        assert_eq!(libelle_actif(&[ui("connecté", "fermé", "")]), "UEFN fermé");
        assert_eq!(
            libelle_actif(&[
                ui("hors ligne", "?", "certificat"),
                ui("connecté", "connecté", "")
            ]),
            "UEFN connecté"
        );
    }
}

/// Met l'état dans le titre de la fenêtre, toutes les 2 s.
pub fn suivre(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut avant = String::new();
        loop {
            let l = libelle(&app);
            if l != avant {
                pop_link::journal::info("relais", &format!("état : {l}"));
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_title(&format!("POP Roblox · {l}"));
                }
                avant = l;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

/// Nouveaux projets UEFN (#153) : toutes les 30 s, Forge regarde les projets du PC. Un projet ni relié ni ignoré est
/// signalé à POP ; s'il n'y a qu'une map du même nom (dans un studio où l'on peut éditer), POP la relie et le lien
/// démarre à chaud. Sinon rien en silence : l'Accueil de Forge le propose. On ne redemande pas pour le même projet
/// tant que Forge tourne.
pub fn surveiller(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut demandes: HashSet<String> = HashSet::new();
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let actif = matches!(*app.state::<Relay>().etat.lock().unwrap(), Etat::Actif);
            let Ok(cfg) = pop_link::load() else { continue };
            if !actif {
                continue;
            }
            let liens = crate::liens_de(&cfg);
            let Some(jeton) = liens.first().map(|l| l.token.clone()) else {
                continue;
            };
            let appareil = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "POP Roblox".into());
            for p in crate::tous_les_projets() {
                let chemin = p.to_string_lossy().to_string();
                let deja = liens
                    .iter()
                    .any(|l| pop_link::meme_dossier(&l.project, &chemin))
                    || cfg
                        .ignores
                        .iter()
                        .any(|i| pop_link::meme_dossier(i, &chemin))
                    || !demandes.insert(chemin.to_lowercase());
                if deja {
                    continue;
                }
                if let Ok(pop_link::Decouverte::Relie(l)) =
                    pop_link::decouvrir(&cfg.server, &jeton, &p, &appareil).await
                {
                    // Relu juste avant d'écrire : une liaison faite entre-temps dans Forge n'est pas perdue.
                    let c = pop_link::fusionner(pop_link::load().ok(), &cfg.server, l.clone());
                    if pop_link::save(&c).is_ok() {
                        if let Some((h, _)) = app.state::<Relay>().handle.lock().unwrap().as_ref() {
                            h.ajouter(&l);
                        }
                    }
                }
            }
        }
    });
}
