//! POP Roblox : application de bureau Windows de Kl1600 pour Roblox Studio (copie de POP Forge).
//!
//! Le serveur POP tourne dans l'application (`local.rs`, `127.0.0.1:8190`) ; la fenêtre affiche son interface
//! `/forge`, ouverte sur le compte local sans mot de passe. La page locale `ui/index.html` montre le démarrage, et
//! l'erreur si le serveur ne démarre pas. L'interface POP n'a accès qu'aux commandes données par `autoriser`.
//!
//! Le relais (`relay.rs`, hérité d'UEFN Link) tourne aussi dans l'application ; il sera branché sur Roblox Studio à
//! l'étape 2 du BRIEF.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agents_locaux;
mod dictee;
mod direct;
mod local;
mod relay;

use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use url::Host;

/// Adresse de la page locale (différente selon le système), lue au démarrage.
struct Home(Mutex<Option<Url>>);

/// Adresse saisie → adresse de POP : https:// par défaut, http(s) seulement, sans chemin ni paramètres.
fn normalize(input: &str) -> Result<Url, String> {
    let t = input.trim().trim_end_matches('/');
    if t.is_empty() {
        return Err("Indiquez l'adresse de POP.".into());
    }
    let with_scheme = if t.contains("://") {
        t.to_string()
    } else {
        format!("https://{t}")
    };
    let mut u = Url::parse(&with_scheme)
        .map_err(|_| format!("Adresse invalide : « {} ».", input.trim()))?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() {
        return Err("L'adresse doit commencer par https:// ou http://.".into());
    }
    // Sans préfixe, un POP du réseau local (adresse IP, localhost) est en http, un nom de domaine en https.
    let local = matches!(u.host(), Some(Host::Ipv4(_) | Host::Ipv6(_)))
        || u.host_str() == Some("localhost");
    if !t.contains("://") && local {
        let _ = u.set_scheme("http");
    }
    u.set_path("/");
    u.set_query(None);
    u.set_fragment(None);
    Ok(u)
}

/// Vérifie qu'un serveur POP répond : `/api/me` renvoie du JSON (401 sans session, 200 avec).
async fn check(u: &Url) -> Result<(), String> {
    let api = u.join("api/me").map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())?;
    let r =
        client.get(api).send().await.map_err(|_| {
            format!("POP ne répond pas à {u}. Vérifiez l'adresse et votre connexion.")
        })?;
    let json = r
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.starts_with("application/json"))
        .unwrap_or(false);
    if json && (r.status() == 401 || r.status().is_success()) {
        Ok(())
    } else {
        Err(format!(
            "{u} répond, mais ce n'est pas un serveur POP (réponse {}).",
            r.status().as_u16()
        ))
    }
}

fn main_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window("main")
        .ok_or_else(|| "Fenêtre principale introuvable.".into())
}

/// Autorise la page `/forge` du serveur POP choisi à appeler les commandes du relais (et seulement elles).
fn autoriser(app: &AppHandle, u: &Url) {
    let origin = u.origin().ascii_serialization();
    let cap = tauri::ipc::CapabilityBuilder::new("pop-roblox-distant")
        .window("main")
        .remote(format!("{origin}/*"))
        .permission("allow-projets")
        .permission("allow-etat-relais")
        .permission("allow-corriger-adresse-relais")
        .permission("allow-relier")
        .permission("allow-ignorer")
        .permission("allow-forge-version")
        // Journal sur le disque (#597, #619) : Réglages → Diagnostic.
        .permission("allow-journal-ouvrir-dossier")
        .permission("allow-journal-dernieres-lignes")
        .permission("allow-fenetre-terminal")
        .permission("allow-direct-ouvrir")
        .permission("allow-direct-ecrire")
        .permission("allow-direct-lire")
        .permission("allow-direct-fermer")
        .permission("allow-direct-relancer")
        .permission("allow-direct-autoriser")
        .permission("allow-direct-mode")
        .permission("allow-connexion-claude")
        .permission("allow-claude-installer")
        .permission("allow-codex-installer")
        .permission("allow-connexion-codex")
        .permission("allow-cursor-installer")
        .permission("allow-connexion-cursor")
        .permission("allow-gemini-installer")
        .permission("allow-connexion-gemini")
        .permission("allow-direct-actifs")
        .permission("allow-dictee-etat")
        .permission("allow-dictee-telecharger")
        .permission("allow-dictee-debut")
        .permission("allow-dictee-fin")
        .permission("allow-dictee-partiel")
        .permission("allow-blender-etat")
        .permission("allow-blender-installer")
        .permission("allow-blender-tester")
        .permission("allow-blender-galerie")
        .permission("allow-blender-fichier")
        .permission("allow-blender-supprimer")
        .permission("allow-texte-creer")
        .permission("allow-lowmesh-reduire")
        .permission("allow-creation-garder")
        .permission("allow-importer")
        .permission("allow-projet-ouvert")
        .permission("allow-liaison")
        .permission("allow-fenetre")
        .permission("allow-plateforme")
        .permission("allow-choisir-dossier")
        .permission("allow-action-forge")
        // Capture de l'écran du jeu pour les scénarios de test (#350).
        .permission("allow-capture-jeu")
        // Assistant de premier lancement (#299).
        .permission("allow-bilan-poste")
        .permission("allow-activer-mcp-auto")
        // Lancer un agent IA local (#95).
        .permission("allow-outils-ia")
        .permission("allow-lancer-agent")
        // Ouvrir UEFN sur le projet d'une map (#402).
        .permission("allow-ouvrir-uefn")
        // « Lancer avec… → Mon IA » (#420).
        .permission("allow-apps-ia")
        .permission("allow-consigne-mon-ia")
        .permission("allow-ouvrir-ia");
    let _ = app.add_capability(cap);
}

/// Garde de navigation : Forge n'affiche que sa page locale et l'écran /forge du serveur POP choisi. Toute autre page
/// (le site POP, un lien externe) s'ouvre dans le navigateur de l'utilisateur.
/// Page de Forge sur le POP de Forge (`/forge`, `/api/`), qui s'ouvre dans la fenêtre ; le reste part au navigateur.
fn page_pop(serveur: &str, url: &Url) -> bool {
    let meme = normalize(serveur)
        .map(|p| p.origin() == url.origin())
        .unwrap_or(false);
    meme && (url.path() == "/forge"
        || url.path().starts_with("/forge/")
        || url.path().starts_with("/api/"))
}

fn autorise(app: &AppHandle, url: &Url) -> bool {
    if url.scheme() == "tauri"
        || url.host_str() == Some("tauri.localhost")
        || url.scheme() == "about"
    {
        return true;
    }
    if page_pop(&serveur(app), url) {
        return true;
    }
    if matches!(url.scheme(), "http" | "https") {
        let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
    }
    false
}

/// « Fenêtre à part » (#451) : le terminal d'un agent dans sa propre fenêtre Forge (page /forge/terminal du POP
/// relié). Une fenêtre par agent : la rouvrir la met au premier plan.
// Asynchrone : sous Windows, créer une fenêtre dans une commande synchrone bloque Forge (page blanche, #470).
#[tauri::command]
async fn fenetre_terminal(
    app: AppHandle,
    map: i64,
    agent: i64,
    titre: String,
) -> Result<(), String> {
    let label = format!("agent-{agent}");
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.unminimize();
        return w.set_focus().map_err(|e| e.to_string());
    }
    let mut u = normalize(&serveur(&app))?;
    u.set_path("/forge/terminal");
    u.set_query(Some(&format!("map={map}&agent={agent}")));
    let h = app.clone();
    let titre: String = titre.chars().take(80).collect();
    WebviewWindowBuilder::new(&app, label, WebviewUrl::External(u))
        .title(format!("{titre} · POP Roblox"))
        .inner_size(720.0, 640.0)
        .min_inner_size(420.0, 320.0)
        .disable_drag_drop_handler()
        .on_navigation(move |u| autorise(&h, u))
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Lien d'ouverture reçu avant que la page de Forge soit chargée (#297) : requête `map=…&tache=…`.
#[derive(Default)]
struct Cible(Mutex<Option<String>>);

/// `pop-roblox://map/12` ou `pop-roblox://map/12/tache/3` → `map=12` ou `map=12&tache=3`. Rien d'autre n'est accepté.
fn cible_de(lien: &str) -> Option<String> {
    let reste = lien.strip_prefix("pop-roblox://")?.trim_end_matches('/');
    let parts: Vec<&str> = reste.split('/').collect();
    let num = |s: &str| {
        (!s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.to_string())
    };
    match parts.as_slice() {
        ["map", m] => Some(format!("map={}", num(m)?)),
        ["map", m, "tache", n] => Some(format!("map={}&tache={}", num(m)?, num(n)?)),
        _ => None,
    }
}

/// Un lien `pop-roblox://` arrive (lancement ou Forge déjà ouvert) : on montre la fenêtre et on va sur la map.
fn recevoir_lien(app: &AppHandle, lien: &str) {
    let Some(q) = cible_de(lien) else {
        pop_link::journal::erreur("forge", "lien pop-roblox:// non reconnu");
        return;
    };
    // Le lien lui-même n'est pas noté : il peut porter un code.
    pop_link::journal::info("forge", "lien pop-roblox:// reçu");
    if let Ok(w) = main_window(app) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        // Page de POP déjà chargée : on y va directement ; sinon `ouvrir` s'en servira.
        if let Ok(mut u) = w.url() {
            if u.path() == "/forge" || u.path().starts_with("/forge/") {
                u.set_path("/forge");
                u.set_query(Some(&q));
                let _ = w.navigate(u);
                return;
            }
        }
    }
    *app.state::<Cible>().0.lock().unwrap() = Some(q);
}

/// Ouvre l'interface `/forge` du serveur local, entrée sur le compte local, sur la map d'un lien reçu s'il y en a un.
fn ouvrir(app: &AppHandle, u: &Url) -> Result<(), String> {
    autoriser(app, u);
    let cible = app.state::<Cible>().0.lock().unwrap().take();
    main_window(app)?
        .navigate(local::entree(cible.as_deref()))
        .map_err(|e| e.to_string())
}

/// Adresse du serveur POP de l'application : toujours le serveur local.
fn serveur(_app: &AppHandle) -> String {
    local::adresse().as_str().trim_end_matches('/').to_string()
}

/// Résultat pour la page locale : adresse du serveur et erreur à afficher.
#[derive(Serialize)]
struct Start {
    address: String,
    error: Option<String>,
}

/// Au chargement de la page locale : attend le serveur local, puis ouvre POP ; sinon rend l'erreur.
#[tauri::command]
async fn start(app: AppHandle) -> Result<Start, String> {
    let u = local::adresse();
    let address = serveur(&app);
    if let Err(e) = local::attendre(&app).await {
        return Ok(Start {
            address,
            error: Some(e),
        });
    }
    match check(&u).await {
        Ok(()) => {
            ouvrir(&app, &u)?;
            Ok(Start {
                address,
                error: None,
            })
        }
        Err(e) => Ok(Start {
            address,
            error: Some(e),
        }),
    }
}

/// Version installée de POP Roblox, affichée dans les Réglages et dans le diagnostic.
#[tauri::command]
fn forge_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Projets UEFN : ceux que trouve pop-link (`Documents\Fortnite Projects`, aussi sous OneDrive), ceux du vrai dossier
/// Documents de Windows quand il a été déplacé (autre disque, autre nom : test de Kl1600 du 24/11), ceux qu'UEFN a
/// ouverts récemment, et ceux déjà reliés.
fn tous_les_projets() -> Vec<PathBuf> {
    let mut out = pop_link::find_projects();
    let mut ajouter = |p: PathBuf| {
        if est_un_projet(&p) && !out.contains(&p) {
            out.push(p);
        }
    };
    for p in projets_recents_uefn() {
        ajouter(p);
    }
    if let Ok(c) = pop_link::load() {
        for l in liens_de(&c) {
            ajouter(PathBuf::from(l.project));
        }
    }
    if let Some(docs) = dirs::document_dir() {
        if let Ok(rd) = std::fs::read_dir(docs.join("Fortnite Projects")) {
            for e in rd.flatten() {
                let p = e.path();
                if est_un_projet(&p) && !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Projets cités dans les réglages d'UEFN (projets récents) : chemins `….uefnproject` trouvés dans les fichiers `.ini`
/// de `%LOCALAPPDATA%\UnrealEditorFortnite\Saved\Config`. Sans ces fichiers, rien (la recherche reste complète
/// avec le dossier Documents et « Parcourir… »).
fn projets_recents_uefn() -> Vec<PathBuf> {
    let Some(base) = dirs::data_local_dir() else {
        return vec![];
    };
    let mut out = vec![];
    let mut pile = vec![base
        .join("UnrealEditorFortnite")
        .join("Saved")
        .join("Config")];
    while let Some(d) = pile.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                pile.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ini")) {
                if let Ok(txt) = std::fs::read_to_string(&p) {
                    out.extend(chemins_uefnproject(&txt));
                }
            }
        }
    }
    out
}

/// Dossiers des projets cités dans un texte (`C:/…/MonIle/MonIle.uefnproject`, guillemets ou non).
fn chemins_uefnproject(txt: &str) -> Vec<PathBuf> {
    let mut out = vec![];
    for morceau in txt.split(['"', '=', ',', '(', ')', '\n']) {
        let m = morceau.trim();
        if m.to_lowercase().ends_with(".uefnproject") && m.len() > 14 {
            if let Some(dossier) =
                std::path::Path::new(&m.replace('/', std::path::MAIN_SEPARATOR_STR)).parent()
            {
                let d = dossier.to_path_buf();
                if !out.contains(&d) {
                    out.push(d);
                }
            }
        }
    }
    out
}

/// Projets reliés dans la configuration du relais : liste de liaisons, ou ancien appairage d'un seul projet.
fn liens_de(c: &pop_link::Config) -> Vec<pop_link::ProjLink> {
    if !c.links.is_empty() {
        c.links.clone()
    } else if !c.project.is_empty() {
        vec![pop_link::ProjLink {
            project: c.project.clone(),
            map: c.map.clone(),
            token: c.token.clone(),
        }]
    } else {
        vec![]
    }
}

/// Un dossier de projet UEFN contient un fichier `.uefnproject`.
fn est_un_projet(p: &std::path::Path) -> bool {
    std::fs::read_dir(p)
        .map(|r| {
            r.flatten()
                .any(|f| f.path().extension().is_some_and(|x| x == "uefnproject"))
        })
        .unwrap_or(false)
}

/// Projets UEFN trouvés sur ce PC.
#[tauri::command]
fn projets() -> Vec<String> {
    tous_les_projets()
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect()
}

/// Projet ouvert dans UEFN (parmi ceux trouvés sur ce PC), s'il y en a un.
#[tauri::command]
async fn projet_ouvert() -> Option<String> {
    pop_link::open_project(&tous_les_projets())
        .await
        .map(|p| p.to_string_lossy().to_string())
}

/// Liaisons du relais : serveur et, pour chaque projet UEFN relié, sa map POP (plusieurs maps, retour de Kl1600).
#[tauri::command]
fn liaison() -> Option<serde_json::Value> {
    let c = pop_link::load().ok()?;
    let liens = liens_de(&c);
    let premier = liens.first().cloned().unwrap_or_default();
    Some(serde_json::json!({
        "projet": premier.project, "map": premier.map, "serveur": c.server,
        "liens": liens.iter().map(|l| serde_json::json!({ "projet": l.project, "map": l.map })).collect::<Vec<_>>(),
        "ignores": c.ignores,
    }))
}

/// « Ignorer » un projet UEFN du PC (#153) : il n'est plus relié tout seul ni proposé dans l'Accueil.
#[tauri::command]
fn ignorer(projet: String) -> Result<(), String> {
    let mut c = pop_link::load().map_err(|e| format!("{e:#}"))?;
    if !c.ignores.iter().any(|i| pop_link::meme_dossier(i, &projet)) {
        c.ignores.push(projet);
    }
    pop_link::save(&c).map_err(|e| format!("Configuration non enregistrée : {e:#}"))
}

/// « Parcourir… » : choisir le dossier d'un projet UEFN dans l'explorateur de Windows.
#[tauri::command]
async fn choisir_dossier(app: AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Dossier du projet UEFN")
        .pick_folder(move |d| {
            let _ = tx.send(d);
        });
    rx.await
        .ok()
        .flatten()
        .and_then(|d| d.into_path().ok())
        .map(|p| p.to_string_lossy().to_string())
}

/// État du relais en quelques mots.
#[tauri::command]
fn etat_relais(app: AppHandle) -> String {
    relay::libelle(&app)
}

/// Le relais vise une ancienne adresse de POP (#602) : il prend celle de Forge, sans perdre ses liaisons.
#[tauri::command]
async fn corriger_adresse_relais(app: AppHandle) -> Result<String, String> {
    let forge = serveur(&app);
    relay::corriger_adresse(&app, &forge).await
}

/// Relie un projet UEFN à une map POP avec le code de l'Organiseur, puis redémarre le relais.
#[tauri::command]
async fn relier(app: AppHandle, code: String, projet: String) -> Result<String, String> {
    let server = serveur(&app);
    let (code, projet) = (code.trim().to_string(), projet.trim().to_string());
    if code.is_empty() || projet.is_empty() {
        return Err("Indiquez le code et le projet UEFN.".into());
    }
    if !std::path::Path::new(&projet).is_dir() {
        return Err(format!("Dossier introuvable : {projet}"));
    }
    if !est_un_projet(std::path::Path::new(&projet)) {
        return Err(format!("{projet} ne contient pas de projet UEFN (fichier .uefnproject) : vérifiez le chemin du dossier."));
    }
    let device = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "POP Roblox".into());
    // Plusieurs projets reliés à la fois (une map POP par projet) : la nouvelle liaison s'ajoute aux autres et
    // remplace celle du même projet ou de la même map.
    let avant = pop_link::load().ok();
    pop_link::pair(&server, &code, &projet, &device)
        .await
        .map_err(|e| format!("Liaison refusée : {e:#}"))?;
    if let (Some(avant), Ok(mut c)) = (avant, pop_link::load()) {
        if avant.server.trim_end_matches('/') == c.server.trim_end_matches('/') {
            let nouveau = pop_link::ProjLink {
                project: c.project.clone(),
                map: c.map.clone(),
                token: c.token.clone(),
            };
            let mut liens: Vec<pop_link::ProjLink> = liens_de(&avant)
                .into_iter()
                .filter(|l| l.project != nouveau.project && l.map != nouveau.map)
                .collect();
            liens.push(nouveau);
            c.links = liens;
            c.digests_dir = c.digests_dir.or(avant.digests_dir);
            c.uefn_mcp_url = c.uefn_mcp_url.or(avant.uefn_mcp_url);
            c.lore_cmd = c.lore_cmd.or(avant.lore_cmd);
            if c.tools.is_empty() {
                c.tools = avant.tools;
            }
            pop_link::save(&c).map_err(|e| format!("Configuration non enregistrée : {e:#}"))?;
        }
    }
    relay::demarrer(&app).await;
    Ok(relay::libelle(&app))
}

/// « Créer les maps et relier » (#404, remplace le pop-link.exe « déjà configuré ») : avec un code de studio du
/// site, POP crée une map par projet choisi (même nom) et les relie tous. Les liaisons déjà faites sont gardées.
#[tauri::command]
async fn importer(app: AppHandle, code: String, projets: Vec<String>) -> Result<String, String> {
    let server = serveur(&app);
    let dossiers: Vec<std::path::PathBuf> = projets
        .iter()
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir() && est_un_projet(p))
        .collect();
    if dossiers.is_empty() {
        return Err("Aucun projet UEFN à relier.".into());
    }
    let device = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "POP Roblox".into());
    let (nouveaux, note) = pop_link::pair_studio(&server, &code, &dossiers, &device)
        .await
        .map_err(|e| format!("Liaison refusée : {e:#}"))?;
    let premier = nouveaux
        .first()
        .cloned()
        .ok_or_else(|| note.clone().unwrap_or_else(|| "Aucun projet relié.".into()))?;
    let n = nouveaux.len();
    let mut c = match pop_link::load() {
        Ok(c) if c.server.trim_end_matches('/') == server.trim_end_matches('/') => c,
        _ => pop_link::Config {
            server: server.clone(),
            token: premier.token.clone(),
            project: premier.project.clone(),
            map: premier.map.clone(),
            ..Default::default()
        },
    };
    let mut liens: Vec<pop_link::ProjLink> = liens_de(&c)
        .into_iter()
        .filter(|l| {
            !nouveaux
                .iter()
                .any(|x| x.project == l.project || x.map == l.map)
        })
        .collect();
    liens.extend(nouveaux);
    c.links = liens;
    pop_link::save(&c).map_err(|e| format!("Configuration non enregistrée : {e:#}"))?;
    relay::demarrer(&app).await;
    // #925 : en version gratuite, POP dit pourquoi les autres projets ne sont pas reliés.
    Ok(match note {
        Some(m) => format!("{n} projet(s) relié(s). {m}"),
        None => format!("{n} projet(s) relié(s)"),
    })
}

/// Barre de titre propre à Forge (#78, retour de Kl1600 du 24/11) : la fenêtre n'a plus le cadre ni le menu de
/// Windows ; la page dessine sa barre et appelle cette commande pour réduire, agrandir, fermer ou déplacer.
/// « Lancer avec… → Mon IA » (#420) : apps d'IA connues et leur présence sur ce PC.
#[tauri::command]
fn apps_ia() -> Vec<agents_locaux::AppIa> {
    agents_locaux::apps_ia()
}

/// Consigne d'une tâche pour « Mon IA », à copier dans la conversation de l'IA de l'utilisateur (#420).
#[tauri::command]
fn consigne_mon_ia(map: String, map_id: i64, tache: Option<i64>, titre: Option<String>) -> String {
    agents_locaux::consigne_mon_ia(&map, map_id, tache, &titre.unwrap_or_default())
}

/// Ouvre l'IA choisie (#420) : son app si elle est installée, sinon son site dans le navigateur par défaut.
#[tauri::command]
fn ouvrir_ia(id: String) -> Result<(), String> {
    let a = agents_locaux::apps_ia()
        .into_iter()
        .find(|a| a.id == id)
        .ok_or("IA inconnue.")?;
    if let Some(exe) = &a.app {
        // macOS : l'app est un dossier `.app`, ouvert par `open -a`.
        #[cfg(target_os = "macos")]
        let mut c = {
            let mut c = std::process::Command::new("open");
            c.arg("-a").arg(exe);
            c
        };
        #[cfg(not(target_os = "macos"))]
        let mut c = std::process::Command::new(exe);
        return c
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Ouverture de {} impossible : {e}", a.nom));
    }
    let site = a
        .site
        .ok_or_else(|| format!("{} n'est pas installé sur ce PC.", a.nom))?;
    tauri_plugin_opener::open_url(site, None::<&str>).map_err(|e| e.to_string())
}

/// « Ouvrir dans UEFN » (#402) : lance UEFN sur le projet relié à une map, sans passer par le launcher Epic. Seul un
/// projet déjà relié est accepté. Si UEFN est ouvert, rien n'est lancé ni fermé.
#[tauri::command]
async fn ouvrir_uefn(projet: String) -> Result<String, String> {
    let relie = pop_link::load()
        .ok()
        .map(|c| {
            liens_de(&c)
                .into_iter()
                .any(|l| l.project.eq_ignore_ascii_case(&projet))
        })
        .unwrap_or(false);
    if !relie {
        return Err("Ce dossier n'est relié à aucune map.".into());
    }
    let p = PathBuf::from(&projet);
    if let Some(ouvert) = pop_link::open_project(&tous_les_projets()).await {
        let meme = ouvert.to_string_lossy().eq_ignore_ascii_case(&projet);
        return if meme {
            Ok("UEFN est déjà ouvert sur ce projet.".into())
        } else {
            Err(format!(
                "UEFN est ouvert sur un autre projet ({}) : fermez-le d'abord. Rien n'a été fermé.",
                ouvert
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            ))
        };
    }
    // UEFN lancé par Forge mais pas encore relié (projet en cours de choix ou de chargement, #812) : ce n'est pas une
    // erreur, la demande précédente est en train d'aboutir. Un UEFN qui se ferme n'est pas un UEFN qui démarre (#881) :
    // le relais refuse alors, au lieu de laisser Forge attendre un lancement qui n'a pas eu lieu.
    tokio::task::spawn_blocking(move || {
        if pop_link::poste::lancement() == pop_link::poste::Lancement::Demarre {
            return Ok(UEFN_DEMARRE.to_string());
        }
        pop_link::poste::ouvrir_uefn(&p).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Où en est le lancement d'UEFN (#881) : `libre`, `demarre`, `ouvert`, `se_ferme` ou `echoue`.
#[tauri::command]
async fn etat_lancement() -> String {
    tokio::task::spawn_blocking(|| pop_link::poste::lancement().code())
        .await
        .unwrap_or("libre")
        .to_string()
}

/// Réponse à une demande de lancement pendant qu'UEFN démarre déjà (#812).
const UEFN_DEMARRE: &str =
    "UEFN démarre : choisissez le projet dans UEFN, il se reliera tout seul.";

/// Outils d'IA installés sur ce PC, lançables ou non depuis Forge (#95).
#[tauri::command]
fn outils_ia() -> Vec<agents_locaux::Outil> {
    agents_locaux::outils()
}

/// Lance l'IA de l'utilisateur sur une tâche POP (#95), avec la clé de l'agent dans `POP_TOKEN` seulement.
#[tauri::command]
fn lancer_agent(
    app: AppHandle,
    outil: String,
    token: String,
    map: String,
    tache: Option<i64>,
    titre: Option<String>,
) -> Result<(), String> {
    let p = preparer(&app, &outil, &token, &map)?;
    let consigne = agents_locaux::consigne(&map, tache, &titre.unwrap_or_default());
    let args = agents_locaux::arguments(&outil, &p.serveur, &p.config, &consigne)
        .ok_or("Outil non pris en charge.")?;
    agents_locaux::lancer(&p.exe, &args, &p.dossier, &token)
}

/// Ce qu'il faut pour faire tourner un outil d'IA sur ce PC : exécutable, config MCP (sans clé), dossier de travail.
struct Prepare {
    serveur: String,
    exe: PathBuf,
    config: PathBuf,
    dossier: PathBuf,
}

fn preparer(app: &AppHandle, outil: &str, token: &str, map: &str) -> Result<Prepare, String> {
    if !token.starts_with("pop_")
        || token.len() > 200
        || !token[4..].bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err("Clé d'agent invalide.".into());
    }
    let serveur = serveur(app);
    let o = agents_locaux::outils()
        .into_iter()
        .find(|o| o.id == outil)
        .ok_or("Outil inconnu.")?;
    if !o.lancable {
        return Err(o.raison.unwrap_or_else(|| "Outil indisponible.".into()));
    }
    let exe = PathBuf::from(o.chemin.ok_or("Outil introuvable.")?);
    // Config MCP sans clé (l'en-tête lit POP_TOKEN), gardée avec les données de Forge.
    let dossier_forge = dirs::data_local_dir()
        .ok_or("Dossier de données introuvable.")?
        .join("POP Roblox");
    std::fs::create_dir_all(&dossier_forge).map_err(|e| e.to_string())?;
    let config = dossier_forge.join("mcp-pop.json");
    std::fs::write(&config, agents_locaux::config_claude(&serveur)).map_err(|e| e.to_string())?;
    // Dossier de travail : le projet UEFN relié à cette map, sinon le dossier de l'utilisateur.
    let dossier = pop_link::load()
        .ok()
        .and_then(|c| {
            liens_de(&c)
                .into_iter()
                .find(|l| l.map.eq_ignore_ascii_case(map))
                .map(|l| PathBuf::from(l.project))
        })
        .filter(|p| p.is_dir())
        .or_else(dirs::home_dir)
        .ok_or("Dossier de travail introuvable.")?;
    Ok(Prepare {
        serveur,
        exe,
        config,
        dossier,
    })
}

/// Terminal en direct (#466) : Claude Code tourne dans Forge, sans fenêtre ; son terminal lui parle directement.
/// Agents en direct gardés sur le PC (#776) : s'ils sont encore là au lancement de Forge, c'est que Forge s'est
/// fermé sans les arrêter (plantage) ; on peut les reprendre.
#[derive(Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
struct Interrompu {
    agent: i64,
    outil: String,
    map: String,
    session: Option<String>,
    auto: bool,
}

#[derive(Default)]
struct Reprises(Mutex<Option<std::collections::HashMap<i64, Interrompu>>>);

fn fichier_reprises(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("agents_en_direct.json"))
}

/// Modifie la liste gardée sur le PC (chargée au premier usage) et l'enregistre si elle change.
fn reprises<R>(
    app: &AppHandle,
    f: impl FnOnce(&mut std::collections::HashMap<i64, Interrompu>) -> R,
) -> R {
    let r = app.state::<Reprises>();
    let mut g = r.0.lock().unwrap();
    let liste = g.get_or_insert_with(|| {
        fichier_reprises(app)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Vec<Interrompu>>(&t).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|i| (i.agent, i))
            .collect()
    });
    let avant = liste.clone();
    let res = f(liste);
    if *liste != avant {
        if let Some(p) = fichier_reprises(app) {
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
            let v: Vec<&Interrompu> = liste.values().collect();
            let _ = std::fs::write(p, serde_json::to_string(&v).unwrap_or_default());
        }
    }
    res
}

#[tauri::command]
async fn direct_ouvrir(
    app: AppHandle,
    d: tauri::State<'_, direct::Directs>,
    outil: String,
    token: String,
    map: String,
    agent: i64,
    auto: Option<bool>,
) -> Result<(), String> {
    ouvrir_agent(
        &app,
        &d,
        &outil,
        &token,
        &map,
        agent,
        auto.unwrap_or(false),
        None,
    )?;
    reprises(&app, |l| {
        l.insert(
            agent,
            Interrompu {
                agent,
                outil: outil.clone(),
                map: map.clone(),
                session: None,
                auto: auto.unwrap_or(false),
            },
        );
    });
    Ok(())
}

/// Agents en direct interrompus (#776) : gardés sur le PC mais plus ouverts dans Forge.
#[tauri::command]
fn direct_interrompus(app: AppHandle, d: tauri::State<'_, direct::Directs>) -> Vec<Interrompu> {
    let actifs = direct::actifs(&d);
    reprises(&app, |l| {
        l.values()
            .filter(|i| !actifs.contains(&i.agent))
            .cloned()
            .collect()
    })
}

/// Reprend un agent interrompu (#776) avec sa session de conversation et le nouveau secret de sa clé.
#[tauri::command]
async fn direct_reprendre(
    app: AppHandle,
    d: tauri::State<'_, direct::Directs>,
    agent: i64,
    token: String,
) -> Result<(), String> {
    let i =
        reprises(&app, |l| l.get(&agent).cloned()).ok_or("Cet agent n'est plus à reprendre.")?;
    ouvrir_agent(
        &app,
        &d,
        &i.outil,
        &token,
        &i.map,
        agent,
        i.auto,
        i.session.as_deref(),
    )
}

#[tauri::command]
fn direct_oublier(app: AppHandle, agent: i64) {
    reprises(&app, |l| {
        l.remove(&agent);
    });
}

#[allow(clippy::too_many_arguments)]
fn ouvrir_agent(
    app: &AppHandle,
    d: &direct::Directs,
    outil: &str,
    token: &str,
    map: &str,
    agent: i64,
    auto: bool,
    reprise: Option<&str>,
) -> Result<(), String> {
    let (app, outil, token, map) = (
        app.clone(),
        outil.to_string(),
        token.to_string(),
        map.to_string(),
    );
    if !matches!(
        outil.as_str(),
        "claude_code" | "codex" | "cursor_agent" | "antigravity"
    ) {
        return Err("Ce terminal en direct n'existe pas encore pour cette IA.".into());
    }
    let p = preparer(&app, &outil, &token, &map)?;
    let consigne = agents_locaux::consigne(&map, None, "");
    // Codex (#621) : un tour par message, avec la connexion MCP à POP en `-c` (la clé reste dans POP_TOKEN).
    // Cursor (#636) : serveur MCP « pop-roblox » dans ~/.cursor/mcp.json, la clé lue dans POP_TOKEN.
    // Gemini (#640) : serveur « pop-roblox » (adresse seule, connexion par OAuth) et outils de POP autorisés.
    if outil == "antigravity" {
        let g = dirs::home_dir()
            .ok_or("Dossier de l'utilisateur introuvable.")?
            .join(".gemini");
        let mcp = g.join("config").join("mcp_config.json");
        let texte = direct::mcp_gemini(std::fs::read_to_string(&mcp).ok().as_deref(), &p.serveur)?;
        let reglages = g.join("antigravity-cli").join("settings.json");
        let r = direct::reglages_gemini(std::fs::read_to_string(&reglages).ok().as_deref())?;
        for (f, t) in [(&mcp, texte), (&reglages, r)] {
            std::fs::create_dir_all(f.parent().unwrap_or(f)).map_err(|e| e.to_string())?;
            std::fs::write(f, t).map_err(|e| e.to_string())?;
        }
        direct::ouvrir_codex(
            &d,
            agent,
            direct::Tour::Gemini,
            &p.exe,
            vec![],
            &p.dossier,
            &token,
            &consigne,
        );
        if let Some(r) = reprise {
            direct::reprendre_session(d, agent, r);
        }
        return Ok(());
    }
    if outil == "cursor_agent" {
        let f = dirs::home_dir()
            .ok_or("Dossier de l'utilisateur introuvable.")?
            .join(".cursor")
            .join("mcp.json");
        let texte = direct::mcp_cursor(std::fs::read_to_string(&f).ok().as_deref(), &p.serveur)?;
        std::fs::create_dir_all(f.parent().unwrap_or(&f)).map_err(|e| e.to_string())?;
        std::fs::write(&f, texte).map_err(|e| e.to_string())?;
        direct::ouvrir_codex(
            &d,
            agent,
            direct::Tour::Cursor,
            &p.exe,
            vec![],
            &p.dossier,
            &token,
            &consigne,
        );
        if let Some(r) = reprise {
            direct::reprendre_session(d, agent, r);
        }
        return Ok(());
    }
    if outil == "codex" {
        direct::ouvrir_codex(
            &d,
            agent,
            direct::Tour::Codex,
            &p.exe,
            direct::config_codex(&p.serveur),
            &p.dossier,
            &token,
            &consigne,
        );
        if let Some(r) = reprise {
            direct::reprendre_session(d, agent, r);
        }
        return Ok(());
    }
    let args = direct::arguments_claude(&p.config, &consigne, auto);
    let args = match reprise {
        Some(s) => direct::avec_mode(&args, auto, Some(s)),
        None => args,
    };
    direct::ouvrir(d, agent, &p.exe, &args, &p.dossier, &token)
}

#[tauri::command]
fn direct_ecrire(
    d: tauri::State<'_, direct::Directs>,
    agent: i64,
    texte: String,
    images: Option<Vec<direct::Image>>,
    vignettes: Option<Vec<String>>,
) -> Result<(), String> {
    let t = texte.trim();
    let images = images.unwrap_or_default();
    if (t.is_empty() && images.is_empty()) || t.len() > 8000 {
        return Err("Message vide ou trop long.".into());
    }
    direct::ecrire(&d, agent, t, &images, &vignettes.unwrap_or_default())
}

/// Réponse de l'humain à une demande d'autorisation de Claude Code (#613) : `oui`, `toujours` ou `non`.
#[tauri::command]
fn direct_autoriser(
    d: tauri::State<'_, direct::Directs>,
    agent: i64,
    id: String,
    decision: String,
) -> Result<(), String> {
    direct::autoriser(&d, agent, &id, &decision)
}

/// Mode d'autorisation d'un terminal Claude (#663) : `auto` le relance en mode auto, sinon il demande à chaque fois.
#[tauri::command]
fn direct_mode(
    app: AppHandle,
    d: tauri::State<'_, direct::Directs>,
    agent: i64,
    auto: bool,
) -> Result<(), String> {
    direct::changer_mode(&d, agent, auto)?;
    reprises(&app, |l| {
        if let Some(i) = l.get_mut(&agent) {
            i.auto = auto;
        }
    });
    Ok(())
}

#[tauri::command]
fn direct_lire(
    app: AppHandle,
    d: tauri::State<'_, direct::Directs>,
    agent: i64,
    depuis: usize,
) -> Option<direct::Lecture> {
    // Session de conversation gardée sur le PC dès qu'elle est connue (#776), pour reprendre après un plantage.
    if let Some(s) = direct::session_de(&d, agent) {
        reprises(&app, |l| {
            if let Some(i) = l.get_mut(&agent) {
                if i.session.as_deref() != Some(&s) {
                    i.session = Some(s);
                }
            }
        });
    }
    direct::lire(&d, agent, depuis)
}

#[tauri::command]
fn direct_relancer(d: tauri::State<'_, direct::Directs>, agent: i64) -> Result<(), String> {
    direct::relancer(&d, agent)
}

/// Connexion de Claude Code au compte Claude de l'utilisateur (#483) : Claude Code s'ouvre dans une console (Terminal sous macOS),
/// où l'on tape /login ; Forge ne voit jamais les identifiants.
#[tauri::command]
fn connexion_claude() -> Result<(), String> {
    let o = agents_locaux::outils()
        .into_iter()
        .find(|o| o.id == "claude_code")
        .ok_or("Claude Code introuvable.")?;
    let exe = PathBuf::from(
        o.chemin
            .ok_or("Claude Code n'est pas installé sur ce PC.")?,
    );
    let dossier = dirs::home_dir().ok_or("Dossier de l'utilisateur introuvable.")?;
    agents_locaux::lancer(&exe, &[], &dossier, "")
}

/// Installe Claude Code avec l'installateur officiel d'Anthropic (#607), après le clic de l'utilisateur dans Forge :
/// sans droits d'administrateur, dans le dossier .local/bin de l'utilisateur. Rien n'est téléchargé d'ailleurs.
#[tauri::command]
async fn claude_installer() -> Result<(), String> {
    if agents_locaux::outils()
        .iter()
        .any(|o| o.id == "claude_code" && o.lancable)
    {
        return Ok(());
    }
    let sortie = tauri::async_runtime::spawn_blocking(|| {
        installer_officiel(
            "irm https://claude.ai/install.ps1 | iex",
            "curl -fsSL https://claude.ai/install.sh | bash",
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    if agents_locaux::outils()
        .iter()
        .any(|o| o.id == "claude_code" && o.lancable)
    {
        Ok(())
    } else {
        Err(format!(
            "L'installation de Claude n'a pas abouti. {}",
            sortie
                .chars()
                .rev()
                .take(400)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
        ))
    }
}

/// Installateur officiel de l'outil : PowerShell sous Windows, `curl … | sh` sous macOS et Linux (sans droits
/// d'administrateur ; les outils se rangent dans le dossier de l'utilisateur, ~/.local/bin le plus souvent).
#[cfg(windows)]
fn installer_officiel(script: &str, _unix: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const SANS_FENETRE: u32 = 0x0800_0000;
    let o = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(SANS_FENETRE)
        .output()
        .map_err(|e| format!("PowerShell introuvable : {e}"))?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    ))
}

#[cfg(not(windows))]
fn installer_officiel(_windows: &str, script: &str) -> Result<String, String> {
    let o = std::process::Command::new("/bin/sh")
        .args(["-c", script])
        .env("PATH", agents_locaux::path_etendu())
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("Installation impossible : {e}"))?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    ))
}

/// Installe Codex avec l'installateur officiel d'OpenAI (#621), après le clic de l'utilisateur dans Forge : sans Node
/// ni droits d'administrateur. Rien n'est téléchargé d'ailleurs.
#[tauri::command]
async fn codex_installer() -> Result<(), String> {
    let pret = || {
        agents_locaux::outils()
            .iter()
            .any(|o| o.id == "codex" && o.lancable)
    };
    if pret() {
        return Ok(());
    }
    let sortie = tauri::async_runtime::spawn_blocking(|| {
        installer_officiel(
            "irm https://chatgpt.com/codex/install.ps1 | iex",
            "curl -fsSL https://chatgpt.com/codex/install.sh | sh",
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    if pret() {
        Ok(())
    } else {
        Err(format!(
            "L'installation de Codex n'a pas abouti. {}",
            fin_texte(&sortie, 400)
        ))
    }
}

/// Connexion de Codex au compte ChatGPT de l'utilisateur (#621) : `codex login` s'ouvre dans une console (Terminal sous macOS) et
/// ouvre le navigateur ; Forge ne voit jamais les identifiants.
#[tauri::command]
fn connexion_codex() -> Result<(), String> {
    let o = agents_locaux::outils()
        .into_iter()
        .find(|o| o.id == "codex")
        .ok_or("Codex introuvable.")?;
    let exe = PathBuf::from(o.chemin.ok_or("Codex n'est pas installé sur ce PC.")?);
    let dossier = dirs::home_dir().ok_or("Dossier de l'utilisateur introuvable.")?;
    agents_locaux::lancer(&exe, &["login".into()], &dossier, "")
}

/// Installe Cursor Agent avec l'installateur officiel de Cursor (#636), après le clic de l'utilisateur dans Forge.
#[tauri::command]
async fn cursor_installer() -> Result<(), String> {
    let pret = || {
        agents_locaux::outils()
            .iter()
            .any(|o| o.id == "cursor_agent" && o.lancable)
    };
    if pret() {
        return Ok(());
    }
    let sortie = tauri::async_runtime::spawn_blocking(|| {
        installer_officiel(
            "irm 'https://cursor.com/install?win32=true' | iex",
            "curl -fsS https://cursor.com/install | bash",
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    if pret() {
        Ok(())
    } else {
        Err(format!(
            "L'installation de Cursor n'a pas abouti. {}",
            fin_texte(&sortie, 400)
        ))
    }
}

/// Connexion de Cursor Agent au compte Cursor (#636) : `agent login` dans une console (Terminal sous macOS), qui ouvre le navigateur.
#[tauri::command]
fn connexion_cursor() -> Result<(), String> {
    let o = agents_locaux::outils()
        .into_iter()
        .find(|o| o.id == "cursor_agent")
        .ok_or("Cursor introuvable.")?;
    let exe = PathBuf::from(
        o.chemin
            .ok_or("Cursor Agent n'est pas installé sur ce PC.")?,
    );
    let dossier = dirs::home_dir().ok_or("Dossier de l'utilisateur introuvable.")?;
    agents_locaux::lancer(&exe, &["login".into()], &dossier, "")
}

/// Installe Gemini (Antigravity CLI, #640) avec l'installateur officiel de Google, après le clic de l'utilisateur.
#[tauri::command]
async fn gemini_installer() -> Result<(), String> {
    let pret = || {
        agents_locaux::outils()
            .iter()
            .any(|o| o.id == "antigravity" && o.lancable)
    };
    if pret() {
        return Ok(());
    }
    let sortie = tauri::async_runtime::spawn_blocking(|| {
        installer_officiel(
            "irm https://antigravity.google/cli/install.ps1 | iex",
            "curl -fsSL https://antigravity.google/cli/install.sh | bash",
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    if pret() {
        Ok(())
    } else {
        Err(format!(
            "L'installation de Gemini n'a pas abouti. {}",
            fin_texte(&sortie, 400)
        ))
    }
}

/// Connexion de Gemini au compte Google (#640) : `agy` s'ouvre dans une console (Terminal sous macOS) et propose la connexion dans
/// le navigateur ; Forge ne voit jamais les identifiants.
#[tauri::command]
fn connexion_gemini() -> Result<(), String> {
    let o = agents_locaux::outils()
        .into_iter()
        .find(|o| o.id == "antigravity")
        .ok_or("Gemini introuvable.")?;
    let exe = PathBuf::from(
        o.chemin
            .ok_or("Gemini (Antigravity CLI) n'est pas installé sur ce PC.")?,
    );
    let dossier = dirs::home_dir().ok_or("Dossier de l'utilisateur introuvable.")?;
    agents_locaux::lancer(&exe, &[], &dossier, "")
}

/// Les `n` derniers caractères d'un texte (sortie d'un installateur).
fn fin_texte(t: &str, n: usize) -> String {
    let c: Vec<char> = t.trim().chars().collect();
    c[c.len().saturating_sub(n)..].iter().collect()
}

/// Blender (#351) : installé ? taille à télécharger, progression.
#[tauri::command]
async fn blender_etat() -> pop_link::blender::Etat {
    pop_link::blender::etat().await
}

/// Télécharge et installe Blender, seulement après l'accord de l'utilisateur dans Forge.
/// `disque` : disque choisi (« D: », #770), sinon l'emplacement actuel.
#[tauri::command]
async fn blender_installer(disque: Option<String>) -> Result<(), String> {
    pop_link::blender::installer(disque)
        .await
        .map_err(|e| format!("{e:#}"))
}

/// Essai d'un script Blender isolé : aperçu PNG (base64), triangles, taille du glTF. Le modèle rejoint la galerie
/// (#954) sous le nom donné (« Essai » par défaut), avec un FBX prêt à importer dans UEFN.
#[tauri::command]
async fn blender_tester(script: String, nom: Option<String>) -> Result<serde_json::Value, String> {
    use base64::Engine;
    let script = format!("{script}{}", pop_link::galerie::EXPORT_FBX);
    let r = pop_link::blender::lancer(&script, vec![], pop_link::blender::DELAI)
        .await
        .map_err(|e| format!("{e:#}"))?;
    let nom = nom
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Essai".into());
    let i = pop_link::galerie::garder(&pop_link::galerie::dossier(), &nom, "Essai", &r)
        .map_err(|e| format!("{e:#}"))?;
    Ok(serde_json::json!({
        "apercu": base64::engine::general_purpose::STANDARD.encode(&r.apercu),
        "triangles": r.triangles,
        "objets": r.objets,
        "taille": r.glb.len(),
        "id": i.id,
    }))
}

/// Galerie Blender (#954) : les modèles gardés sur le PC, le plus récent d'abord (sans les fichiers).
#[tauri::command]
fn blender_galerie() -> Vec<pop_link::galerie::Infos> {
    pop_link::galerie::liste(&pop_link::galerie::dossier())
}

/// Un fichier d'un modèle de la galerie, en base64 : `modele.glb` (aperçu 3D) ou `apercu.png` (vignette).
#[tauri::command]
fn blender_fichier(id: String, quoi: String) -> Result<String, String> {
    use base64::Engine;
    pop_link::galerie::lire(&pop_link::galerie::dossier(), &id, &quoi)
        .map(|d| base64::engine::general_purpose::STANDARD.encode(d))
        .map_err(|e| e.to_string())
}

/// Supprime un modèle de la galerie (Forge a demandé confirmation).
#[tauri::command]
fn blender_supprimer(id: String) -> Result<(), String> {
    pop_link::galerie::supprimer(&pop_link::galerie::dossier(), &id).map_err(|e| e.to_string())
}

/// Outil Texte 3D/2D (#324) : Blender fait le mesh (FBX) ou l'image (PNG) ; le fichier est gardé dans
/// « POP Roblox\creations », avec la licence de sa police, prêt à importer dans UEFN.
#[tauri::command]
async fn texte_creer(reglages: pop_link::texte3d::Params) -> Result<serde_json::Value, String> {
    use base64::Engine;
    let (script, entrees, ext) = pop_link::texte3d::script(&reglages).map_err(|e| e.to_string())?;
    let r = pop_link::blender::lancer(&script, entrees, pop_link::blender::DELAI)
        .await
        .map_err(|e| format!("{e:#}"))?;
    let (_, data) = r
        .autres
        .iter()
        .find(|(n, _)| n == &format!("sortie.{ext}"))
        .ok_or("Blender n'a pas produit le fichier attendu.")?;
    let base: String = reglages
        .texte
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(30)
        .collect();
    let quand = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let nom = format!(
        "Texte{}_{}_{quand}",
        reglages.mode.to_uppercase(),
        base.trim_matches('_')
    );
    let dossier = pop_link::blender::dossier()
        .parent()
        .map(|p| p.join("creations"))
        .ok_or("Dossier de Forge introuvable.")?;
    std::fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
    let chemin = dossier.join(format!("{nom}.{ext}"));
    std::fs::write(&chemin, data).map_err(|e| e.to_string())?;
    let licence = pop_link::texte3d::licence(&reglages.police);
    std::fs::write(
        dossier.join(format!("{nom}.licence.txt")),
        format!("Police : {licence}\n"),
    )
    .map_err(|e| e.to_string())?;
    let b64 = base64::engine::general_purpose::STANDARD;
    let apercu = if ext == "png" {
        b64.encode(data)
    } else {
        b64.encode(&r.apercu)
    };
    Ok(serde_json::json!({
        "chemin": chemin.to_string_lossy(),
        "nom": format!("{nom}.{ext}"),
        "apercu": apercu,
        "triangles": r.triangles,
        "licence": licence,
    }))
}

/// Outil Low Mesh (#325) : réduit un modèle avec le Decimate de Blender ; aperçus et comptes avant et après ;
/// le FBX réduit est gardé dans « POP Roblox\creations », prêt à importer.
#[tauri::command]
async fn lowmesh_reduire(
    nom: String,
    donnees: String,
    taux: f64,
) -> Result<serde_json::Value, String> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let data = b64
        .decode(donnees.as_bytes())
        .map_err(|_| "Fichier illisible.".to_string())?;
    let (script, entrees) =
        pop_link::lowmesh::script(&nom, data, taux).map_err(|e| e.to_string())?;
    let r = pop_link::blender::lancer(&script, entrees, std::time::Duration::from_secs(300))
        .await
        .map_err(|e| format!("{e:#}"))?;
    let lire = |n: &str| {
        r.autres
            .iter()
            .find(|(x, _)| x == n)
            .map(|(_, d)| d.clone())
    };
    let fbx = lire("sortie.fbx").ok_or("Blender n'a pas produit le modèle réduit.")?;
    let comptes: serde_json::Value = lire("sortie.json")
        .and_then(|d| serde_json::from_slice(&d).ok())
        .unwrap_or_default();
    let base: String = nom
        .rsplit_once('.')
        .map(|(b, _)| b)
        .unwrap_or(&nom)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let fichier = format!(
        "{}_low{}.fbx",
        base.trim_matches('_'),
        (taux * 100.0).round() as u32
    );
    let dossier = pop_link::blender::dossier()
        .parent()
        .map(|p| p.join("creations"))
        .ok_or("Dossier de Forge introuvable.")?;
    std::fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
    let chemin = dossier.join(&fichier);
    std::fs::write(&chemin, fbx).map_err(|e| e.to_string())?;
    let apres_sommets = comptes["apres"]["sommets"].as_u64().unwrap_or(0);
    Ok(serde_json::json!({
        "chemin": chemin.to_string_lossy(),
        "nom": fichier,
        "avant": comptes["avant"],
        "apres": comptes["apres"],
        "apercu_avant": b64.encode(lire("sortie.avant.png").unwrap_or_default()),
        "apercu_apres": b64.encode(&r.apercu),
        "trop_lourd": apres_sommets > pop_link::lowmesh::SOMMETS_MAX_CONSEILLES,
    }))
}

/// Garde dans « POP Roblox\creations » un fichier fait dans la page (Texte 2D, #560), avec sa licence, prêt à être
/// importé dans UEFN. Rend son chemin et son nom.
#[tauri::command]
fn creation_garder(
    base: String,
    extension: String,
    donnees: String,
    licence: Option<String>,
) -> Result<serde_json::Value, String> {
    use base64::Engine;
    let ext = extension.to_lowercase();
    if !["png", "fbx", "obj"].contains(&ext.as_str()) {
        return Err("Format non pris en charge.".into());
    }
    let data = base64::engine::general_purpose::STANDARD
        .decode(donnees.as_bytes())
        .map_err(|_| "Fichier illisible.".to_string())?;
    if data.is_empty() || data.len() > 50 << 20 {
        return Err("Fichier vide ou trop gros (50 Mo au plus).".into());
    }
    let propre: String = base
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let quand = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let nom = format!("{}_{quand}", propre.trim_matches('_'));
    let dossier = pop_link::blender::dossier()
        .parent()
        .map(|p| p.join("creations"))
        .ok_or("Dossier de Forge introuvable.")?;
    std::fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
    let chemin = dossier.join(format!("{nom}.{ext}"));
    std::fs::write(&chemin, &data).map_err(|e| e.to_string())?;
    if let Some(l) = licence.filter(|l| !l.trim().is_empty()) {
        let _ = std::fs::write(
            dossier.join(format!("{nom}.licence.txt")),
            format!("{}\n", l.trim()),
        );
    }
    Ok(serde_json::json!({ "chemin": chemin.to_string_lossy(), "nom": format!("{nom}.{ext}") }))
}

#[tauri::command]
fn direct_fermer(app: AppHandle, d: tauri::State<'_, direct::Directs>, agent: i64) {
    // Arrêté normalement : plus à reprendre (#776).
    reprises(&app, |l| {
        l.remove(&agent);
    });
    direct::fermer(&d, agent)
}

#[tauri::command]
fn direct_actifs(d: tauri::State<'_, direct::Directs>) -> Vec<i64> {
    direct::actifs(&d)
}

/// Assistant de premier lancement (#299) : vérifications du poste (UEFN, serveur MCP, toolsets, Python, démarrage
/// automatique) pour le projet ouvert dans UEFN, sinon le premier projet relié.
#[tauri::command]
async fn bilan_poste() -> serde_json::Value {
    let cfg = pop_link::load().ok();
    let ouvert = pop_link::open_project(&tous_les_projets()).await;
    let projet = ouvert
        .clone()
        .or_else(|| cfg.as_ref().map(|c| PathBuf::from(&c.project)));
    let mut b = pop_link::poste::bilan(
        projet.as_deref(),
        cfg.as_ref().and_then(|c| c.uefn_mcp_url.as_deref()),
    )
    .await;
    b["projet_ouvert"] = serde_json::json!(ouvert.map(|p| p.to_string_lossy().to_string()));
    b
}

/// Active le démarrage automatique du serveur MCP d'UEFN, avec l'accord de l'utilisateur (#299).
#[tauri::command]
fn activer_mcp_auto() -> Result<String, String> {
    pop_link::poste::activer_demarrage_auto()
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| e.to_string())
}

/// Photo de l'écran du jeu pour un scénario de test (#350) : la fenêtre du client Fortnite (session de test) si elle
/// est ouverte, sinon l'écran principal. Rend une image PNG en base64.
#[tauri::command]
async fn capture_jeu() -> Result<String, String> {
    tokio::task::spawn_blocking(capture_png)
        .await
        .map_err(|e| e.to_string())?
        .map(|png| {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD.encode(png)
        })
}

/// Windows et macOS (xcap ; sous macOS, le système demande l'autorisation « Enregistrement de l'écran » au premier
/// appel). Linux : Roblox Studio n'y tourne pas, il n'y a pas de jeu à capturer.
#[cfg(any(windows, target_os = "macos"))]
fn capture_png() -> Result<Vec<u8>, String> {
    use xcap::{Monitor, Window};
    let jeu = Window::all().ok().and_then(|ws| {
        ws.into_iter().find(|w| {
            let app = w.app_name().unwrap_or_default().to_lowercase();
            let titre = w.title().unwrap_or_default().to_lowercase();
            // Le client de jeu, pas l'éditeur (« Unreal Editor for Fortnite ») ; Roblox : le lecteur ou Studio.
            (app.contains("fortniteclient") || titre == "fortnite" || app.contains("roblox"))
                && !titre.contains("unreal editor")
                && !w.is_minimized().unwrap_or(true)
        })
    });
    let img = match jeu {
        Some(w) => w
            .capture_image()
            .map_err(|e| format!("capture de la fenêtre du jeu : {e}"))?,
        None => {
            let m = Monitor::all()
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|m| m.is_primary().unwrap_or(false))
                .ok_or("écran principal introuvable")?;
            m.capture_image()
                .map_err(|e| format!("capture de l'écran : {e}"))?
        }
    };
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, xcap::image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png.into_inner())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn capture_png() -> Result<Vec<u8>, String> {
    Err("Capture du jeu indisponible sous Linux : Roblox Studio ne tourne que sous Windows et macOS.".into())
}

/// Système de l'application (`windows`, `macos` ou `linux`) : l'interface en déduit la barre de titre (boutons de
/// macOS à gauche) et si Roblox Studio peut tourner sur ce poste (pas sous Linux).
#[tauri::command]
fn plateforme() -> &'static str {
    nom_plateforme()
}

fn nom_plateforme() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

#[tauri::command]
fn fenetre(window: WebviewWindow, action: String) -> Result<(), String> {
    match action.as_str() {
        "reduire" => window.minimize(),
        "agrandir" => {
            if window.is_maximized().unwrap_or(false) {
                window.unmaximize()
            } else {
                window.maximize()
            }
        }
        "fermer" => window.close(),
        "deplacer" => window.start_dragging(),
        _ => return Err(format!("Action de fenêtre inconnue : {action}")),
    }
    .map_err(|e| e.to_string())
}

/// Actions du menu du profil : relier un projet, page d'état du relais, accueil, recharger.
#[tauri::command]
fn action_forge(app: AppHandle, id: String) -> Result<(), String> {
    if !["relier", "etat", "accueil", "recharger"].contains(&id.as_str()) {
        return Err(format!("Action inconnue : {id}"));
    }
    on_menu(&app, &id);
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    let Ok(w) = main_window(app) else { return };
    match id {
        "relier" => {
            let home = app.state::<Home>().0.lock().unwrap().clone();
            if let Some(mut h) = home {
                h.set_query(Some("relier=1"));
                let _ = w.navigate(h);
            }
        }
        "etat" => {
            if let Some(e) = app.get_webview_window("etat") {
                let _ = e.set_focus();
            } else if let Ok(u) = format!("http://127.0.0.1:{}/", relay::PORT).parse() {
                let _ = WebviewWindowBuilder::new(app, "etat", WebviewUrl::External(u))
                    .title("UEFN Link · état du relais")
                    .inner_size(960.0, 720.0)
                    .build();
            }
        }
        "accueil" => {
            if let Ok(u) = normalize(&serveur(app)) {
                let _ = ouvrir(app, &u);
            }
        }
        "recharger" => {
            let _ = w.reload();
        }
        _ => {}
    }
}

/// Journal sur le disque (#597) : « Ouvrir le dossier des journaux » dans Réglages → Diagnostic.
#[tauri::command]
fn journal_ouvrir_dossier(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let d = pop_link::journal::dossier().ok_or("Le journal de Forge n'a pas pu être ouvert.")?;
    app.opener()
        .open_path(d.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("Dossier impossible à ouvrir : {e}"))
}

/// Les dernières lignes du journal, ajoutées au diagnostic copié (#597).
#[tauri::command]
fn journal_dernieres_lignes(n: Option<usize>) -> String {
    pop_link::journal::dernieres_lignes(n.unwrap_or(200).min(2000))
}

/// Version du système (« Microsoft Windows [version 10.0.26200.1234] », « macOS 15.2 », « Ubuntu 24.04 LTS »), pour
/// la ligne de démarrage du journal.
fn version_windows() -> String {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const SANS_FENETRE: u32 = 0x0800_0000;
        if let Ok(o) = std::process::Command::new("cmd")
            .args(["/c", "ver"])
            .creation_flags(SANS_FENETRE)
            .output()
        {
            let v = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !v.is_empty() {
                return v;
            }
        }
        "Windows (version inconnue)".into()
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|v| !v.is_empty())
            .map(|v| format!("macOS {v}"))
            .unwrap_or_else(|| "macOS (version inconnue)".into())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                    .map(|v| v.trim_matches('"').to_string())
            })
            .unwrap_or_else(|| "Linux".into())
    }
}

/// Un plantage Rust laisse une ligne « PANIQUE » (message et endroit) avant que Forge se ferme (#597).
fn noter_les_plantages() {
    let avant = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(message inconnu)".into());
        let ou = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let fil = std::thread::current().name().unwrap_or("?").to_string();
        pop_link::journal::ecrire("PANIQUE", "forge", &format!("{msg} ({ou}, fil {fil})"));
        avant(info);
    }));
}

fn main() {
    noter_les_plantages();
    tauri::Builder::default()
        // En premier : un second lancement (clic sur un lien pop-roblox://) passe son lien à la fenêtre ouverte.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Ok(w) = main_window(app) {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(Home(Mutex::new(None)))
        .manage(local::Serveur::default())
        .manage(relay::Relay::default())
        .manage(Cible::default())
        .manage(dictee::Dictee::default())
        .manage(direct::Directs::default())
        .manage(Reprises::default())
        .invoke_handler(tauri::generate_handler![
            capture_jeu,
            bilan_poste,
            outils_ia,
            lancer_agent,
            ouvrir_uefn,
            etat_lancement,
            apps_ia,
            consigne_mon_ia,
            ouvrir_ia,
            activer_mcp_auto,
            start,
            forge_version,
            projets,
            etat_relais,
            corriger_adresse_relais,
            relier,
            importer,
            ignorer,
            projet_ouvert,
            liaison,
            fenetre,
            action_forge,
            choisir_dossier,
            fenetre_terminal,
            direct_ouvrir,
            direct_ecrire,
            direct_lire,
            direct_fermer,
            direct_interrompus,
            direct_reprendre,
            direct_oublier,
            direct_relancer,
            direct_mode,
            direct_autoriser,
            connexion_claude,
            claude_installer,
            codex_installer,
            connexion_codex,
            cursor_installer,
            connexion_cursor,
            gemini_installer,
            connexion_gemini,
            direct_actifs,
            dictee::dictee_etat,
            dictee::dictee_telecharger,
            dictee::dictee_debut,
            dictee::dictee_fin,
            dictee::dictee_partiel,
            dictee::dictee_preparer,
            blender_etat,
            blender_installer,
            blender_tester,
            blender_galerie,
            blender_fichier,
            blender_supprimer,
            texte_creer,
            lowmesh_reduire,
            creation_garder,
            journal_ouvrir_dossier,
            journal_dernieres_lignes,
            plateforme
        ])
        .setup(|app| {
            // Le serveur local d'abord : la page locale l'attend avant d'ouvrir POP.
            local::demarrer(app.handle());
            // Journal sur le disque (#597) : %LOCALAPPDATA%\app.pop.roblox\logs\forge.log.
            if let Ok(d) = app.path().app_log_dir() {
                if pop_link::journal::ouvrir(&d).is_ok() {
                    let v = app.package_info().version.to_string();
                    std::thread::spawn(move || {
                        pop_link::journal::info(
                            "forge",
                            &format!("démarrage de POP Roblox {v} · {}", version_windows()),
                        )
                    });
                }
            }
            let h = app.handle().clone();
            let b = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("POP Roblox");
            // Barre de titre dessinée par la page (#78). macOS : les boutons natifs (fermer, réduire, agrandir)
            // restent, à gauche, par-dessus la barre de la page, qui leur laisse la place (issue #3).
            #[cfg(target_os = "macos")]
            let b = b
                .decorations(true)
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
            #[cfg(not(target_os = "macos"))]
            let b = b.decorations(false);
            let w = b
                .inner_size(1400.0, 900.0)
                .min_inner_size(900.0, 600.0)
                .center()
                // Fond noir dès l'ouverture (#690) : plus d'éclair blanc avant l'écran de démarrage ni pendant le
                // chargement de /forge.
                .background_color(tauri::window::Color(0, 0, 0, 255))
                // Glisser-déposer HTML5 de la page (#757 : ranger les agents, déposer une image) : sous Windows, le
                // gestionnaire de fichiers déposés de Tauri l'intercepte sinon.
                .disable_drag_drop_handler()
                .on_navigation(move |u| autorise(&h, u))
                .build()?;
            *app.state::<Home>().0.lock().unwrap() = w.url().ok();
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                // L'installateur enregistre pop-roblox:// ; on le refait au lancement (copie portable, mise à jour,
                // AppImage sous Linux). macOS : le schéma vient de l'Info.plist du paquet .app.
                #[cfg(any(windows, target_os = "linux"))]
                let _ = app.deep_link().register_all();
                if let Ok(Some(liens)) = app.deep_link().get_current() {
                    if let Some(l) = liens.first() {
                        recevoir_lien(app.handle(), l.as_str());
                    }
                }
                let h = app.handle().clone();
                app.deep_link().on_open_url(move |e| {
                    if let Some(l) = e.urls().first() {
                        recevoir_lien(&h, l.as_str());
                    }
                });
            }
            let h = app.handle().clone();
            tauri::async_runtime::spawn(async move { relay::demarrer(&h).await });
            relay::suivre(app.handle().clone());
            relay::surveiller(app.handle().clone());
            // Le relais voit UEFN se fermer même si la page ne lit pas l'état du lancement (#881) : sans cette
            // observation, un clic juste après la fermeture lançait un UEFN qui s'arrêtait aussitôt.
            std::thread::spawn(|| loop {
                pop_link::poste::lancement();
                std::thread::sleep(std::time::Duration::from_secs(2));
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("POP Roblox n'a pas pu démarrer")
        .run(|app, e| {
            // Fermer Forge arrête les outils lancés en direct (#466).
            if let tauri::RunEvent::Exit = e {
                pop_link::journal::info("forge", "arrêt de POP Roblox");
                app.state::<direct::Directs>().tout_arreter();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::{check, cible_de, normalize, page_pop};

    /// Issue #3 : la plateforme annoncée à l'interface est celle de la compilation.
    #[test]
    fn plateforme_du_systeme() {
        let p = super::plateforme();
        assert!(["windows", "macos", "linux"].contains(&p));
        assert_eq!(p == "windows", cfg!(windows));
        assert_eq!(p == "macos", cfg!(target_os = "macos"));
        assert!(!super::version_windows().is_empty());
    }

    #[test]
    fn seul_le_serveur_local_s_ouvre_dans_la_fenetre() {
        let s = super::local::adresse()
            .as_str()
            .trim_end_matches('/')
            .to_string();
        assert_eq!(s, format!("http://127.0.0.1:{}", pop_server::PORT_DEFAUT));
        assert!(page_pop(
            &s,
            &url::Url::parse(&format!("{s}/forge?map=3")).unwrap()
        ));
        assert!(!page_pop(
            &s,
            &url::Url::parse(&format!("{s}/parametres")).unwrap()
        ));
        assert!(!page_pop(
            &s,
            &url::Url::parse("http://127.0.0.1:8080/forge").unwrap()
        ));
        assert!(!page_pop(
            &s,
            &url::Url::parse("https://pop-uefn.com/forge").unwrap()
        ));
    }

    #[test]
    fn liens_pop_roblox() {
        assert_eq!(cible_de("pop-roblox://map/12").as_deref(), Some("map=12"));
        assert_eq!(
            cible_de("pop-roblox://map/12/tache/3/").as_deref(),
            Some("map=12&tache=3")
        );
        assert_eq!(cible_de("pop-roblox://map/12&x=1"), None);
        assert_eq!(cible_de("pop-roblox://map/../reglages"), None);
        assert_eq!(cible_de("https://map/12"), None);
    }

    use std::io::{Read, Write};

    /// Petit serveur d'une seule réponse sur un port libre ; rend son adresse.
    fn serveur(reponse: &'static str) -> tauri::Url {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = l.accept() {
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf);
                let _ = s.write_all(reponse.as_bytes());
            }
        });
        normalize(&format!("http://127.0.0.1:{port}")).unwrap()
    }

    #[test]
    fn verification_du_serveur() {
        let pop = serveur("HTTP/1.1 401 Unauthorized\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}");
        assert!(tauri::async_runtime::block_on(check(&pop)).is_ok());
        let autre = serveur("HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok");
        let e = tauri::async_runtime::block_on(check(&autre)).unwrap_err();
        assert!(e.contains("pas un serveur POP"), "{e}");
        let ferme = normalize("http://127.0.0.1:1").unwrap();
        let e = tauri::async_runtime::block_on(check(&ferme)).unwrap_err();
        assert!(e.contains("ne répond pas"), "{e}");
    }

    #[test]
    fn projets_recents() {
        let ini = "[/Script/X]\nRecentlyOpenedProjectFiles=(ProjectName=\"C:/Users/ben/Documents/Fortnite Projects/VaultRush/VaultRush.uefnproject\",LastOpenTime=1)\nAutre=D:/UEFN/Grass Cutter/Grass Cutter.uefnproject\n";
        let p = super::chemins_uefnproject(ini);
        assert_eq!(p.len(), 2, "{p:?}");
        assert!(p[0].to_string_lossy().ends_with("VaultRush"));
        assert!(p[1].to_string_lossy().ends_with("Grass Cutter"));
    }

    #[test]
    fn adresses() {
        assert_eq!(
            normalize("pop.exemple.fr").unwrap().as_str(),
            "https://pop.exemple.fr/"
        );
        assert_eq!(
            normalize(" http://192.168.1.20:8080/organiseur?x=1 ")
                .unwrap()
                .as_str(),
            "http://192.168.1.20:8080/"
        );
        assert_eq!(
            normalize("192.168.1.20:8080").unwrap().as_str(),
            "http://192.168.1.20:8080/"
        );
        assert_eq!(
            normalize("localhost:8080").unwrap().as_str(),
            "http://localhost:8080/"
        );
        assert!(normalize("").is_err());
        assert!(normalize("ftp://pop.exemple.fr").is_err());
        assert!(normalize("file:///C:/x").is_err());
    }
}
