//! Relais local entre Roblox Studio (sur le PC du créateur) et POP Roblox.
//!
//! Bibliothèque utilisée par `pop-link` (`main.rs`, ligne de commande) et par POP Roblox, qui fait tourner le relais
//! dans son propre processus : [`start`] démarre le relais et rend une [`Handle`] (état, journal, arrêt). Chaque
//! liaison relie une map de POP à une place ouverte dans Roblox Studio (par son nom) ; le relais pilote Studio par
//! son serveur MCP intégré (stdio, [`studio`]).
pub mod blender;
pub mod galerie;
pub mod journal;
pub mod lowmesh;
pub mod poste;
pub mod studio;
pub mod texte3d;

use anyhow::{anyhow, bail, Context, Result};
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Config {
    pub server: String,
    pub token: String,
    /// Place Roblox de l'ancienne liaison unique (voir `links`).
    pub project: String,
    pub map: String,
    /// Commande qui lance le serveur MCP de Roblox Studio (programme puis arguments), si celle par défaut ne convient
    /// pas (voir [`studio::commande_par_defaut`]).
    #[serde(default)]
    pub studio_mcp: Vec<String>,
    /// Liaisons : une place Roblox (son nom dans Studio) = une map POP, chacune avec son jeton.
    #[serde(default)]
    pub links: Vec<ProjLink>,
    /// Places que la personne a choisi d'ignorer (« Ignorer », #153) : jamais reliées ni proposées.
    #[serde(default)]
    pub ignores: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ProjLink {
    /// Nom de la place dans Roblox Studio (le champ garde son nom d'origine pour les fichiers déjà écrits).
    pub project: String,
    pub map: String,
    pub token: String,
}

/// Adresse de POP et code intégrés à la fin de pop-link.exe quand il est téléchargé depuis POP.
pub fn embedded() -> Option<Value> {
    let exe = std::fs::read(std::env::current_exe().ok()?).ok()?;
    let tail = &exe[exe.len().saturating_sub(4096)..];
    let txt = String::from_utf8_lossy(tail);
    let i = txt.rfind("#POPLINK#")?;
    let j = txt[i..].find("#END#")? + i;
    serde_json::from_str(&txt[i + 9..j]).ok()
}

/// Dossier des données de POP Roblox hors de la base (Blender, terrain…), qui ne bouge pas avec les mises à jour :
/// `%LOCALAPPDATA%\POP Roblox` sous Windows, `~/Library/Application Support/POP Roblox` sous macOS,
/// `$XDG_DATA_HOME/POP Roblox` (ou `~/.local/share/POP Roblox`) sous Linux.
pub fn dossier_donnees() -> PathBuf {
    dossier_donnees_avec(|k| std::env::var_os(k))
}

fn dossier_donnees_avec(lire: impl Fn(&str) -> Option<std::ffi::OsString>) -> PathBuf {
    let base = if cfg!(windows) {
        lire("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        lire("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        lire("XDG_DATA_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| lire("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("POP Roblox")
}

pub fn config_path() -> PathBuf {
    if let Ok(p) = std::env::var("POP_LINK_CONFIG") {
        return PathBuf::from(p);
    }
    let base = if cfg!(windows) {
        std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."))
    } else if cfg!(target_os = "macos") {
        std::env::var("HOME")
            .map(|h| PathBuf::from(h).join("Library/Application Support"))
            .unwrap_or_else(|_| PathBuf::from("."))
    } else {
        std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|_| PathBuf::from("."))
    };
    base.join("pop-roblox-link").join("config.json")
}

pub fn load() -> Result<Config> {
    let p = config_path();
    let s = std::fs::read_to_string(&p).with_context(|| format!("Pas encore appairé ({}). Lancez d'abord : pop-link pair <adresse POP> <code> <dossier du projet>", p.display()))?;
    Ok(serde_json::from_str(&s)?)
}

pub fn save(c: &Config) -> Result<()> {
    let p = config_path();
    std::fs::create_dir_all(p.parent().unwrap())?;
    std::fs::write(&p, serde_json::to_string_pretty(c)?)?;
    Ok(())
}

// ---------- État partagé (page locale, Forge) ----------

/// État d'une liaison (une place Roblox), tel que l'affichent la page locale et POP Roblox.
#[derive(Default, Clone, Serialize)]
pub struct Ui {
    /// Liaison avec POP : « connexion… », « connecté », « hors ligne ».
    pub relay: String,
    /// Roblox Studio (place ouverte et MCP qui répond) : « ? », « connecté », « fermé ». Le champ garde son nom
    /// d'origine (lu par l'application).
    pub uefn: String,
    /// Nom de la place dans Studio.
    pub project: String,
    pub map: String,
    /// Commande du serveur MCP de Studio (stdio).
    pub mcp_url: String,
    /// Le plus récent d'abord, 100 au plus : (heure, action, résultat).
    pub journal: Vec<(String, String, String)>,
    pub tools: Vec<String>,
    /// Pourquoi la dernière connexion à POP a échoué (#602) : « certificat », « refusee », « reseau », ou vide.
    pub cause: String,
}

/// Cause d'un échec de connexion du relais à POP (#602), pour dire à l'utilisateur quoi faire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Le serveur coupe la connexion sécurisée : adresse que son certificat ne couvre pas (ancienne adresse, IP).
    Certificat,
    /// POP refuse la liaison (jeton révoqué ou inconnu).
    Refusee,
    /// Réseau : DNS, connexion refusée, délai dépassé.
    Reseau,
}

impl Cause {
    pub fn de(e: &tokio_tungstenite::tungstenite::Error) -> Cause {
        use tokio_tungstenite::tungstenite::Error as E;
        match e {
            E::Http(r) if matches!(r.status().as_u16(), 401 | 403) => Cause::Refusee,
            E::Tls(_) => Cause::Certificat,
            E::Io(io) => {
                // rustls remonte une alerte TLS ou un certificat refusé comme une erreur d'entrée-sortie.
                let t = io.to_string().to_lowercase();
                if io.kind() == std::io::ErrorKind::InvalidData
                    || ["alert", "certificate", "tls", "handshake"]
                        .iter()
                        .any(|m| t.contains(m))
                {
                    Cause::Certificat
                } else {
                    Cause::Reseau
                }
            }
            _ => Cause::Reseau,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Cause::Certificat => "certificat",
            Cause::Refusee => "refusee",
            Cause::Reseau => "reseau",
        }
    }
    pub fn message(self) -> &'static str {
        match self {
            Cause::Certificat => {
                "Adresse de POP refusée par le serveur (certificat) : vérifiez l'adresse du relais"
            }
            Cause::Refusee => "Liaison refusée par POP : reliez ce projet de nouveau",
            Cause::Reseau => "POP injoignable (réseau)",
        }
    }
}

type Shared = Arc<Mutex<Ui>>;
/// États des projets reliés, partagés avec la page locale : la liste grandit quand un projet est relié à chaud (#153).
type Uis = Arc<Mutex<Vec<Shared>>>;
/// Places reliées, partagées par toutes les liaisons.
type Projets = Arc<Mutex<Vec<String>>>;

/// Note une action réussie ou un état : `INFO` dans `forge.log`.
fn log(ui: &Shared, action: &str, res: &str) {
    noter(ui, action, res, false)
}

/// Note un échec (connexion perdue ou refusée, commande en erreur) : `ERREUR` dans `forge.log` (#627).
fn log_erreur(ui: &Shared, action: &str, res: &str) {
    noter(ui, action, res, true)
}

/// Résultat d'une commande pour Studio : « ok » en `INFO`, « erreur : … » en `ERREUR`.
fn log_resultat(ui: &Shared, action: &str, r: &Result<Value>) {
    match r {
        Ok(_) => log(ui, action, "ok"),
        Err(e) => log_erreur(ui, action, &format!("erreur : {e:#}")),
    }
}

fn noter(ui: &Shared, action: &str, res: &str, erreur: bool) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let hms = format!(
        "{:02}:{:02}:{:02}",
        (now / 3600 + 1) % 24,
        now / 60 % 60,
        now % 60
    );
    let mut u = ui.lock().unwrap();
    u.journal.insert(
        0,
        (hms, action.to_string(), res.chars().take(200).collect()),
    );
    u.journal.truncate(100);
    println!("[{}] {action} → {res}", u.journal[0].0);
    // Sur le disque aussi, quand Forge a ouvert le journal (#597) ; secrets masqués.
    let ligne = format!("{} · {action} → {res}", u.map);
    if erreur {
        journal::erreur("relais", &ligne)
    } else {
        journal::info("relais", &ligne)
    }
}

// ---------- Pilote : Roblox Studio via son serveur MCP (stdio) ----------

struct Link {
    cfg: Config,
    studio: studio::Studio,
    /// La place de la liaison est ouverte dans un Studio relié au MCP (« connected » pour POP).
    uefn: bool,
    last_actors: String,
    ui: Shared,
}

/// Actions d'UEFN sans équivalent dans Roblox Studio : refusées avec un message clair.
const SANS_EQUIVALENT: &[&str] = &[
    "write_file",
    "delete_file",
    "rename_file",
    "actor_blockout",
    "actor_scatter",
    "mesh_lot",
    "mesh_spawn",
    "island_settings",
    "asset_import",
    "asset_delete",
    "actor_props",
    "device_catalog",
    "compile",
    "push_session",
    "lore_checkin",
    "capture_island",
    "catalog_scan",
    "catalog_validate",
    "terrain_info",
    "terrain_paint",
    "terrain_restore",
    "modular_build",
    "dress_build",
    "modular_undo",
    "render_topview",
];

fn ids_de(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect()
}

/// Arguments d'une création, vérifiés avant d'aller dans Studio : classe permise, nombres attendus.
fn args_poser(a: &Value) -> Result<Value> {
    let like = a["like"].as_str().unwrap_or("").trim();
    let class = a["class"].as_str().unwrap_or("").trim();
    if like.is_empty() && !studio::CLASSES_POSABLES.contains(&class) {
        bail!(
            "Classe non posable : « {class} ». Classes permises : {}.",
            studio::CLASSES_POSABLES.join(", ")
        );
    }
    for k in ["location", "rotation", "size"] {
        if !a[k].is_null()
            && !a[k]
                .as_array()
                .is_some_and(|v| v.len() == 3 && v.iter().all(|x| x.is_number()))
        {
            bail!("{k} : trois nombres attendus.");
        }
    }
    let mut out = json!({});
    for k in [
        "class", "like", "name", "folder", "location", "rotation", "size", "anchored", "color",
        "material", "props",
    ] {
        if !a[k].is_null() {
            out[k] = a[k].clone();
        }
    }
    Ok(out)
}

/// Arguments d'une écriture de script, vérifiés avant d'aller dans Studio : classe, taille, RunContext.
fn args_script(a: &Value) -> Result<Value> {
    let source = a["source"]
        .as_str()
        .ok_or_else(|| anyhow!("source manquante"))?;
    if source.len() > studio::SOURCE_MAX {
        bail!(
            "Source trop longue : {} octets, {} au plus (limite de Roblox).",
            source.len(),
            studio::SOURCE_MAX
        );
    }
    let id = a["id"].as_str().unwrap_or("").trim();
    let mut out = json!({ "source": source });
    if id.is_empty() {
        let class = a["class"].as_str().unwrap_or("").trim();
        if !studio::CLASSES_SCRIPTS.contains(&class) {
            bail!(
                "Classe de script inconnue : « {class} ». Classes permises : {}.",
                studio::CLASSES_SCRIPTS.join(", ")
            );
        }
        let name = a["name"].as_str().unwrap_or("").trim();
        let parent = a["parent"].as_str().unwrap_or("").trim();
        if name.is_empty() || parent.is_empty() {
            bail!("name et parent requis pour créer un script.");
        }
        out["class"] = json!(class);
        out["name"] = json!(name);
        out["parent"] = json!(parent);
    } else {
        out["id"] = json!(id);
    }
    if let Some(rc) = a["run_context"].as_str().filter(|r| !r.is_empty()) {
        if !["Legacy", "Server", "Client"].contains(&rc) {
            bail!("run_context : Legacy, Server ou Client.");
        }
        out["run_context"] = json!(rc);
    }
    Ok(out)
}

impl Link {
    /// Studio est « connecté » pour cette liaison si sa place est ouverte dans un Studio relié au MCP.
    async fn studio_ici(&mut self) -> bool {
        self.studio.alive().await && self.studio.place_ouverte()
    }

    fn need_studio(&self) -> Result<()> {
        if !self.uefn {
            bail!(
                "Roblox Studio est fermé, son serveur MCP n'est pas activé, ou la place « {} » n'y est pas ouverte.",
                self.cfg.project
            );
        }
        Ok(())
    }

    async fn exec(&mut self, action: &str, a: &Value) -> Result<Value> {
        let ids = ids_de(&a["ids"]);
        let mut out = json!({});
        if SANS_EQUIVALENT.contains(&action) {
            bail!("« {action} » est un outil d'UEFN sans équivalent dans Roblox Studio : indisponible dans POP Roblox.");
        }
        // Pendant un test de jeu, Studio refuse toute modification (« Edit datamodel is not available in Play
        // mode ») : POP refuse tout de suite, avec la marche à suivre.
        if MODIFICATIONS.contains(&action) && self.uefn {
            self.studio.verifier_edition().await?;
        }
        match action {
            // Après une action, seulement les instances créées ou modifiées (`changed`) et les identifiants qui ne
            // sont plus valables (`removed`) : POP met son dernier état connu à jour sans relire toute la place.
            "actor_update" | "actor_update_raw" | "actor_organize" => {
                self.need_studio()?;
                let (fiches, partis) = self.studio.modifier(&a["patches"]).await?;
                out["changed"] = json!(fiches);
                out["removed"] = json!(partis);
            }
            "actor_spawn" => {
                self.need_studio()?;
                let (id, fiches) = self.studio.poser(&args_poser(a)?).await?;
                out["created_ids"] = json!([id]);
                out["changed"] = json!(fiches);
                out["removed"] = json!([]);
            }
            // Blender → Roblox : asset envoyé par l'Assets API, mis dans la place (annulable : POP supprime l'instance).
            "asset_insert" => {
                self.need_studio()?;
                let id = a["asset_id"].as_i64().filter(|i| *i > 0);
                let Some(id) = id else {
                    bail!("asset_id : identifiant d'asset Roblox attendu.");
                };
                let mut b = json!({ "asset_id": id });
                for k in ["name", "folder", "location", "attendu", "texture"] {
                    if !a[k].is_null() {
                        b[k] = a[k].clone();
                    }
                }
                let (cree, fiches, infos) = self.studio.inserer(&b).await?;
                out["created_ids"] = json!([cree]);
                out["changed"] = json!(fiches);
                out["removed"] = json!([]);
                for (k, v) in infos.as_object().cloned().unwrap_or_default() {
                    out[k] = v;
                }
            }
            "actor_duplicate" => {
                self.need_studio()?;
                let (crees, fiches) = self.studio.dupliquer(&ids).await?;
                out["created_ids"] = json!(crees);
                out["changed"] = json!(fiches);
                out["removed"] = json!([]);
            }
            "actor_delete" => {
                self.need_studio()?;
                // La sauvegarde repart vers POP, qui la garde dans l'action d'annulation.
                out["saved"] = json!(self.studio.supprimer(&ids).await?);
                out["changed"] = json!([]);
                out["removed"] = json!(ids);
            }
            "actor_restore" => {
                self.need_studio()?;
                let (crees, fiches) = self
                    .studio
                    .restaurer(a["saved"].as_str().unwrap_or(""))
                    .await?;
                out["created_ids"] = json!(crees);
                out["changed"] = json!(fiches);
                out["removed"] = json!([]);
            }
            // Scripts (étape 3).
            "script_list" => {
                self.need_studio()?;
                out = self
                    .studio
                    .scripts(a["query"].as_str().unwrap_or(""))
                    .await?;
            }
            "script_read" => {
                self.need_studio()?;
                out = self
                    .studio
                    .lire_script(a["id"].as_str().unwrap_or(""))
                    .await?;
            }
            "script_write" => {
                self.need_studio()?;
                out = self.studio.ecrire_script(&args_script(a)?).await?;
                out["changed"] = out["actors"].take();
                if out["created"] == true {
                    out["created_ids"] = json!([out["id"]]);
                }
                if out["removed"].as_array().is_none() {
                    out["removed"] = json!([]);
                }
            }
            "luau_run" => {
                self.need_studio()?;
                let code = a["code"].as_str().unwrap_or("");
                if code.trim().is_empty() {
                    bail!("code vide");
                }
                let (txt, verif) = self.studio.executer(code).await?;
                out["output"] = json!(txt);
                out["syntaxe"] = verif.note();
            }
            // Corbeille de POP (`ServerStorage.POP_Corbeille`) : taille, et vidage (validé par un humain côté POP).
            "studio_info" => {
                self.need_studio()?;
                let jeu = self.studio.test_en_cours().await;
                out["test_en_cours"] = json!(jeu);
                out["corbeille"] = if jeu {
                    Value::Null
                } else {
                    self.studio.corbeille().await.unwrap_or(Value::Null)
                };
            }
            "trash_empty" => {
                self.need_studio()?;
                out = self.studio.vider_corbeille().await?;
            }
            "actor_select" => {
                self.need_studio()?;
                out["selected"] = json!(self.studio.selectionner(&ids).await?);
            }
            "refresh_actors" => {
                self.need_studio()?;
                out["actors"] = json!(self.studio.lister().await?);
            }
            "start_session" => {
                self.need_studio()?;
                out["result"] = self.studio.jouer(true).await?;
            }
            "stop_session" => {
                self.need_studio()?;
                out["result"] = self.studio.jouer(false).await?;
            }
            "session_output" => {
                self.need_studio()?;
                out["output"] = self.studio.sortie(a).await?;
            }
            "save_level" => {
                self.need_studio()?;
                out["result"] = json!(self.studio.enregistrer().await?);
            }
            // Voir le jeu : capture de Studio, rendue en images MCP (`_images`).
            "screen_capture" => {
                self.need_studio()?;
                out = self.studio.capture(a).await?;
            }
            // Jouer pendant un test : outils de joueur de Studio, refusés si aucun test ne tourne.
            "play_navigate" | "play_keyboard" | "play_mouse" => {
                self.need_studio()?;
                let outil = match action {
                    "play_navigate" => "character_navigation",
                    "play_keyboard" => "user_keyboard_input",
                    _ => "user_mouse_input",
                };
                out = self.studio.joueur(outil, a).await?;
            }
            // Recherche d'assets (Creator Store) ; vignettes en images si l'agent les demande (6 au plus).
            "asset_search" => {
                self.need_studio()?;
                out = self.studio.chercher_assets(a).await?;
                if a["images"].as_bool() == Some(true) {
                    let ids: Vec<String> = out["results"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|r| r["asset_id"].as_str().map(String::from))
                        .collect();
                    match studio::vignettes(&ids, 6).await {
                        Ok((images, urls)) => {
                            for r in out["results"].as_array_mut().into_iter().flatten() {
                                if let Some((_, u)) = urls.iter().find(|(i, _)| r["asset_id"] == *i)
                                {
                                    r["image_url"] = json!(u);
                                }
                            }
                            out["_images"] = json!(images);
                        }
                        Err(e) => out["vignettes_erreur"] = json!(format!("{e:#}")),
                    }
                }
            }
            // Blender installé ? Sans réseau, même sans Studio (studio_status, avant blender_build).
            "blender_etat" => {
                out = blender::etat_local();
            }
            // Bibliothèque (#955) : POP lit en morceaux un modèle de la galerie Blender, puis note sa publication.
            "blender_galerie_lire" => {
                let o = a["offset"].as_u64().unwrap_or(0) as usize;
                let id = a["id"].as_str().unwrap_or("");
                out =
                    galerie::morceau(&galerie::dossier(), id, a["quoi"].as_str().unwrap_or(""), o)?;
            }
            "blender_galerie_publie" => {
                let (id, asset) = (a["id"].as_str().unwrap_or(""), a["asset_id"].as_i64());
                galerie::marquer_publie(&galerie::dossier(), id, asset.unwrap_or(0))?;
            }
            "blender_run" => {
                for (k, v) in blender_run(a)
                    .await?
                    .as_object()
                    .cloned()
                    .unwrap_or_default()
                {
                    out[k] = v;
                }
            }
            _ => bail!("action inconnue : {action}"),
        }
        Ok(out)
    }
}

/// Actions qui modifient la place : refusées pendant un test de jeu.
const MODIFICATIONS: &[&str] = &[
    "actor_update",
    "actor_update_raw",
    "actor_organize",
    "actor_spawn",
    "asset_insert",
    "actor_duplicate",
    "actor_delete",
    "actor_restore",
    "script_write",
    "luau_run",
    "trash_empty",
];

/// Version du protocole entre le relais et le serveur (#158). À augmenter, avec `RELAY_PROTO` dans
/// `server/src/uefn.rs`, chaque fois que le relais apprend une action : un relais plus ancien est alors signalé
/// « périmé » dans POP. 1 = relais d'avant #158, qui n'annonce rien. 4 : relais de Roblox Studio (étape 2). 5 : scripts
/// (`script_list`, `script_read`, `script_write`, `luau_run`). 6 : `asset_insert` (Blender → Roblox). 7 : vérification de
/// syntaxe, refus pendant un test de jeu, sortie par test (`tout`), `studio_info` et `trash_empty` (corbeille). 8 : voir
/// et jouer (`screen_capture`, `play_navigate`, `play_keyboard`, `play_mouse`), `asset_search`, `blender_etat`,
/// scripts d'un asset inséré.
pub const PROTO: u32 = 8;

/// Commande externe lancée sans fenêtre (#410) : depuis POP Roblox (application fenêtrée), Windows ouvrirait sinon une
/// console noire à chaque appel, ce qui ressemble à un virus.
pub fn commande(prog: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(prog);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// Application qui fait tourner le relais, annoncée au serveur dans `hello` (#404) : « pop-link » par défaut,
/// « forge » quand POP Roblox l'a dit avec `set_app`. POP sait ainsi qu'un ancien pop-link.exe est encore utilisé.
static APP: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// À appeler une fois, avant `start`, par l'application qui embarque le relais (POP Roblox).
pub fn set_app(name: &'static str) {
    let _ = APP.set(name);
}

pub fn app_name() -> &'static str {
    APP.get().copied().unwrap_or("pop-link")
}

// ---------- Boucle principale ----------

/// Relais démarré par [`start`] : un état par place reliée, l'ajout d'une liaison à chaud (#153) et l'arrêt.
pub struct Handle {
    uis: Uis,
    tasks: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    base: Config,
    projets: Projets,
}

impl Handle {
    /// Copie de l'état de chaque liaison (relais, Studio, journal…).
    pub fn status(&self) -> Vec<Ui> {
        self.uis
            .lock()
            .unwrap()
            .iter()
            .map(|u| u.lock().unwrap().clone())
            .collect()
    }

    /// Places reliées par ce relais.
    pub fn projets(&self) -> Vec<String> {
        self.projets.lock().unwrap().clone()
    }

    /// Relie une place de plus sans redémarrer le relais (#153). Faux si son nom est vide ou si elle est déjà reliée.
    pub fn ajouter(&self, l: &ProjLink) -> bool {
        journal::secret(&l.token);
        let place = l.project.trim().to_string();
        if place.is_empty() || self.projets().iter().any(|p| meme_place(p, &place)) {
            return false;
        }
        self.projets.lock().unwrap().push(place.clone());
        let mut c = self.base.clone();
        c.project = place.clone();
        c.map = l.map.clone();
        c.token = l.token.clone();
        let studio = studio::Studio::new(c.studio_mcp.clone(), &place);
        let ui: Shared = Arc::new(Mutex::new(Ui {
            relay: "connexion…".into(),
            uefn: "?".into(),
            project: c.project.clone(),
            map: c.map.clone(),
            mcp_url: studio.libelle(),
            ..Default::default()
        }));
        self.uis.lock().unwrap().push(ui.clone());
        println!("  · place « {} » → map « {} »", c.project, c.map);
        let mut link = Link {
            studio,
            cfg: c,
            uefn: false,
            last_actors: String::new(),
            ui,
        };
        self.tasks.lock().unwrap().push(tokio::spawn(async move {
            let mut backoff = 1;
            loop {
                match session(&mut link).await {
                    Ok(()) => backoff = 1,
                    Err(e) => {
                        link.ui.lock().unwrap().relay = "hors ligne".into();
                        log_erreur(&link.ui, "connexion", &format!("{e:#}"));
                    }
                }
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                backoff = (backoff * 2).min(30);
            }
        }));
        true
    }

    /// Arrête le relais : coupe la liaison avec POP et ne pilote plus Studio.
    pub fn stop(&self) {
        for t in self.tasks.lock().unwrap().iter() {
            t.abort();
        }
    }

    /// Sert la page d'état locale sur un port déjà réservé par l'appelant (POP Roblox le réserve avant de
    /// démarrer, pour ne pas lancer un second relais à côté d'un `pop-link` ouvert).
    pub fn serve_status(&self, l: std::net::TcpListener) -> tokio::task::JoinHandle<()> {
        let uis = self.uis.clone();
        tokio::spawn(async move {
            l.set_nonblocking(true).ok();
            if let Ok(l) = tokio::net::TcpListener::from_std(l) {
                let _ = axum::serve(l, status_router(uis)).await;
            }
        })
    }

    /// Vrai quand plus aucune liaison ne tourne (après [`Handle::stop`]).
    pub fn stopped(&self) -> bool {
        self.tasks.lock().unwrap().iter().all(|t| t.is_finished())
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Même place : noms égaux sans tenir compte de la casse, des espaces autour ni de l'extension `.rbxl`.
pub fn meme_place(a: &str, b: &str) -> bool {
    let n = |s: &str| {
        let s = s.trim().to_lowercase();
        s.strip_suffix(".rbxl")
            .or_else(|| s.strip_suffix(".rbxlx"))
            .map(String::from)
            .unwrap_or(s)
    };
    n(a) == n(b)
}

/// Ancien nom de [`meme_place`] (les liaisons étaient des dossiers de projets UEFN).
pub fn meme_dossier(a: &str, b: &str) -> bool {
    meme_place(a, b)
}

/// Démarre le relais pour chaque place de la configuration (à appeler dans un runtime tokio).
/// Ne sert pas la page d'état locale : c'est le rôle de [`run`] (ligne de commande).
pub fn start(cfg: Config) -> Result<Handle> {
    // Liaisons : plusieurs, ou l'ancienne liaison unique.
    let links: Vec<ProjLink> = if cfg.links.is_empty() {
        vec![ProjLink {
            project: cfg.project.clone(),
            map: cfg.map.clone(),
            token: cfg.token.clone(),
        }]
    } else {
        cfg.links.clone()
    };
    println!(
        "Relais Roblox Studio · {} place(s) reliée(s) à {}",
        links.len(),
        cfg.server
    );
    for l in &links {
        journal::secret(&l.token);
    }
    journal::info(
        "relais",
        &format!(
            "démarrage : {} place(s) reliée(s) à {}",
            links.len(),
            cfg.server
        ),
    );
    let h = Handle {
        uis: Default::default(),
        tasks: Default::default(),
        base: cfg.clone(),
        projets: Default::default(),
    };
    for l in &links {
        if !h.ajouter(l) && l.project.trim().is_empty() {
            println!("  ! liaison sans nom de place, ignorée (map « {} »)", l.map);
        }
    }
    if h.uis.lock().unwrap().is_empty() {
        bail!(
            "Aucune place Roblox reliée dans la configuration ({}).",
            config_path().display()
        );
    }
    Ok(h)
}

/// `pop-link run` : relais et page d'état locale, jusqu'à la fermeture de la fenêtre.
pub async fn run(port: u16) -> Result<()> {
    let h = start(load()?)?;
    println!("Page d'état : http://127.0.0.1:{port}  (laissez cette fenêtre ouverte)");
    local_page(h.uis.clone(), port).await;
    futures::future::pending::<()>().await;
    Ok(())
}

/// Outils de Studio annoncés à POP (`t: tools`).
fn message_outils(link: &Link) -> Value {
    json!({ "t": "tools", "url": link.studio.libelle(), "tools": link.studio.tools.iter().map(|t| json!({ "name": t["name"], "description": t["description"] })).collect::<Vec<_>>(), "roles": link.studio.roles() })
}

fn noms_outils(link: &Link) -> Vec<String> {
    link.studio
        .tools
        .iter()
        .filter_map(|t| t["name"].as_str().map(String::from))
        .collect()
}

async fn session(link: &mut Link) -> Result<()> {
    let ws_url = link
        .cfg
        .server
        .replacen("http", "ws", 1)
        .trim_end_matches('/')
        .to_string()
        + "/api/relay/ws";
    let mut req = ws_url.into_client_request()?;
    req.headers_mut().insert(
        "authorization",
        format!("Bearer {}", link.cfg.token).parse()?,
    );
    // La cause dit quoi faire (#602) : « POP injoignable » pour tout cachait une ancienne adresse de POP.
    let (ws, _) = match tokio_tungstenite::connect_async(req).await {
        Ok(r) => r,
        Err(e) => {
            let cause = Cause::de(&e);
            link.ui.lock().unwrap().cause = cause.code().into();
            bail!("{} ({e})", cause.message());
        }
    };
    link.ui.lock().unwrap().cause.clear();
    let (mut sink, mut stream) = ws.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
    let writer = tokio::spawn(async move {
        while let Some(v) = rx.recv().await {
            if sink
                .send(Message::Text(v.to_string().into()))
                .await
                .is_err()
            {
                break;
            }
        }
    });
    link.ui.lock().unwrap().relay = "connecté".into();
    log(&link.ui, "connexion", "relié à POP");
    link.uefn = link.studio_ici().await;
    link.ui.lock().unwrap().uefn = if link.uefn {
        "connecté".into()
    } else {
        "fermé".into()
    };
    if let Some(e) = &link.studio.erreur {
        log_erreur(&link.ui, "Roblox Studio", e);
    }
    link.ui.lock().unwrap().tools = noms_outils(link);
    tx.send(message_outils(link)).ok();
    // `proto` (#158) : le serveur sait si ce relais connaît ses actions, sinon POP affiche « relais périmé ».
    tx.send(json!({ "t": "hello", "project": link.cfg.project, "uefn": if link.uefn { "connected" } else { "closed" }, "proto": PROTO, "app": app_name() }))?;
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    let mut n: u64 = 0;
    loop {
        tokio::select! {
            msg = stream.next() => {
                let Some(msg) = msg else { break };
                let Message::Text(t) = msg? else { continue };
                let v: Value = serde_json::from_str(&t)?;
                if v["t"] == "cmd" && a_part(v["action"].as_str().unwrap_or("")) {
                    let args = v["args"].clone();
                    repondre_plus_tard(tx.clone(), link.ui.clone(), v["id"].clone(), v["action"].as_str().unwrap_or("").to_string(), async move { blender_run(&args).await });
                } else if v["t"] == "cmd" {
                    let action = v["action"].as_str().unwrap_or("").to_string();
                    let r = link.exec(&action, &v["args"]).await;
                    let reply = match &r {
                        Ok(d) => json!({ "t": "result", "id": v["id"], "ok": true, "data": d }),
                        Err(e) => json!({ "t": "result", "id": v["id"], "ok": false, "error": format!("{e:#}") }),
                    };
                    log_resultat(&link.ui, &action, &r);
                    if let Some(a) = reply["data"]["actors"].as_array() { link.last_actors = json!(a).to_string(); }
                    tx.send(reply)?;
                }
            }
            _ = tick.tick() => {
                n += 1;
                if n % 2 == 0 {
                    let alive = link.studio_ici().await;
                    if alive != link.uefn {
                        link.uefn = alive;
                        link.ui.lock().unwrap().uefn = if alive { "connecté".into() } else { "fermé".into() };
                        let quoi = if alive {
                            "connecté".to_string()
                        } else {
                            format!("fermé{}", link.studio.erreur.as_deref().map(|e| format!(" ({e})")).unwrap_or_default())
                        };
                        log(&link.ui, "Roblox Studio", &quoi);
                        tx.send(json!({ "t": "status", "uefn": if alive { "connected" } else { "closed" } }))?;
                        if alive {
                            link.last_actors.clear();
                            link.ui.lock().unwrap().tools = noms_outils(link);
                            tx.send(message_outils(link)).ok();
                        }
                    }
                }
                // Dernier état connu de la place : toutes les 20 s (ou tout de suite après la connexion).
                if link.uefn && (n % 10 == 0 || link.last_actors.is_empty()) {
                    match link.studio.lister().await {
                        Ok(a) => {
                            let s = json!(a).to_string();
                            if s != link.last_actors { link.last_actors = s; tx.send(json!({ "t": "actors", "actors": a }))?; }
                        }
                        Err(e) => if link.last_actors.is_empty() { log_erreur(&link.ui, "instances", &format!("lecture impossible : {e:#}")); link.last_actors = "[]".into(); },
                    }
                }
            }
        }
    }
    writer.abort();
    bail!("connexion fermée par POP")
}
/// Script Blender isolé sur le PC (#351, #327) : rend le modèle glTF (ou garde le FBX avec `keep`), l'aperçu PNG
/// et le nombre de triangles. Sans `&mut Link` : il tourne à part, sans bloquer les autres commandes (#562).
async fn blender_run(a: &Value) -> Result<Value> {
    let mut out = json!({});
    // Script Blender isolé sur le PC (#351) : rend le modèle glTF, l'aperçu PNG et le nombre de triangles.
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let script = a["script"].as_str().unwrap_or("");
    if script.trim().is_empty() {
        bail!("Script Blender vide.");
    }
    let mut entrees = vec![];
    for f in a["files"].as_array().cloned().unwrap_or_default() {
        let data = b64
            .decode(f["data"].as_str().unwrap_or(""))
            .context("Fichier d'entrée illisible (base64).")?;
        entrees.push((f["name"].as_str().unwrap_or("").to_string(), data));
    }
    let delai = a["timeout_s"]
        .as_u64()
        .map(|s| Duration::from_secs(s.clamp(5, 600)))
        .unwrap_or(blender::DELAI);
    let r = blender::lancer(script, entrees, delai).await?;
    if a["keep"].as_bool() == Some(true) {
        // 3D Studio (#327) : le FBX reste sur le PC pour l'import après « Accepter » ; il ne repart pas vers POP.
        // Galerie Blender (#954) : il est gardé avec son glTF, son aperçu et le nom de l'agent qui l'a fait.
        if !r.autres.iter().any(|(n, _)| n == "sortie.fbx") {
            bail!("Le script n'a produit aucun modèle FBX.");
        }
        let i = galerie::garder(
            &galerie::dossier(),
            a["name"].as_str().unwrap_or("Modele"),
            a["creator"].as_str().unwrap_or("Agent"),
            &r,
        )?;
        out["local_path"] = json!(i.chemin);
        out["filename"] = json!(i.fbx);
        out["gallery_id"] = json!(i.id);
        // Textures (#972) : gardées à côté du FBX, importées avec lui.
        out["textures"] = json!(i.textures);
    } else {
        out["glb"] = json!(b64.encode(&r.glb));
    }
    out["preview"] = json!(b64.encode(&r.apercu));
    out["triangles"] = json!(r.triangles);
    out["objects"] = json!(r.objets);
    // De quoi se vérifier (#956) : dimensions en cm, matériaux, collisions, avertissements.
    out["infos"] = r.infos;
    Ok(out)
}

/// Commandes lentes qui tournent à part (#562) : leur réponse part quand elles ont fini, et le relais traite les
/// autres commandes pendant ce temps.
fn a_part(action: &str) -> bool {
    action == "blender_run"
}

/// Lance `fut` à part et envoie sa réponse (même forme que les autres commandes) quand elle a fini.
fn repondre_plus_tard<F>(
    tx: mpsc::UnboundedSender<Value>,
    ui: Shared,
    id: Value,
    action: String,
    fut: F,
) where
    F: std::future::Future<Output = Result<Value>> + Send + 'static,
{
    tokio::spawn(async move {
        let r = fut.await;
        log_resultat(&ui, &action, &r);
        let reply = match r {
            Ok(d) => json!({ "t": "result", "id": id, "ok": true, "data": d }),
            Err(e) => json!({ "t": "result", "id": id, "ok": false, "error": format!("{e:#}") }),
        };
        let _ = tx.send(reply);
    });
}

// ---------- Page d'état locale ----------

fn status_router(uis: Uis) -> axum::Router {
    use axum::{routing::get, Router};
    Router::new().route(
        "/",
        get(move || {
            let list: Vec<Ui> = uis
                .lock()
                .unwrap()
                .iter()
                .map(|u| u.lock().unwrap().clone())
                .collect();
            async move { axum::response::Html(list.iter().map(page).collect::<Vec<_>>().join("")) }
        }),
    )
}

async fn local_page(uis: Uis, port: u16) {
    match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(l) => {
            let _ = axum::serve(l, status_router(uis)).await;
        }
        Err(e) => println!(
            "Page d'état indisponible ({e}) : un autre pop-link est peut-être déjà ouvert."
        ),
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn page(u: &Ui) -> String {
    let rows: String = u
        .journal
        .iter()
        .map(|(h, a, r)| {
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(h),
                esc(a),
                esc(r)
            )
        })
        .collect();
    let uefn = if u.uefn.is_empty() { "?" } else { &u.uefn };
    let tools = if u.tools.is_empty() {
        "<span class=muted>aucun (Roblox Studio fermé ou serveur MCP non activé)</span>".to_string()
    } else {
        u.tools
            .iter()
            .map(|t| format!("<code>{}</code>", esc(t)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!(
        r#"<!doctype html><html lang="fr"><meta charset="utf-8"><meta http-equiv="refresh" content="3"><title>POP Roblox · relais</title>
<style>body{{font-family:system-ui,sans-serif;background:#000;color:#fafafa;margin:0;padding:32px}}.card{{background:#0f0f0f;border:1px solid #222;border-radius:16px;padding:20px;max-width:900px;margin-bottom:16px}}
h1{{font-weight:500;margin:0 0 8px}}.muted{{color:#a3a3a3}}table{{width:100%;border-collapse:collapse;font-size:14px}}td{{padding:6px;border-top:1px solid #222;vertical-align:top}}code{{background:#1a1a1a;border-radius:6px;padding:1px 6px;margin:2px;display:inline-block;font-size:12px}}</style>
<div class="card"><h1>Relais Roblox Studio</h1><p class="muted">Place : {}<br>Map POP : {}<br>MCP de Studio : {}</p>
<p>Relais : <b>{}</b> · Roblox Studio : <b>{}</b></p><p class="muted" style="margin-bottom:4px">Outils de Studio détectés :</p><div>{}</div></div>
<div class="card"><h2 style="font-weight:500;margin-top:0">Journal</h2><table>{}</table></div>"#,
        esc(&u.project),
        esc(&u.map),
        esc(&u.mcp_url),
        esc(&u.relay),
        esc(uefn),
        tools,
        rows
    )
}

// ---------- Appairage et diagnostic (ligne de commande, Forge) ----------

/// Relie la place `place` (son nom dans Roblox Studio) à la map du code d'appairage.
pub async fn pair(server: &str, code: &str, place: &str, name: &str) -> Result<()> {
    journal::secret(code);
    let server = server.trim_end_matches('/').to_string();
    let place = place.trim().to_string();
    if place.is_empty() {
        bail!("Nom de la place Roblox manquant.");
    }
    let r: Value = reqwest::Client::new()
        .post(format!("{server}/api/relay/pair"))
        .json(&json!({ "code": code, "name": name }))
        .send()
        .await?
        .json()
        .await?;
    let token = r["token"]
        .as_str()
        .ok_or_else(|| anyhow!("{}", r["error"].as_str().unwrap_or("appairage refusé")))?;
    journal::secret(token);
    let map = r["map"].as_str().unwrap_or("").to_string();
    // #153 : on ajoute cette place aux autres au lieu d'effacer la configuration, après l'avoir sauvegardée.
    let avant = load().ok();
    if avant.is_some() {
        let p = config_path();
        std::fs::copy(&p, p.with_extension("json.avant-pair.bak"))
            .context("Sauvegarde de la configuration impossible")?;
    }
    save(&fusionner(
        avant,
        &server,
        ProjLink {
            project: place.clone(),
            map: map.clone(),
            token: token.into(),
        },
    ))?;
    println!(
        "Appairé à la map « {map} ». Place Roblox : {place}
Configuration : {}
Lancez maintenant : pop-link run",
        config_path().display()
    );
    Ok(())
}

/// Configuration après l'ajout d'un lien (#153) : les autres places reliées au même serveur sont gardées ; le lien de
/// la même place ou de la même map est remplacé. Un autre serveur repart d'une configuration neuve.
pub fn fusionner(avant: Option<Config>, server: &str, nouveau: ProjLink) -> Config {
    let meme_serveur = |c: &Config| c.server.trim_end_matches('/') == server.trim_end_matches('/');
    let mut c = match avant {
        Some(c) if meme_serveur(&c) => c,
        _ => Config {
            server: server.to_string(),
            ..Default::default()
        },
    };
    let mut liens: Vec<ProjLink> = if c.links.is_empty() && !c.project.is_empty() {
        vec![ProjLink {
            project: c.project.clone(),
            map: c.map.clone(),
            token: c.token.clone(),
        }]
    } else {
        c.links.clone()
    };
    liens.retain(|l| !meme_place(&l.project, &nouveau.project) && l.map != nouveau.map);
    c.ignores.retain(|p| !meme_place(p, &nouveau.project));
    c.project = nouveau.project.clone();
    c.map = nouveau.map.clone();
    c.token = nouveau.token.clone();
    liens.push(nouveau);
    c.links = liens;
    c
}

/// Réponse de POP à une place découverte dans Studio (#153).
pub enum Decouverte {
    /// Une seule map du même nom, où la personne peut éditer : POP a créé le lien.
    Relie(ProjLink),
    /// Aucune map, ou plusieurs : rien n'est relié, l'application demande à la personne.
    ADemander,
}

/// Signale à POP une nouvelle place ouverte dans Studio (`/api/relay/discover`), avec le jeton d'une liaison
/// existante (qui identifie la personne).
pub async fn decouvrir(
    server: &str,
    token: &str,
    place: &str,
    appareil: &str,
) -> Result<Decouverte> {
    let place = place.trim();
    let r: Value = reqwest::Client::new()
        .post(format!(
            "{}/api/relay/discover",
            server.trim_end_matches('/')
        ))
        .bearer_auth(token)
        .json(&json!({ "project": place, "device": appareil }))
        .send()
        .await
        .context("POP injoignable")?
        .json()
        .await?;
    Ok(match (r["map"].as_str(), r["token"].as_str()) {
        (Some(map), Some(t)) => Decouverte::Relie(ProjLink {
            project: place.into(),
            map: map.into(),
            token: t.into(),
        }),
        _ => Decouverte::ADemander,
    })
}

pub fn ask(q: &str) -> String {
    use std::io::Write;
    print!("{q} ");
    std::io::stdout().flush().ok();
    let mut s = String::new();
    std::io::stdin().read_line(&mut s).ok();
    s.trim().trim_matches('"').to_string()
}

/// Places ouvertes dans Roblox Studio (noms), d'après son serveur MCP. Vide si Studio est fermé ou introuvable.
pub async fn places_ouvertes() -> Vec<String> {
    let cmd = load().map(|c| c.studio_mcp).unwrap_or_default();
    studio::places_ouvertes(cmd).await
}

/// Diagnostic de Roblox Studio pour l'application (voir [`studio::diagnostic`]).
pub async fn diagnostic_studio(place: &str) -> Value {
    let cmd = load().map(|c| c.studio_mcp).unwrap_or_default();
    studio::diagnostic(cmd, place).await
}

/// pop-link téléchargé avec une adresse et un code intégrés : relie les places ouvertes dans Studio.
pub async fn auto_pair(emb: &Value) -> Result<()> {
    let server = emb["server"]
        .as_str()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_string();
    let code = emb["code"].as_str().unwrap_or("").to_string();
    let mut places = places_ouvertes().await;
    if places.is_empty() {
        println!("Aucune place ouverte dans Roblox Studio (ou MCP de Studio non activé).");
        places = vec![ask("Nom de la place Roblox :")];
    }
    println!("Places Roblox :");
    for p in &places {
        println!("  · {p}")
    }
    let device = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC Roblox".into());
    let (links, note) = pair_studio(&server, &code, &places, &device).await?;
    if let Some(n) = &note {
        println!("{n}");
    }
    let n = links.len();
    let first = links
        .first()
        .cloned()
        .ok_or_else(|| anyhow!("aucune place reliée"))?;
    save(&Config {
        server,
        token: first.token,
        project: first.project,
        map: first.map,
        links,
        ..Default::default()
    })?;
    println!("\nC'est relié : {n} place(s) synchronisée(s) avec POP.\n");
    Ok(())
}

/// Relie plusieurs places d'un coup à un studio avec un code de studio (`/api/relay/pair-studio`) : POP crée la map
/// de chaque place qui n'en a pas (même nom) et rend un jeton par place. Rend aussi le message de POP sur les places
/// non reliées.
pub async fn pair_studio(
    server: &str,
    code: &str,
    places: &[String],
    device: &str,
) -> Result<(Vec<ProjLink>, Option<String>)> {
    let server = server.trim_end_matches('/');
    journal::secret(code);
    let body = json!({ "code": code.trim(), "device": device, "projects": places.iter().map(|p| json!({ "name": p.trim() })).collect::<Vec<_>>() });
    let r: Value = reqwest::Client::new()
        .post(format!("{server}/api/relay/pair-studio"))
        .json(&body)
        .send()
        .await
        .context("POP injoignable")?
        .json()
        .await?;
    let list = r["links"]
        .as_array()
        .ok_or_else(|| anyhow!("{}", r["error"].as_str().unwrap_or("liaison refusée")))?;
    let mut links = vec![];
    // Par nom de place, pas par ordre (#153) : POP saute une place dont plusieurs maps portent le nom.
    for l in list {
        let nom = l["project"].as_str().unwrap_or("");
        let Some(p) = places.iter().find(|p| meme_place(p, nom)) else {
            continue;
        };
        links.push(ProjLink {
            project: p.trim().to_string(),
            map: nom.into(),
            token: l["token"].as_str().unwrap_or("").into(),
        });
        journal::secret(l["token"].as_str().unwrap_or(""));
    }
    Ok((links, r["message"].as_str().map(String::from)))
}

/// Premier lancement par double-clic : questions simples dans la console.
pub async fn guided_pair() -> Result<()> {
    println!("Relais Roblox Studio · première configuration\n");
    let server = ask("Adresse de POP Roblox (ex. http://127.0.0.1:8190) :");
    let code = ask("Code d'appairage (POP Roblox → « Obtenir un code ») :");
    let places = places_ouvertes().await;
    let place = if places.is_empty() {
        ask("Nom de la place Roblox (telle qu'elle s'affiche dans Studio) :")
    } else {
        for (i, p) in places.iter().enumerate() {
            println!("  {}. {p}", i + 1)
        }
        let c = ask("Numéro de la place (ou son nom) :");
        c.parse::<usize>()
            .ok()
            .and_then(|n| places.get(n.wrapping_sub(1)))
            .cloned()
            .unwrap_or(c)
    };
    let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC Roblox".into());
    pair(&server, &code, &place, &name).await
}

/// `pop-link diagnostic` : Studio trouvé ? MCP qui répond ? outils ? places ouvertes ?
pub async fn diagnostic() -> Result<()> {
    let cfg = load().ok();
    let place = cfg.as_ref().map(|c| c.project.clone()).unwrap_or_default();
    let d = diagnostic_studio(&place).await;
    println!(
        "Système : {}\nServeur MCP de Studio : {}",
        d["systeme"].as_str().unwrap_or("?"),
        d["commande"]
            .as_array()
            .map(|c| c
                .iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(" "))
            .unwrap_or_else(|| "—".into())
    );
    if let Some(e) = d["erreur"].as_str() {
        println!("Problème : {e}");
    }
    println!(
        "MCP qui répond : {}",
        if d["mcp"] == true { "oui" } else { "non" }
    );
    let outils: Vec<&str> = d["outils"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str())
        .collect();
    println!("{} outils : {}", outils.len(), outils.join(", "));
    println!(
        "Places ouvertes : {}",
        d["places"]
            .as_array()
            .map(|p| p
                .iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(", "))
            .unwrap_or_default()
    );
    let out = std::env::temp_dir().join("pop-roblox-diagnostic.json");
    std::fs::write(&out, serde_json::to_string_pretty(&d)?)?;
    println!("\nDétail complet : {}", out.display());
    Ok(())
}

pub fn pause() {
    if cfg!(windows) {
        ask("\nAppuyez sur Entrée pour fermer.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #3 : le dossier des données suit l'usage de chaque système.
    #[test]
    fn dossier_donnees_par_systeme() {
        let env = |k: &str| -> Option<std::ffi::OsString> {
            match k {
                "LOCALAPPDATA" => Some("L".into()),
                "HOME" => Some("/h".into()),
                "XDG_DATA_HOME" => Some("/x".into()),
                _ => None,
            }
        };
        let d = dossier_donnees_avec(env);
        let attendu = if cfg!(windows) {
            PathBuf::from("L")
        } else if cfg!(target_os = "macos") {
            PathBuf::from("/h/Library/Application Support")
        } else {
            PathBuf::from("/x")
        };
        assert_eq!(d, attendu.join("POP Roblox"));
        if cfg!(target_os = "linux") {
            let sans_xdg = dossier_donnees_avec(|k| (k == "HOME").then(|| "/h".into()));
            assert_eq!(sans_xdg, PathBuf::from("/h/.local/share/POP Roblox"));
        }
        assert!(blender::dossier().ends_with("POP Roblox/blender"));
    }

    #[test]
    fn echec_note_en_erreur_dans_le_journal() {
        // #627 : un échec du relais est noté ERREUR, une réussite INFO.
        let d = std::env::temp_dir().join(format!("pop-627-{}", rand::random::<u32>()));
        journal::ouvrir(&d).unwrap();
        let ui: Shared = Arc::new(Mutex::new(Ui {
            map: "Map627".into(),
            ..Default::default()
        }));
        log_resultat(&ui, "commande627", &Ok(json!({})));
        log_resultat(&ui, "commande627", &Err(anyhow!("UEFN ne répond pas")));
        log_erreur(&ui, "connexion627", "liaison refusée");
        log(&ui, "connexion627", "relié à POP");
        let txt = journal::dernieres_lignes(2000);
        let ligne = |fin: &str| {
            txt.lines()
                .find(|l| l.contains("Map627") && l.ends_with(fin))
                .unwrap_or_else(|| {
                    panic!(
                        "ligne « {fin} » absente :
{txt}"
                    )
                })
                .to_string()
        };
        assert!(ligne("commande627 → ok").contains(" INFO  relais "));
        assert!(ligne("commande627 → erreur : UEFN ne répond pas").contains(" ERREUR relais "));
        assert!(ligne("connexion627 → liaison refusée").contains(" ERREUR relais "));
        assert!(ligne("connexion627 → relié à POP").contains(" INFO  relais "));
        // Le journal en mémoire (page d'état locale) garde sa forme.
        assert_eq!(ui.lock().unwrap().journal.len(), 4);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn cfg(project: &str) -> Config {
        Config {
            // Port 1 : aucun POP n'y répond, la liaison échoue tout de suite.
            server: "http://127.0.0.1:1".into(),
            token: "pop_test".into(),
            project: project.into(),
            map: "Map de test".into(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn start_status_stop() {
        let h = start(cfg("Place de test")).unwrap();
        let st = h.status();
        assert_eq!(st.len(), 1);
        assert_eq!(st[0].map, "Map de test");
        // POP injoignable : le relais passe « hors ligne » et le note dans le journal.
        let mut ok = false;
        for _ in 0..50 {
            let s = &h.status()[0];
            // Port fermé : cause « réseau » (#602), dite dans le journal.
            if s.relay == "hors ligne"
                && s.cause == "reseau"
                && s.journal
                    .iter()
                    .any(|(_, a, r)| a == "connexion" && r.starts_with("POP injoignable (réseau)"))
            {
                ok = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(
            ok,
            "le relais devrait être hors ligne avec une ligne de journal"
        );
        assert!(!h.stopped());
        h.stop();
        for _ in 0..50 {
            if h.stopped() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(h.stopped());
    }

    /// #602 : chaque échec de connexion dit sa cause (alerte TLS d'une ancienne adresse, jeton refusé, réseau).
    #[test]
    fn causes_de_connexion() {
        use std::io::{Error as Io, ErrorKind};
        use tokio_tungstenite::tungstenite::{http, Error as E};
        // Ce que rustls renvoie quand le serveur n'a pas de certificat pour l'adresse (cas réel du 28/11).
        let alerte = E::Io(Io::new(
            ErrorKind::InvalidData,
            "received fatal alert: InternalError",
        ));
        assert_eq!(Cause::de(&alerte), Cause::Certificat);
        let cert = E::Io(Io::other("invalid peer certificate: NotValidForName"));
        assert_eq!(Cause::de(&cert), Cause::Certificat);
        let refus = E::Http(http::Response::builder().status(401).body(None).unwrap());
        assert_eq!(Cause::de(&refus), Cause::Refusee);
        let ferme = E::Io(Io::new(ErrorKind::ConnectionRefused, "connexion refusée"));
        assert_eq!(Cause::de(&ferme), Cause::Reseau);
        let serveur = E::Http(http::Response::builder().status(502).body(None).unwrap());
        assert_eq!(Cause::de(&serveur), Cause::Reseau);
        assert!(Cause::Certificat.message().contains("certificat"));
        assert!(Cause::Refusee
            .message()
            .contains("reliez ce projet de nouveau"));
    }

    #[tokio::test]
    async fn start_refuse_sans_projet() {
        let e = start(cfg("  ")).err().unwrap();
        assert!(format!("{e}").contains("Aucune place Roblox reliée"));
    }

    fn lien(p: &str, m: &str) -> ProjLink {
        ProjLink {
            project: p.into(),
            map: m.into(),
            token: format!("jeton-{m}"),
        }
    }

    /// #153 : `pop-link pair` ajoute un projet sans effacer les autres ; même projet ou même map → remplacé.
    #[test]
    fn fusionner_sans_perte() {
        let mut avant = cfg("Place A");
        avant.server = "https://pop.test/".into();
        avant.links = (0..10)
            .map(|i| lien(&format!("Place {i}"), &format!("M{i}")))
            .collect();
        avant.ignores = vec!["Neuve".into()];
        let c = fusionner(
            Some(avant.clone()),
            "https://pop.test",
            lien("Neuve", "Neuve"),
        );
        assert_eq!(
            c.links.len(),
            11,
            "une place de plus, les 10 autres gardées"
        );
        assert!(c.ignores.is_empty(), "une place reliée n'est plus ignorée");
        let c = fusionner(Some(c), "https://pop.test", lien(" neuve.rbxl ", "Neuve2"));
        assert_eq!(c.links.len(), 11, "même place : remplacée");
        assert_eq!(c.links.last().unwrap().map, "Neuve2");
        let c = fusionner(Some(avant), "https://autre.test", lien("X", "X"));
        assert_eq!(c.links.len(), 1, "autre serveur : configuration neuve");
    }

    /// #153 : une place reliée à chaud apparaît dans l'état du relais, sans redémarrer ; pas deux fois la même.
    #[tokio::test]
    async fn ajouter_a_chaud() {
        let h = start(cfg("Place A")).unwrap();
        assert_eq!(h.status().len(), 1);
        assert!(h.ajouter(&lien("Place B", "B")));
        assert_eq!(h.status().len(), 2);
        assert_eq!(h.projets().len(), 2);
        assert!(!h.ajouter(&lien("place b", "B")), "déjà reliée");
        assert!(!h.ajouter(&lien("  ", "X")), "sans nom");
        h.stop();
    }
}

#[cfg(test)]
mod tests_a_part {
    use super::*;

    /// #562 : une commande rapide reçoit sa réponse pendant qu'un script Blender tourne encore ; le script rend
    /// ensuite son résultat ou son erreur, avec le bon identifiant.
    #[tokio::test]
    async fn blender_ne_bloque_pas() {
        assert!(a_part("blender_run"));
        assert!(!a_part("list_actors"));
        let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
        let ui: Shared = Default::default();
        repondre_plus_tard(
            tx.clone(),
            ui.clone(),
            json!("lent"),
            "blender_run".into(),
            async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                Ok(json!({ "triangles": 12 }))
            },
        );
        repondre_plus_tard(
            tx.clone(),
            ui.clone(),
            json!("erreur"),
            "blender_run".into(),
            async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                Err(anyhow!("Script Blender vide."))
            },
        );
        // Commande rapide traitée pendant ce temps.
        tx.send(json!({ "t": "result", "id": "rapide", "ok": true }))
            .unwrap();
        let ordre: Vec<Value> = vec![
            rx.recv().await.unwrap(),
            rx.recv().await.unwrap(),
            rx.recv().await.unwrap(),
        ];
        assert_eq!(ordre[0]["id"], "rapide");
        assert_eq!(ordre[1]["id"], "erreur");
        assert_eq!(ordre[1]["ok"], false);
        assert!(ordre[1]["error"].as_str().unwrap().contains("vide"));
        assert_eq!(ordre[2]["id"], "lent");
        assert_eq!(ordre[2]["data"]["triangles"], 12);
    }
}
