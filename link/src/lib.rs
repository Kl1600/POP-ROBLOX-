//! UEFN Link : relais local entre UEFN (sur le PC du créateur) et POP.
//!
//! Bibliothèque utilisée par `pop-link.exe` (`main.rs`, ligne de commande) et par POP Roblox, qui fait tourner le
//! relais dans son propre processus : [`start`] démarre le relais et rend une [`Handle`] (état, journal, arrêt).
//!
//! `pop-link.exe` (téléchargeable sur le site) est recompilé sous Windows par le workflow « relais Windows » (#358).
pub mod blender;
mod catalogue;
mod digest;
mod files;
pub mod galerie;
pub mod journal;
pub mod lowmesh;
mod mcpdriver;
mod modulaire;
pub mod poste;
mod terrain;
pub mod texte3d;

use anyhow::{anyhow, bail, Context, Result};
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Config {
    pub server: String,
    pub token: String,
    pub project: String,
    pub map: String,
    #[serde(default)]
    pub digests_dir: Option<String>,
    #[serde(default)]
    pub uefn_mcp_url: Option<String>,
    /// Commande d'archivage Lore, ex. « lore commit -m {message} » (le message reste un seul argument).
    #[serde(default)]
    pub lore_cmd: Option<String>,
    /// Noms d'outils MCP imposés si la détection automatique se trompe : python, compile, push.
    #[serde(default)]
    pub tools: HashMap<String, String>,
    /// Liaison simplifiée : un projet UEFN = une map POP, chacun avec son jeton.
    #[serde(default)]
    pub links: Vec<ProjLink>,
    /// Projets que la personne a choisi d'ignorer (« Ignorer » dans Forge, #153) : jamais reliés ni proposés.
    #[serde(default)]
    pub ignores: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ProjLink {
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

/// Projet ouvert dans UEFN, partagé entre les projets reliés (vérifié toutes les 15 s).
#[derive(Default)]
struct OpenCache {
    at: Option<std::time::Instant>,
    open: Option<String>,
}
type Open = Arc<tokio::sync::Mutex<OpenCache>>;

fn newest_mtime(dir: &std::path::Path, depth: usize) -> std::time::SystemTime {
    let mut best = std::fs::metadata(dir)
        .and_then(|m| m.modified())
        .unwrap_or(std::time::UNIX_EPOCH);
    if depth == 0 {
        return best;
    }
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if ["Intermediate", "DerivedDataCache", ".git", "Binaries"].contains(&n.as_str()) {
                continue;
            }
            let p = e.path();
            let t = if p.is_dir() {
                newest_mtime(&p, depth - 1)
            } else {
                e.metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH)
            };
            if t > best {
                best = t
            }
        }
    }
    best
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

/// État d'un projet relié, tel que l'affichent la page locale et POP Roblox.
#[derive(Default, Clone, Serialize)]
pub struct Ui {
    /// Liaison avec POP : « connexion… », « connecté », « hors ligne ».
    pub relay: String,
    /// UEFN : « ? », « connecté », « fermé ».
    pub uefn: String,
    pub project: String,
    pub map: String,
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
/// Dossiers des projets reliés, partagés par toutes les liaisons (pour savoir lequel est ouvert dans UEFN).
type Projets = Arc<Mutex<Vec<String>>>;

/// Note une action réussie ou un état : `INFO` dans `forge.log`.
fn log(ui: &Shared, action: &str, res: &str) {
    noter(ui, action, res, false)
}

/// Note un échec (connexion perdue ou refusée, commande en erreur) : `ERREUR` dans `forge.log` (#627).
fn log_erreur(ui: &Shared, action: &str, res: &str) {
    noter(ui, action, res, true)
}

/// Résultat d'une commande UEFN : « ok » en `INFO`, « erreur : … » en `ERREUR`.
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

// ---------- Pilote : le vrai UEFN via son serveur MCP ----------

/// Script Python qui affiche les dossiers du projet ouvert dans UEFN et le chemin du monde (nom de la map).
const OPEN_PROJECT_PY: &str = "import unreal\nprint(unreal.Paths.convert_relative_path_to_full(unreal.Paths.project_dir()))\nprint(unreal.Paths.convert_relative_path_to_full(unreal.Paths.project_plugins_dir()))\ntry:\n    print(unreal.EditorLevelLibrary.get_editor_world().get_path_name())\nexcept Exception: pass";

/// Parmi `projects`, celui qui est ouvert dans UEFN (serveur MCP démarré), sinon `None`.
pub async fn open_project(projects: &[PathBuf]) -> Option<PathBuf> {
    let first = projects.first()?;
    let mut m = mcpdriver::Mcp::new(mcpdriver::find_url(None, first), HashMap::new());
    if !m.alive().await {
        return None;
    }
    let out = m.python(OPEN_PROJECT_PY).await.ok()?.to_lowercase();
    projects
        .iter()
        .find(|p| {
            p.file_name()
                .map(|n| out.contains(&n.to_string_lossy().to_lowercase()))
                .unwrap_or(false)
        })
        .cloned()
}

struct Link {
    open: Open,
    all_projects: Projets,
    cfg: Config,
    mcp: mcpdriver::Mcp,
    scan: files::Scanner,
    uefn: bool,
    last_actors: String,
    ui: Shared,
    /// Changements non enregistrés ou pas archivés dans UEFN (#785).
    sale: Sale,
}

/// Actions qui créent ou changent des acteurs : après elles, on vérifie qu'UEFN a marqué leurs paquets (#785).
const MODIFIANTES: &[&str] = &[
    "actor_update",
    "actor_update_raw",
    "actor_organize",
    "actor_spawn",
    "actor_blockout",
    "actor_scatter",
    "mesh_lot",
    "mesh_spawn",
    "actor_duplicate",
    "actor_restore",
    "modular_build",
    "dress_build",
    "modular_undo",
];

/// Changements d'UEFN pas encore enregistrés ou pas archivés dans Lore (#785), remontés à POP par le message
/// `dirty` : POP affiche un bandeau au-delà d'un seuil et le rappelle aux IA. Les heures sont envoyées en
/// secondes écoulées (`*_s`), pour ne pas dépendre de l'horloge du PC.
#[derive(Default)]
struct Sale {
    /// Paquets modifiés non enregistrés ; `None` tant qu'on ne sait pas.
    count: Option<usize>,
    /// Changements enregistrés qui attendent un check-in Lore ; `None` si inconnu.
    attente: Option<bool>,
    /// Depuis quand il reste quelque chose à enregistrer ou à archiver.
    depuis: Option<std::time::Instant>,
    enregistre: Option<std::time::Instant>,
    archive: Option<std::time::Instant>,
    /// Dernier état envoyé à POP.
    envoye: String,
}

impl Sale {
    fn maj(&mut self, count: Option<usize>, attente: Option<bool>, now: std::time::Instant) {
        if let Some(c) = count {
            if self.count.unwrap_or(0) > 0 && c == 0 {
                self.enregistre = Some(now);
            }
            self.count = Some(c);
        }
        if let Some(a) = attente {
            if self.attente == Some(true) && !a {
                self.archive = Some(now);
            }
            self.attente = Some(a);
        }
        if self.count.unwrap_or(0) > 0 || self.attente == Some(true) {
            self.depuis.get_or_insert(now);
        } else {
            self.depuis = None;
        }
    }

    /// Message `dirty` pour POP s'il a changé depuis le dernier envoi.
    fn a_envoyer(&mut self, now: std::time::Instant) -> Option<Value> {
        self.count?;
        let cle = format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}",
            self.count, self.attente, self.depuis, self.enregistre, self.archive
        );
        if cle == self.envoye {
            return None;
        }
        self.envoye = cle;
        let age = |t: Option<std::time::Instant>| t.map(|t| now.duration_since(t).as_secs());
        Some(json!({
            "t": "dirty", "count": self.count, "pending_checkin": self.attente,
            "age_s": age(self.depuis), "saved_s": age(self.enregistre), "checkin_s": age(self.archive),
        }))
    }
}

impl Link {
    /// UEFN est « connecté » pour ce projet seulement si c'est le projet ouvert dans l'éditeur.
    async fn uefn_here(&mut self) -> bool {
        // Lancement de session en cours (#803) : on ne dérange pas UEFN, l'état reste celui d'avant.
        if mcpdriver::calme_restant().is_some() {
            return self.uefn;
        }
        if !self.mcp.alive().await {
            return false;
        }
        let all = self.all_projects.lock().unwrap().clone();
        if all.len() <= 1 {
            return true;
        }
        let mut c = self.open.lock().await;
        if c.at
            .map(|t| t.elapsed() > Duration::from_secs(15))
            .unwrap_or(true)
        {
            let names: Vec<String> = all
                .iter()
                .map(|p| {
                    PathBuf::from(p)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default()
                })
                .collect();
            let out = self
                .mcp
                .python(OPEN_PROJECT_PY)
                .await
                .unwrap_or_default()
                .to_lowercase();
            let by_python = all
                .iter()
                .zip(&names)
                .find(|(_, n)| !n.is_empty() && out.contains(n.as_str()))
                .map(|(p, _)| p.clone());
            // Sinon : le projet modifié le plus récemment (UEFN écrit dans le projet ouvert).
            c.open = by_python.or_else(|| {
                all.iter()
                    .max_by_key(|p| newest_mtime(&PathBuf::from(p), 3))
                    .cloned()
            });
            c.at = Some(std::time::Instant::now());
        }
        c.open.as_deref() == Some(self.cfg.project.as_str())
    }

    /// Fiches des acteurs `ids` (`changed`) et ceux qui ne sont plus dans le niveau (`removed`), #686.
    async fn changes(&mut self, out: &mut Value, ids: &[String]) -> Result<()> {
        let (fiches, partis) = self.mcp.list_ids(ids).await?;
        out["changed"] = json!(fiches);
        out["removed"] = json!(partis);
        Ok(())
    }

    fn need_uefn(&self) -> Result<()> {
        if !self.uefn {
            bail!("UEFN est fermé ou son serveur MCP n'est pas démarré.");
        }
        Ok(())
    }

    /// Relit les changements non enregistrés (et, avec `lore`, l'attente d'un check-in) ; rend les acteurs `ids`
    /// dont le paquet n'est pas marqué comme modifié (#785). Sans réponse claire d'UEFN, rien n'est conclu.
    async fn relire_sale(&mut self, ids: &[String], lore: bool) -> Vec<(String, String)> {
        let m = self.mcp.marques(ids).await.ok().flatten();
        let attente = if lore {
            self.mcp.lore_en_attente().await
        } else {
            None
        };
        let now = std::time::Instant::now();
        self.sale.maj(m.as_ref().map(|m| m.count), attente, now);
        m.map(|m| m.unmarked).unwrap_or_default()
    }

    async fn exec(&mut self, action: &str, a: &Value) -> Result<Value> {
        let out = self.exec_action(action, a).await?;
        if MODIFIANTES.contains(&action) {
            // #785 : un acteur changé sans paquet marqué serait perdu à la fermeture d'UEFN ; l'action est un échec.
            let ids: Vec<String> = out["changed"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f["id"].as_str().map(String::from))
                .collect();
            let non = self.relire_sale(&ids, false).await;
            if !non.is_empty() {
                bail!("{}", mcpdriver::message_non_marques(&non));
            }
        } else if matches!(action, "save_level" | "lore_checkin") {
            let now = std::time::Instant::now();
            if action == "save_level" {
                self.sale.enregistre = Some(now);
            } else {
                self.sale.archive = Some(now);
            }
            if self.uefn {
                self.relire_sale(&[], true).await;
            }
        }
        Ok(out)
    }

    async fn exec_action(&mut self, action: &str, a: &Value) -> Result<Value> {
        let ids: Vec<String> = a["ids"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect();
        let mut out = json!({});
        match action {
            "write_file" => self.scan.write(
                a["path"].as_str().unwrap_or(""),
                a["content"]
                    .as_str()
                    .ok_or_else(|| anyhow!("contenu manquant"))?,
            )?,
            "delete_file" => self.scan.delete(a["path"].as_str().unwrap_or(""))?,
            "rename_file" => self.scan.rename(
                a["path"].as_str().unwrap_or(""),
                a["to"].as_str().unwrap_or(""),
            )?,
            // Après une action, seulement les acteurs créés ou modifiés (`changed`) et les identifiants supprimés
            // (`removed`) : POP met son instantané à jour sans relire tout le niveau (#686).
            "actor_update" | "actor_update_raw" | "actor_organize" => {
                self.need_uefn()?;
                self.mcp.patch(&a["patches"]).await?;
                let vises: Vec<String> = a["patches"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| p["id"].as_str().map(String::from))
                    .collect();
                self.changes(&mut out, &vises).await?;
            }
            "actor_spawn" => {
                self.need_uefn()?;
                let id = self.mcp.spawn(a).await?;
                out["created_ids"] = json!([id]);
                self.changes(&mut out, &[id]).await?;
            }

            "actor_blockout" | "actor_scatter" => {
                // Blockout (#116) et dispersion (#118) en un seul script Python (#686) : tout ou rien ; si un élément
                // échoue, ceux déjà posés sont retirés et l'erreur donne son numéro.
                self.need_uefn()?;
                let quoi = if action == "actor_blockout" {
                    "Blockout"
                } else {
                    "Dispersion"
                };
                let (ids, fiches) = self
                    .mcp
                    .spawn_lot(&a["items"])
                    .await
                    .map_err(|e| anyhow!("{quoi} {e:#}"))?;
                out["created_ids"] = json!(ids);
                out["changed"] = json!(fiches);
                out["removed"] = json!([]);
            }
            "mesh_lot" => {
                // Blockout d'après le plan (#816) : un lot de meshes colorés, tout ou rien.
                self.need_uefn()?;
                let (ids, fiches) = self
                    .mcp
                    .spawn_mesh_lot(&a["items"])
                    .await
                    .map_err(|e| anyhow!("Blockout du plan {e:#}"))?;
                out["created_ids"] = json!(ids);
                out["changed"] = json!(fiches);
                out["removed"] = json!([]);
            }
            "mesh_spawn" => {
                self.need_uefn()?;
                let id = self.mcp.spawn_mesh(a).await?;
                out["created_ids"] = json!([id]);
                self.changes(&mut out, &[id]).await?;
            }
            "island_settings" => {
                self.need_uefn()?;
                let (id, list) = self.mcp.island_settings().await?;
                out["id"] = json!(id);
                out["settings"] = list;
            }
            // Bibliothèque (#955) : POP lit en morceaux un modèle de la galerie importé dans UEFN, puis note sa publication.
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
            "asset_import" if a["files"].as_array().is_some_and(|f| !f.is_empty()) => {
                // Asset en dossier (#779) : tous ses fichiers dans un même dossier temporaire (chemins gardés), puis
                // import des fichiers importables, mesh d'abord (ses textures sont à côté).
                self.need_uefn()?;
                let (dir, fichiers) = dossier_a_importer(&self.cfg.server, a).await?;
                let mut importes = vec![];
                let mut erreur = None;
                for f in &fichiers {
                    match self
                        .mcp
                        .import(
                            &f.to_string_lossy(),
                            a["folder"].as_str().unwrap_or(""),
                            &self.cfg.project,
                        )
                        .await
                    {
                        Ok(v) => importes.extend(v),
                        Err(e) => {
                            erreur = Some(e);
                            break;
                        }
                    }
                }
                std::fs::remove_dir_all(&dir).ok();
                if let Some(e) = erreur {
                    return Err(e);
                }
                // Modèle Blender avec ses textures T_*.png (#972) : consigne si le matériau n'est pas relié.
                let textures: Vec<String> = fichiers
                    .iter()
                    .filter_map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .filter(|n| blender::est_texture(n))
                    .collect();
                if !textures.is_empty() && fichiers.iter().any(|f| est_mesh(f)) {
                    out["textures"] = json!(textures);
                    out["consigne"] = json!(CONSIGNE_TEXTURES);
                }
                out["imported"] = json!(importes);
            }
            "asset_import" => {
                self.need_uefn()?;
                let (file, temp) = fichier_a_importer(&self.cfg.server, a).await?;
                let r = self
                    .mcp
                    .import(
                        &file.to_string_lossy(),
                        a["folder"].as_str().unwrap_or(""),
                        &self.cfg.project,
                    )
                    .await;
                if temp {
                    std::fs::remove_file(&file).ok();
                }
                let mut importes = r?;
                // Modèle de la galerie Blender (#972) : ses textures T_*.png, gardées à côté du FBX, dans le même
                // dossier ; UEFN les a peut-être déjà créées en lisant le FBX (elles ne sont alors pas réimportées).
                let textures = if temp {
                    vec![]
                } else {
                    galerie::textures_du_fbx(&file)
                };
                for t in &textures {
                    importes.extend(
                        self.mcp
                            .import(
                                &t.to_string_lossy(),
                                a["folder"].as_str().unwrap_or(""),
                                &self.cfg.project,
                            )
                            .await?,
                    );
                }
                if !textures.is_empty() {
                    out["textures"] = json!(textures
                        .iter()
                        .filter_map(|t| t.file_name().map(|n| n.to_string_lossy().into_owned()))
                        .collect::<Vec<_>>());
                    out["consigne"] = json!(CONSIGNE_TEXTURES);
                }
                out["imported"] = json!(importes);
            }
            "asset_delete" => {
                self.need_uefn()?;
                let paths: Vec<String> = a["paths"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect();
                self.mcp.delete_assets(&paths).await?;
            }
            "actor_select" => {
                self.need_uefn()?;
                out["selected"] = json!(self.mcp.select(&ids).await?);
            }
            "actor_duplicate" => {
                self.need_uefn()?;
                let crees = self.mcp.duplicate(&ids).await?;
                out["created_ids"] = json!(crees);
                self.changes(&mut out, &crees).await?;
            }
            "actor_delete" => {
                self.need_uefn()?;
                // La sauvegarde repart vers POP, qui la garde dans l'action d'annulation.
                out["saved"] = json!(self.mcp.delete(&ids).await?);
                out["changed"] = json!([]);
                out["removed"] = json!(ids);
            }
            "actor_restore" => {
                self.need_uefn()?;
                let expected = a["actors"].as_array().map(|x| x.len()).unwrap_or(ids.len());
                let crees = self
                    .mcp
                    .restore(a["saved"].as_str().unwrap_or(""), expected)
                    .await?;
                out["created_ids"] = json!(crees);
                self.changes(&mut out, &crees).await?;
            }
            "actor_props" => {
                self.need_uefn()?;
                out["props"] = self
                    .mcp
                    .device_props(
                        a["id"].as_str().unwrap_or(""),
                        a["name"].as_str().unwrap_or(""),
                    )
                    .await?;
            }
            "device_catalog" => {
                self.need_uefn()?;
                out["catalog"] = self.mcp.device_catalog().await?;
            }
            "refresh_actors" => {
                self.need_uefn()?;
                out["actors"] = json!(self.mcp.list_actors().await?);
            }
            "compile" => {
                self.need_uefn()?;
                let mut d = self.mcp.compile().await?;
                // Chemins absolus d'UEFN → chemins relatifs au projet, comme dans POP.
                let files: Vec<String> = self.scan.read_all().into_iter().map(|(p, _)| p).collect();
                let root = self.cfg.project.replace('\\', "/").to_lowercase();
                for x in d.iter_mut() {
                    let raw = x["raw_path"]
                        .as_str()
                        .unwrap_or(x["path"].as_str().unwrap_or(""))
                        .replace('\\', "/");
                    let low = raw.to_lowercase();
                    let rel = if low.starts_with(&root) {
                        raw[root.len()..].trim_start_matches('/').to_string()
                    } else {
                        raw.clone()
                    };
                    let best = files
                        .iter()
                        .find(|f| f.eq_ignore_ascii_case(&rel))
                        .or_else(|| {
                            files
                                .iter()
                                .filter(|f| low.ends_with(&f.to_lowercase()))
                                .max_by_key(|f| f.len())
                        })
                        .or_else(|| {
                            files
                                .iter()
                                .find(|f| f.rsplit('/').next() == raw.rsplit('/').next())
                        });
                    x["path"] = json!(best.cloned().unwrap_or(rel));
                }
                out["diagnostics"] = json!(d);
            }
            "push_session" => {
                self.need_uefn()?;
                self.mcp
                    .push_session(a["verse_only"].as_bool().unwrap_or(false))
                    .await?;
            }
            "start_session" => {
                self.need_uefn()?;
                // Jamais deux fois, rien d'autre vers UEFN pendant le lancement (#803).
                out["result"] = self.mcp.start_session().await?;
            }
            "stop_session" => {
                self.need_uefn()?;
                out["result"] = self.mcp.session("session_stop", json!({})).await?;
            }
            "session_output" => {
                self.need_uefn()?;
                // GetVerseOutput { pattern, maxResults, cursor } : Print et erreurs Verse de la session.
                let mut q =
                    json!({ "maxResults": a["max_results"].as_u64().unwrap_or(100).min(500) });
                if let Some(p) = a["pattern"].as_str().filter(|p| !p.is_empty()) {
                    q["pattern"] = json!(p);
                }
                if !a["cursor"].is_null() {
                    q["cursor"] = a["cursor"].clone();
                }
                out["output"] = self.mcp.session("session_output", q).await?;
            }
            "save_level" => {
                self.need_uefn()?;
                self.mcp.save_level().await?;
            }
            "lore_checkin" => {
                let msg = a["message"].as_str().unwrap_or("").to_string();
                // Sans commande imposée : archivage par UEFN lui-même (enregistre tout, puis check-in).
                let Some(cmd) = &self.cfg.lore_cmd else {
                    self.need_uefn()?;
                    if !self.mcp.can_checkin() {
                        bail!("Archivage impossible : UEFN n'expose pas CheckIn. Ajoutez « lore_cmd » dans {} (ex. \"lore commit -m {{message}}\").", config_path().display());
                    }
                    self.mcp.checkin(&msg).await?;
                    return Ok(out);
                };
                let parts: Vec<String> = cmd
                    .split_whitespace()
                    .map(|w| {
                        if w == "{message}" {
                            msg.clone()
                        } else {
                            w.to_string()
                        }
                    })
                    .collect();
                let st = commande(&parts[0])
                    .args(&parts[1..])
                    .current_dir(&self.cfg.project)
                    .output()?;
                if !st.status.success() {
                    bail!("Lore : {}", String::from_utf8_lossy(&st.stderr));
                }
            }
            "capture_island" => {
                // Photo de l'île (#306) : envoyée directement au stockage objet par le lien signé du serveur POP.
                self.need_uefn()?;
                let url = a["put_url"].as_str().unwrap_or("");
                if !url.starts_with("https://") {
                    bail!("lien d'envoi de la capture invalide");
                }
                let (w, h) = (
                    a["width"].as_u64().unwrap_or(1920) as u32,
                    a["height"].as_u64().unwrap_or(1080) as u32,
                );
                let png = self
                    .mcp
                    .capture(&a["location"], &a["rotation"], w, h)
                    .await?;
                let n = png.len();
                let r = reqwest::Client::new()
                    .put(url)
                    .header("content-type", "image/png")
                    .body(png)
                    .send()
                    .await?;
                if !r.status().is_success() {
                    bail!(
                        "envoi de la capture refusé par le stockage ({})",
                        r.status()
                    );
                }
                out["bytes"] = json!(n);
                out["width"] = json!(w);
                out["height"] = json!(h);
            }
            "catalog_scan" => {
                self.need_uefn()?;
                out = catalogue::scan(&mut self.mcp, a).await?;
            }
            "catalog_validate" => {
                self.need_uefn()?;
                out = catalogue::validate(&mut self.mcp, a).await?;
            }
            // Habillage d'une zone (#818) : même pose par lot que les kits modulaires.
            // Terrain peint d'après le plan (#854).
            "terrain_info" => {
                self.need_uefn()?;
                out = terrain::info(&mut self.mcp).await?;
            }
            "terrain_paint" => {
                self.need_uefn()?;
                out = terrain::peindre(&mut self.mcp, a).await?;
            }
            "terrain_restore" => {
                self.need_uefn()?;
                out = terrain::remettre(&mut self.mcp, a).await?;
            }
            "modular_build" | "dress_build" => {
                self.need_uefn()?;
                out = modulaire::poser(&mut self.mcp, a).await?;
            }
            "modular_undo" => {
                self.need_uefn()?;
                out = modulaire::defaire(&mut self.mcp, a).await?;
            }
            "render_topview" => {
                self.need_uefn()?;
                let (img, b) = self.mcp.topview().await?;
                out["image"] = json!(img);
                out["bounds"] = b;
            }
            _ => bail!("action inconnue : {action}"),
        }
        Ok(out)
    }
}

/// Version du protocole entre le relais et le serveur (#158). À augmenter, avec `RELAY_PROTO` dans
/// `server/src/uefn.rs`, chaque fois que le relais apprend une action : un relais plus ancien est alors signalé
/// « périmé » dans POP. 1 = relais d'avant #158, qui n'annonce rien.
pub const PROTO: u32 = 3;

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

/// Après l'import d'un modèle avec ses textures (#972) : le lien matériau → texture par UEFN n'est pas encore vérifié.
pub const CONSIGNE_TEXTURES: &str = "Textures importées à côté du mesh, dans le même dossier. Si le mesh reste uni dans UEFN : ouvrez son matériau, glissez-y la texture T_… et branchez-la sur Base Color (couleur), Roughness (rugosité) ou Normal (normale : réglez d'abord la compression de la texture sur « Normalmap »), puis enregistrez.";

/// Types de fichiers qu'on importe dans UEFN (#90).
pub const IMPORT_EXT: &[&str] = &[
    "fbx", "obj", "png", "jpg", "jpeg", "tga", "wav", "ogg", "mp3",
];
const IMPORT_MAX: u64 = 200 * 1024 * 1024;

/// GLB / glTF (#563) : prêts, mais acceptés seulement si `POP_IMPORT_GLB=1` sur ce PC, tant que leur import dans UEFN
/// (Interchange) n'a pas été vérifié (KB/UEFN.md). Sinon, message clair : utilisez FBX.
const GLB_EXT: &[&str] = &["glb", "gltf"];
fn glb_active() -> bool {
    std::env::var("POP_IMPORT_GLB")
        .map(|v| v.trim() == "1")
        .unwrap_or(false)
}

/// Le fichier peut-il être importé ? `Err` avec un message clair sinon.
fn verifier_extension(nom: &str) -> Result<()> {
    let e = nom.rsplit('.').next().unwrap_or("").to_lowercase();
    if nom.contains('.') && IMPORT_EXT.contains(&e.as_str()) {
        return Ok(());
    }
    if nom.contains('.') && GLB_EXT.contains(&e.as_str()) {
        if glb_active() {
            return Ok(());
        }
        bail!("Import GLB/glTF pas encore activé : son import dans UEFN reste à vérifier. Exportez le modèle en FBX ({nom}).");
    }
    bail!(
        "Type de fichier non importé ({nom}) : {}.",
        IMPORT_EXT.join(", ")
    )
}

/// Fichier à importer : `local_path` (fichier de ce PC) ou `url` du serveur POP lui-même (jamais d'un autre site),
/// téléchargé dans un dossier temporaire. Rend (chemin, fichier temporaire à effacer après).
async fn fichier_a_importer(server: &str, a: &Value) -> Result<(PathBuf, bool)> {
    if let Some(p) = a["local_path"].as_str().filter(|p| !p.is_empty()) {
        let path = PathBuf::from(p);
        verifier_extension(p)?;
        let m = std::fs::metadata(&path).with_context(|| format!("Fichier introuvable : {p}"))?;
        if !m.is_file() || m.len() > IMPORT_MAX {
            bail!("Fichier absent ou trop gros (200 Mo au plus) : {p}");
        }
        return Ok((path, false));
    }
    let url = a["url"].as_str().unwrap_or("");
    let base = server.trim_end_matches('/');
    if url.is_empty() || !url.starts_with(&format!("{base}/")) {
        bail!("Import refusé : le fichier doit venir de ce PC ou du serveur POP ({base}).");
    }
    let name = a["filename"]
        .as_str()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| url.rsplit('/').next().unwrap_or(""));
    let name: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || "._- ".contains(*c))
        .collect();
    verifier_extension(&name)?;
    let r = reqwest::get(url).await.context("POP injoignable")?;
    if !r.status().is_success() {
        bail!("Téléchargement refusé par POP ({}).", r.status());
    }
    if r.content_length().unwrap_or(0) > IMPORT_MAX {
        bail!("Fichier trop gros (200 Mo au plus).");
    }
    let bytes = r.bytes().await?;
    if bytes.len() as u64 > IMPORT_MAX {
        bail!("Fichier trop gros (200 Mo au plus).");
    }
    let dir = std::env::temp_dir().join("pop-roblox-import");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, &bytes)?;
    Ok((path, true))
}

/// Asset en dossier (#779) : télécharge chaque fichier (`files` : `url` sur le serveur POP, `path` relatif) dans un
/// dossier temporaire neuf, en gardant les chemins. Rend le dossier et les fichiers à importer, meshes d'abord.
async fn dossier_a_importer(server: &str, a: &Value) -> Result<(PathBuf, Vec<PathBuf>)> {
    let base = server.trim_end_matches('/');
    let files = a["files"].as_array().cloned().unwrap_or_default();
    if files.len() > 200 {
        bail!("Trop de fichiers dans cet asset (200 au plus).");
    }
    let dir = std::env::temp_dir()
        .join("pop-roblox-import")
        .join(format!("{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir)?;
    let r = telecharger_dossier(base, &files, &dir).await;
    if r.is_err() {
        std::fs::remove_dir_all(&dir).ok();
    }
    let mut a_importer = r?;
    if a_importer.is_empty() {
        std::fs::remove_dir_all(&dir).ok();
        bail!("Aucun fichier importable dans cet asset.");
    }
    a_importer.sort_by_key(|p| !est_mesh(p));
    Ok((dir, a_importer))
}

fn est_mesh(p: &std::path::Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_lowercase().as_str(), "fbx" | "obj"))
}

/// Chemin relatif propre (pas de « .. », de chemin absolu ni de caractère spécial), sinon `None`.
fn chemin_relatif(p: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in p.split(['/', '\\']).filter(|c| !c.is_empty() && *c != ".") {
        let c: String = c
            .chars()
            .filter(|c| c.is_alphanumeric() || "._- ".contains(*c))
            .collect();
        if c.is_empty() || c.starts_with('.') {
            return None;
        }
        out.push(c);
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

async fn telecharger_dossier(
    base: &str,
    files: &[Value],
    dir: &std::path::Path,
) -> Result<Vec<PathBuf>> {
    let mut total = 0u64;
    let mut a_importer = vec![];
    for f in files {
        let url = f["url"].as_str().unwrap_or("");
        if !url.starts_with(&format!("{base}/")) {
            bail!("Import refusé : le fichier doit venir du serveur POP ({base}).");
        }
        let rel = chemin_relatif(f["path"].as_str().unwrap_or(""))
            .ok_or_else(|| anyhow!("Chemin de fichier invalide : {}", f["path"]))?;
        let r = reqwest::get(url).await.context("POP injoignable")?;
        if !r.status().is_success() {
            bail!("Téléchargement refusé par POP ({}).", r.status());
        }
        let bytes = r.bytes().await?;
        total += bytes.len() as u64;
        if bytes.len() as u64 > IMPORT_MAX || total > 4 * IMPORT_MAX {
            bail!("Asset trop gros pour l'import.");
        }
        let path = dir.join(&rel);
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(&path, &bytes)?;
        if verifier_extension(&rel.to_string_lossy()).is_ok() {
            a_importer.push(path);
        }
    }
    Ok(a_importer)
}

// ---------- Boucle principale ----------

/// Relais démarré par [`start`] : un état par projet relié, l'ajout d'un projet à chaud (#153) et l'arrêt.
pub struct Handle {
    uis: Uis,
    tasks: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    base: Config,
    open: Open,
    projets: Projets,
}

impl Handle {
    /// Copie de l'état de chaque projet relié (relais, UEFN, journal…).
    pub fn status(&self) -> Vec<Ui> {
        self.uis
            .lock()
            .unwrap()
            .iter()
            .map(|u| u.lock().unwrap().clone())
            .collect()
    }

    /// Dossiers des projets reliés par ce relais.
    pub fn projets(&self) -> Vec<String> {
        self.projets.lock().unwrap().clone()
    }

    /// Relie un projet de plus sans redémarrer le relais (#153). Faux si son dossier n'existe pas ou s'il est déjà
    /// relié (même dossier).
    pub fn ajouter(&self, l: &ProjLink) -> bool {
        journal::secret(&l.token);
        let root = PathBuf::from(&l.project);
        if !root.is_dir() || self.projets().iter().any(|p| meme_dossier(p, &l.project)) {
            return false;
        }
        self.projets.lock().unwrap().push(l.project.clone());
        let mut c = self.base.clone();
        c.project = l.project.clone();
        c.map = l.map.clone();
        c.token = l.token.clone();
        let mcp_url = mcpdriver::find_url(c.uefn_mcp_url.as_deref(), &root);
        let ui: Shared = Arc::new(Mutex::new(Ui {
            relay: "connexion…".into(),
            uefn: "?".into(),
            project: c.project.clone(),
            map: c.map.clone(),
            mcp_url: mcp_url.clone(),
            ..Default::default()
        }));
        self.uis.lock().unwrap().push(ui.clone());
        println!("  · {} → map « {} »", c.project, c.map);
        let mut link = Link {
            open: self.open.clone(),
            all_projects: self.projets.clone(),
            scan: files::Scanner::new(root),
            mcp: mcpdriver::Mcp::new(mcp_url, c.tools.clone()),
            cfg: c,
            uefn: false,
            last_actors: String::new(),
            sale: Sale::default(),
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

    /// Arrête le relais : coupe la liaison avec POP et ne pilote plus UEFN.
    pub fn stop(&self) {
        for t in self.tasks.lock().unwrap().iter() {
            t.abort();
        }
    }

    /// Sert la page d'état locale sur un port déjà réservé par l'appelant (POP Roblox le réserve avant de
    /// démarrer, pour ne pas lancer un second relais à côté d'un `pop-link.exe` ouvert).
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

/// Même dossier de projet, sans tenir compte de la casse ni du sens des barres (Windows).
pub fn meme_dossier(a: &str, b: &str) -> bool {
    let n = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_lowercase();
    n(a) == n(b)
}

/// Démarre le relais pour chaque projet de la configuration (à appeler dans un runtime tokio).
/// Ne sert pas la page d'état locale : c'est le rôle de [`run`] (ligne de commande).
pub fn start(cfg: Config) -> Result<Handle> {
    // Liste des projets reliés : liaison simplifiée (plusieurs) ou appairage classique (un seul).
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
        "UEFN Link · {} projet(s) relié(s) à {}",
        links.len(),
        cfg.server
    );
    for l in &links {
        journal::secret(&l.token);
    }
    journal::info(
        "relais",
        &format!(
            "démarrage : {} projet(s) relié(s) à {}",
            links.len(),
            cfg.server
        ),
    );
    let h = Handle {
        uis: Default::default(),
        tasks: Default::default(),
        base: cfg.clone(),
        open: Default::default(),
        projets: Default::default(),
    };
    for l in &links {
        if !h.ajouter(l) && !PathBuf::from(&l.project).is_dir() {
            println!("  ! dossier introuvable, ignoré : {}", l.project);
        }
    }
    if h.uis.lock().unwrap().is_empty() {
        bail!(
            "Aucun projet UEFN valide dans la configuration ({}).",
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
    link.uefn = link.uefn_here().await;
    link.ui.lock().unwrap().uefn = if link.uefn {
        "connecté".into()
    } else {
        "fermé".into()
    };
    link.ui.lock().unwrap().tools = link
        .mcp
        .tools
        .iter()
        .filter_map(|t| t["name"].as_str().map(String::from))
        .collect();
    tx.send(json!({ "t": "tools", "url": link.mcp.url.clone(), "tools": link.mcp.tools.iter().map(|t| json!({ "name": t["name"], "description": t["description"] })).collect::<Vec<_>>(), "roles": link.mcp.roles() })).ok();
    let project_name = PathBuf::from(&link.cfg.project)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    // `proto` (#158) : le serveur sait si ce relais connaît ses actions, sinon POP affiche « relais périmé ».
    tx.send(json!({ "t": "hello", "project": project_name, "uefn": if link.uefn { "connected" } else { "closed" }, "proto": PROTO, "app": app_name() }))?;
    sync(link, &tx, true).await;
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
                    // Avant la réponse : POP connaît les changements non enregistrés quand l'outil lui répond (#785).
                    if let Some(m) = link.sale.a_envoyer(std::time::Instant::now()) { tx.send(m)?; }
                    tx.send(reply)?;
                    if action.ends_with("_file") { sync(link, &tx, false).await; }
                }
            }
            _ = tick.tick() => {
                n += 1;
                if n % 2 == 0 {
                    let alive = link.uefn_here().await;
                    if alive != link.uefn {
                        link.uefn = alive;
                        link.ui.lock().unwrap().uefn = if alive { "connecté".into() } else { "fermé".into() };
                        log(&link.ui, "UEFN", if alive { "connecté" } else { "fermé" });
                        // UEFN fermé ou rouvert : on repart de zéro (POP efface l'état à la fermeture, #785).
                        link.sale = Sale::default();
                        tx.send(json!({ "t": "status", "uefn": if alive { "connected" } else { "closed" } }))?;
                        if alive {
                            link.last_actors.clear();
                            link.ui.lock().unwrap().tools = link.mcp.tools.iter().filter_map(|t| t["name"].as_str().map(String::from)).collect();
                            tx.send(json!({ "t": "tools", "url": link.mcp.url.clone(), "tools": link.mcp.tools.iter().map(|t| json!({ "name": t["name"], "description": t["description"] })).collect::<Vec<_>>(), "roles": link.mcp.roles() })).ok();
                        }
                    }
                }
                sync(link, &tx, false).await;
                // Changements non enregistrés ou pas archivés (#785) : toutes les 30 s, jamais pendant un lancement de session.
                if link.uefn && mcpdriver::calme_restant().is_none() && n % 15 == 7 {
                    link.relire_sale(&[], true).await;
                    if let Some(m) = link.sale.a_envoyer(std::time::Instant::now()) { tx.send(m)?; }
                }
                if link.uefn && mcpdriver::calme_restant().is_none() && (n % 10 == 0 || link.last_actors.is_empty()) {
                    match link.mcp.list_actors().await {
                        Ok(a) => {
                        let s = json!(a).to_string();
                        if s != link.last_actors { link.last_actors = s; tx.send(json!({ "t": "actors", "actors": a }))?; }
                        }
                        Err(e) => if link.last_actors.is_empty() { log_erreur(&link.ui, "acteurs", &format!("lecture impossible : {e:#}")); link.last_actors = "[]".into(); },
                    }
                }
            }
        }
    }
    writer.abort();
    bail!("connexion fermée par POP")
}

/// Envoie à POP les fichiers .verse modifiés, les digests et l'état des verrous.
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

async fn sync(link: &mut Link, tx: &mpsc::UnboundedSender<Value>, full: bool) {
    let changed = link.scan.changed(full);
    if full || !changed.is_empty() {
        let all = full || changed.len() > 1 && changed.len() == link.scan.read_all().len();
        tx.send(json!({ "t": "files", "full": all, "files": changed.iter().map(|(p, c)| json!({"path": p, "content": c})).collect::<Vec<_>>() })).ok();
        if !full {
            log(
                &link.ui,
                "fichiers",
                &format!("{} fichier(s) envoyés", changed.len()),
            );
        }
    }
    // Digests générés par UEFN : %LOCALAPPDATA%\UnrealEditorFortnite\Saved\VerseProject\FortniteGame
    let extra = link
        .cfg
        .digests_dir
        .as_ref()
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("LOCALAPPDATA")
                .ok()
                .map(|l| {
                    PathBuf::from(l)
                        .join("UnrealEditorFortnite")
                        .join("Saved")
                        .join("VerseProject")
                        .join("FortniteGame")
                })
                .filter(|p| p.is_dir())
        });
    if let Some(d) = link.scan.digests(extra.as_deref()) {
        let mut syms = vec![];
        for (name, c) in &d {
            digest::parse(c, name, &mut syms);
        }
        let tags = digest::tags(&link.scan.read_all());
        log(
            &link.ui,
            "digests",
            &format!("{} symboles, {} tags", syms.len(), tags.len()),
        );
        tx.send(json!({ "t": "digests", "symbols": syms, "tags": tags }))
            .ok();
    } else if !changed.is_empty() {
        tx.send(json!({ "t": "digests_tags", "tags": digest::tags(&link.scan.read_all()) }))
            .ok();
    }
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
        "<span class=muted>aucun (UEFN fermé ou serveur MCP arrêté)</span>".to_string()
    } else {
        u.tools
            .iter()
            .map(|t| format!("<code>{}</code>", esc(t)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!(
        r#"<!doctype html><html lang="fr"><meta charset="utf-8"><meta http-equiv="refresh" content="3"><title>UEFN Link</title>
<style>body{{font-family:system-ui,sans-serif;background:#000;color:#fafafa;margin:0;padding:32px}}.card{{background:#0f0f0f;border:1px solid #222;border-radius:16px;padding:20px;max-width:900px;margin-bottom:16px}}
h1{{font-weight:500;margin:0 0 8px}}.muted{{color:#a3a3a3}}table{{width:100%;border-collapse:collapse;font-size:14px}}td{{padding:6px;border-top:1px solid #222;vertical-align:top}}code{{background:#1a1a1a;border-radius:6px;padding:1px 6px;margin:2px;display:inline-block;font-size:12px}}</style>
<div class="card"><h1>UEFN Link</h1><p class="muted">Projet : {}<br>Map POP : {}<br>UEFN MCP : {}</p>
<p>Relais : <b>{}</b> · UEFN : <b>{}</b></p><p class="muted" style="margin-bottom:4px">Outils UEFN détectés :</p><div>{}</div></div>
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

pub async fn pair(server: &str, code: &str, project: &str, name: &str) -> Result<()> {
    journal::secret(code);
    let server = server.trim_end_matches('/').to_string();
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
    let project = std::path::absolute(project)?.to_string_lossy().to_string();
    let map = r["map"].as_str().unwrap_or("").to_string();
    // #153 : on ajoute ce projet aux autres au lieu d'effacer la configuration, après l'avoir sauvegardée.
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
            project: project.clone(),
            map: map.clone(),
            token: token.into(),
        },
    ))?;
    println!(
        "Appairé à la map « {map} ». Projet : {project}
Configuration : {}
Lancez maintenant : pop-link run",
        config_path().display()
    );
    Ok(())
}

/// Configuration après l'ajout d'un lien (#153) : les autres projets reliés au même serveur sont gardés ; le lien du
/// même projet ou de la même map est remplacé. Un autre serveur repart d'une configuration neuve.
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
    liens.retain(|l| !meme_dossier(&l.project, &nouveau.project) && l.map != nouveau.map);
    c.ignores.retain(|p| !meme_dossier(p, &nouveau.project));
    c.project = nouveau.project.clone();
    c.map = nouveau.map.clone();
    c.token = nouveau.token.clone();
    liens.push(nouveau);
    c.links = liens;
    c
}

/// Réponse de POP à un projet découvert sur le PC (#153).
pub enum Decouverte {
    /// Une seule map du même nom, où la personne peut éditer : POP a créé le lien.
    Relie(ProjLink),
    /// Aucune map, ou plusieurs : rien n'est relié, Forge demande à la personne.
    ADemander,
}

/// Signale à POP un nouveau projet du PC (`/api/relay/discover`), avec le jeton d'un projet déjà relié (qui
/// identifie la personne).
pub async fn decouvrir(
    server: &str,
    token: &str,
    projet: &Path,
    appareil: &str,
) -> Result<Decouverte> {
    let nom = projet
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let r: Value = reqwest::Client::new()
        .post(format!(
            "{}/api/relay/discover",
            server.trim_end_matches('/')
        ))
        .bearer_auth(token)
        .json(&json!({ "project": nom, "device": appareil }))
        .send()
        .await
        .context("POP injoignable")?
        .json()
        .await?;
    Ok(match (r["map"].as_str(), r["token"].as_str()) {
        (Some(map), Some(t)) => Decouverte::Relie(ProjLink {
            project: std::path::absolute(projet)?.to_string_lossy().to_string(),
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

/// Projets UEFN du dossier « Documents/Fortnite Projects ».
pub fn find_projects() -> Vec<PathBuf> {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    let mut out = vec![];
    for base in [
        PathBuf::from(&home)
            .join("Documents")
            .join("Fortnite Projects"),
        PathBuf::from(&home)
            .join("OneDrive")
            .join("Documents")
            .join("Fortnite Projects"),
    ] {
        if let Ok(rd) = std::fs::read_dir(&base) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir()
                    && std::fs::read_dir(&p)
                        .map(|r| {
                            r.flatten().any(|f| {
                                f.path()
                                    .extension()
                                    .map(|x| x == "uefnproject")
                                    .unwrap_or(false)
                            })
                        })
                        .unwrap_or(false)
                {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// pop-link.exe téléchargé depuis POP : tout est automatique (adresse et code intégrés).
pub async fn auto_pair(emb: &Value) -> Result<()> {
    let server = emb["server"]
        .as_str()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_string();
    let code = emb["code"].as_str().unwrap_or("").to_string();
    let projects = find_projects();
    let projects = if projects.is_empty() {
        println!("Aucun projet trouvé dans Documents\\Fortnite Projects.");
        vec![PathBuf::from(ask(
            "Dossier du projet UEFN (glissez le dossier ici) :",
        ))]
    } else {
        projects
    };
    println!("Projets UEFN trouvés :");
    for p in &projects {
        println!("  · {}", p.display())
    }
    let device = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC UEFN".into());
    let (links, note) = pair_studio(&server, &code, &projects, &device).await?;
    if let Some(n) = &note {
        println!("{n}");
    }
    let n = links.len();
    let first = links
        .first()
        .cloned()
        .ok_or_else(|| anyhow!("aucun projet relié"))?;
    save(&Config {
        server,
        token: first.token,
        project: first.project,
        map: first.map,
        links,
        ..Default::default()
    })?;
    println!("\nC'est relié : {n} projet(s) synchronisé(s) avec POP.\n");
    Ok(())
}

/// Relie plusieurs projets d'un coup à un studio avec un code de studio (`/api/relay/pair-studio`) : POP crée la
/// map de chaque projet qui n'en a pas (même nom) et rend un jeton par projet. Utilisé par `auto_pair` et par Forge
/// (« Créer les maps et relier », #404). Rend aussi le message de POP sur les projets non reliés (version gratuite,
/// #925).
pub async fn pair_studio(
    server: &str,
    code: &str,
    projects: &[PathBuf],
    device: &str,
) -> Result<(Vec<ProjLink>, Option<String>)> {
    let server = server.trim_end_matches('/');
    journal::secret(code);
    let body = json!({ "code": code.trim(), "device": device, "projects": projects.iter().map(|p| json!({ "name": p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), "creator_space": poste::espace_creator(p), "lore_id": poste::lore_id(p) })).collect::<Vec<_>>() });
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
    // Par nom de projet, pas par ordre (#153) : POP saute un projet dont plusieurs maps portent le nom.
    for l in list {
        let nom = l["project"].as_str().unwrap_or("");
        let Some(p) = projects.iter().find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(nom))
        }) else {
            continue;
        };
        links.push(ProjLink {
            project: std::path::absolute(p)?.to_string_lossy().to_string(),
            map: nom.into(),
            token: l["token"].as_str().unwrap_or("").into(),
        });
        journal::secret(l["token"].as_str().unwrap_or(""));
    }
    Ok((links, r["message"].as_str().map(String::from)))
}

/// Premier lancement par double-clic : questions simples dans la console.
pub async fn guided_pair() -> Result<()> {
    println!("UEFN Link · première configuration\n");
    let server =
        ask("Adresse de POP (ex. https://pop.mon-studio.fr ou http://192.168.1.20:8080) :");
    let code = ask("Code d'appairage (POP → Organiseur → « Obtenir un code ») :");
    let projects = find_projects();
    let project = if projects.is_empty() {
        ask("Dossier du projet UEFN (glissez le dossier ici) :")
    } else {
        for (i, p) in projects.iter().enumerate() {
            println!("  {}. {}", i + 1, p.display())
        }
        let c = ask("Numéro du projet (ou chemin complet) :");
        c.parse::<usize>()
            .ok()
            .and_then(|n| projects.get(n.wrapping_sub(1)))
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(c)
    };
    let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC UEFN".into());
    pair(&server, &code, &project, &name).await
}

pub async fn diagnostic() -> Result<()> {
    let cfg = load().ok();
    let root = cfg
        .as_ref()
        .map(|c| PathBuf::from(&c.project))
        .unwrap_or_else(|| PathBuf::from("."));
    let url = mcpdriver::find_url(cfg.as_ref().and_then(|c| c.uefn_mcp_url.as_deref()), &root);
    println!("Serveur MCP d'UEFN : {url}");
    let mut m = mcpdriver::Mcp::new(
        url,
        cfg.as_ref().map(|c| c.tools.clone()).unwrap_or_default(),
    );
    m.connect_with(true).await.context("UEFN injoignable : ouvrez le projet dans UEFN, puis Édition → Préférences de l'éditeur → Agentic Workflows → Model Context Protocol → Start Server")?;
    if !m.toolsets.is_empty() {
        println!("{} toolsets :", m.toolsets.len());
        for (n, d) in &m.toolsets {
            println!("  · {n} : {}", d.chars().take(90).collect::<String>())
        }
        println!();
    }
    println!("{} outils :", m.tools.len());
    let one_line = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(110)
            .collect::<String>()
    };
    for t in &m.tools {
        println!(
            "  - {} : {}",
            t["name"].as_str().unwrap_or(""),
            one_line(t["description"].as_str().unwrap_or(""))
        )
    }
    println!("\nRôles choisis : {}", m.roles());
    match m.list_actors().await {
        Ok(a) => println!("Python OK : {} acteurs dans le niveau ouvert.", a.len()),
        Err(e) => println!("Python : échec ({e:#}). Activez « Enable Project Python Scripts » dans les paramètres du projet."),
    }
    let out = std::env::temp_dir().join("pop-roblox-diagnostic.json");
    std::fs::write(&out, serde_json::to_string_pretty(&m.tools)?)?;
    println!("\nDétail complet des outils : {}", out.display());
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
    fn asset_en_dossier_chemins_et_ordre() {
        // #779 : chemins relatifs gardés, rien hors du dossier ; mesh importé avant ses textures.
        assert_eq!(
            chemin_relatif("Arbre/textures/ecorce.png"),
            Some(PathBuf::from("Arbre").join("textures").join("ecorce.png"))
        );
        assert!(chemin_relatif("../secret.png").is_none());
        assert!(chemin_relatif("").is_none());
        assert!(chemin_relatif("/etc/passwd").is_some_and(|p| p.is_relative()));
        let mut v = vec![PathBuf::from("a/peau.png"), PathBuf::from("a/arbre.FBX")];
        v.sort_by_key(|p| !est_mesh(p));
        assert_eq!(v[0], PathBuf::from("a/arbre.FBX"));
    }

    #[test]
    fn changements_non_enregistres() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let mut s = Sale::default();
        assert!(s.a_envoyer(t0).is_none(), "rien tant qu'on ne sait pas");
        s.maj(Some(0), Some(false), t0);
        let m = s.a_envoyer(t0).unwrap();
        assert_eq!(m["count"], 0);
        assert_eq!(m["age_s"], Value::Null);
        assert!(s.a_envoyer(t0).is_none(), "pas de renvoi sans changement");
        // Une IA déplace un acteur : 1 paquet modifié.
        let t1 = t0 + Duration::from_secs(10);
        s.maj(Some(1), None, t1);
        let t2 = t1 + Duration::from_secs(1200);
        s.maj(Some(1), Some(true), t2);
        let m = s.a_envoyer(t2).unwrap();
        assert_eq!(m["t"], "dirty");
        assert_eq!(m["count"], 1);
        assert_eq!(m["age_s"], 1200, "depuis le premier changement vu");
        // Ctrl+S : plus rien à enregistrer, mais le check-in attend encore.
        let t3 = t2 + Duration::from_secs(60);
        s.maj(Some(0), Some(true), t3);
        let m = s.a_envoyer(t3).unwrap();
        assert_eq!(m["count"], 0);
        assert_eq!(m["pending_checkin"], true);
        assert_eq!(m["saved_s"], 0);
        assert_eq!(m["age_s"], 1260);
        // Check-in : tout est propre.
        let t4 = t3 + Duration::from_secs(5);
        s.maj(Some(0), Some(false), t4);
        let m = s.a_envoyer(t4).unwrap();
        assert_eq!(m["age_s"], Value::Null);
        assert_eq!(m["checkin_s"], 0);
        assert_eq!(m["saved_s"], 5);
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
        let dir = std::env::temp_dir().join(format!("pop-link-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let h = start(cfg(&dir.to_string_lossy())).unwrap();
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
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn import_sur() {
        let pop = "http://127.0.0.1:8080";
        // Un autre site : refusé, rien n'est téléchargé.
        let e = fichier_a_importer(pop, &json!({ "url": "https://exemple.com/x.fbx" })).await;
        assert!(format!("{:#}", e.unwrap_err()).contains("ce PC ou du serveur POP"));
        let e = fichier_a_importer(
            pop,
            &json!({ "url": "http://127.0.0.1:8080.exemple.com/x.fbx" }),
        )
        .await;
        assert!(e.is_err());
        // Type non prévu : refusé.
        let e = fichier_a_importer(pop, &json!({ "local_path": "C:/x/script.exe" })).await;
        assert!(format!("{:#}", e.unwrap_err()).contains("Type de fichier"));
        // Fichier local valide : accepté tel quel (pas de copie temporaire).
        let f = std::env::temp_dir().join(format!("pop-import-{}.png", std::process::id()));
        std::fs::write(&f, b"png").unwrap();
        let (p, temp) = fichier_a_importer(pop, &json!({ "local_path": f.to_string_lossy() }))
            .await
            .unwrap();
        assert_eq!(p, f);
        assert!(!temp);
        std::fs::remove_file(&f).ok();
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
        let e = start(cfg("/dossier/qui/n/existe/pas")).err().unwrap();
        assert!(format!("{e}").contains("Aucun projet UEFN valide"));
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
        let mut avant = cfg("C:/P/A");
        avant.server = "https://pop.test/".into();
        avant.links = (0..10)
            .map(|i| lien(&format!("C:/P/P{i}"), &format!("M{i}")))
            .collect();
        avant.ignores = vec![r"C:\P\Neuf".into()];
        let c = fusionner(
            Some(avant.clone()),
            "https://pop.test",
            lien("C:/P/Neuf", "Neuf"),
        );
        assert_eq!(c.links.len(), 11, "un projet de plus, les 10 autres gardés");
        assert!(c.ignores.is_empty(), "un projet relié n'est plus ignoré");
        let c = fusionner(Some(c), "https://pop.test", lien(r"c:\p\neuf\", "Neuf2"));
        assert_eq!(c.links.len(), 11, "même dossier : remplacé");
        assert_eq!(c.links.last().unwrap().map, "Neuf2");
        let c = fusionner(Some(avant), "https://autre.test", lien("C:/P/X", "X"));
        assert_eq!(c.links.len(), 1, "autre serveur : configuration neuve");
    }

    /// #153 : un projet relié à chaud apparaît dans l'état du relais, sans redémarrer ; pas deux fois le même.
    #[tokio::test]
    async fn ajouter_a_chaud() {
        let d = std::env::temp_dir().join(format!("pop-chaud-{}", std::process::id()));
        let (a, b) = (d.join("A"), d.join("B"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let h = start(cfg(&a.to_string_lossy())).unwrap();
        assert_eq!(h.status().len(), 1);
        assert!(h.ajouter(&lien(&b.to_string_lossy(), "B")));
        assert_eq!(h.status().len(), 2);
        assert_eq!(h.projets().len(), 2);
        assert!(!h.ajouter(&lien(&b.to_string_lossy(), "B")), "déjà relié");
        assert!(
            !h.ajouter(&lien(&d.join("absent").to_string_lossy(), "X")),
            "dossier absent"
        );
        h.stop();
        let _ = std::fs::remove_dir_all(&d);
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

#[cfg(test)]
mod tests_glb {
    use super::*;

    /// #563 : GLB refusé avec un message clair tant que POP_IMPORT_GLB n'est pas à 1, accepté sinon ; FBX toujours.
    #[test]
    fn glb_derriere_un_reglage() {
        std::env::remove_var("POP_IMPORT_GLB");
        assert!(verifier_extension("arbre.fbx").is_ok());
        let e = verifier_extension("arbre.glb").unwrap_err().to_string();
        assert!(e.contains("FBX"), "{e}");
        assert!(verifier_extension("arbre.blend").is_err());
        std::env::set_var("POP_IMPORT_GLB", "1");
        assert!(verifier_extension("arbre.GLB").is_ok());
        assert!(verifier_extension("arbre.gltf").is_ok());
        std::env::remove_var("POP_IMPORT_GLB");
    }
}
