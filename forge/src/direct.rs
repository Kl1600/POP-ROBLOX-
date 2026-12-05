//! Terminal en direct dans Forge (#466) : Forge fait tourner Claude Code sur ce PC (avec l'abonnement de
//! l'utilisateur), en mode conversation par flux JSON. Ce qu'on écrit dans le terminal de l'agent part tout de suite
//! dans son entrée ; ce qu'il répond et les outils qu'il appelle s'affichent au fil de l'eau. Aucune fenêtre de
//! console ; la clé POP passe par `POP_TOKEN` (jamais dans un fichier). Fermer le terminal ou Forge arrête l'outil.
//! Autorisations (#613) : Claude Code envoie une `control_request` `can_use_tool` (protocole de contrôle du flux JSON,
//! `--permission-prompt-tool stdio`) ; le terminal l'affiche et l'humain répond Autoriser, Toujours ou Refuser.
//! Mode auto (#663) : au choix de l'humain, Claude Code tourne en `--permission-mode auto` et ne demande plus que ce
//! que son mode auto renvoie à l'humain ; s'il refuse ce mode, Forge le dit et repasse en « Demander à chaque fois ».
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

/// Lignes gardées par terminal (les plus anciennes partent).
const MAX_LIGNES: usize = 3000;

/// Images collées : 5 au plus par message, 5 Mo chacune, PNG ou JPEG.
const MAX_IMAGES: usize = 5;
const MAX_OCTETS_IMAGE: usize = 5 * 1024 * 1024;
/// Vignette d'une image dans le fil (data URL réduite par l'interface).
const MAX_VIGNETTE: usize = 60_000;

type Lignes = Arc<Mutex<(usize, Vec<String>)>>;

/// Demandes d'autorisation de Claude Code (#613) : celles qui attendent l'humain, et les outils autorisés
/// « toujours » pour cette session (Forge répond alors tout seul).
#[derive(Default)]
struct Demandes {
    attente: HashMap<String, Value>,
    toujours: HashSet<String>,
}

struct Session {
    entree: Arc<Mutex<ChildStdin>>,
    process: Child,
    lignes: Lignes,
    demandes: Arc<Mutex<Demandes>>,
    /// Pour relancer l'outil à l'identique (#483) : exécutable, arguments, dossier, clé.
    relance: (std::path::PathBuf, Vec<String>, std::path::PathBuf, String),
    /// Ce que Claude Code a dit de lui au démarrage (#663).
    etat: Arc<Mutex<EtatClaude>>,
}

/// Message `init` de Claude Code (#663) : sa session (pour la reprendre en changeant de mode) et son mode
/// d'autorisation réel ; vide tant qu'il n'est pas arrivé.
#[derive(Default, Clone)]
struct EtatClaude {
    session: Option<String>,
    mode: Option<String>,
}

/// IA en direct par tours (#621, #636) : sans conversation par flux, chaque message lance l'outil, qui reprend sa
/// session (`codex exec resume <session>`, `agent --resume <session>`) pour garder le fil.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tour {
    Codex,
    Cursor,
    Gemini,
}

impl Tour {
    fn nom(self) -> &'static str {
        match self {
            Tour::Codex => "Codex",
            Tour::Cursor => "Cursor",
            Tour::Gemini => "Gemini",
        }
    }
}

struct SessionCodex {
    outil: Tour,
    exe: PathBuf,
    /// `-c clé=valeur` de la connexion MCP à POP (la clé passe par POP_TOKEN).
    config: Vec<String>,
    dossier: PathBuf,
    token: String,
    /// Consigne de départ, jointe au premier message.
    consigne: Option<String>,
    session: Arc<Mutex<Option<String>>>,
    /// Jetons cumulés de la conversation Codex au dernier tour (#733).
    cumul: Arc<Mutex<CumulCodex>>,
    tour: Option<Child>,
    lignes: Arc<Mutex<(usize, Vec<String>)>>,
}

/// Jetons de toute la conversation Codex (#733) : `codex exec resume` donne dans `turn.completed` le total depuis le
/// début de la conversation, pas celui du tour (vérifié le 29/11 avec codex-cli 0.166 : entrée 14 650 puis 29 320,
/// sortie 6 puis 13). Le tour est la différence avec le cumul du tour d'avant.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct CumulCodex {
    entree: u64,
    cache_lu: u64,
    cache_ecrit: u64,
    sortie: u64,
}

#[derive(Default)]
pub struct Directs(
    Mutex<HashMap<i64, Session>>,
    Mutex<HashMap<i64, SessionCodex>>,
);

impl Directs {
    /// Arrête tous les outils (fermeture de Forge).
    pub fn tout_arreter(&self) {
        for (_, mut s) in self.0.lock().unwrap().drain() {
            let _ = s.process.kill();
        }
        for (_, mut s) in self.1.lock().unwrap().drain() {
            if let Some(t) = s.tour.as_mut() {
                let _ = t.kill();
            }
        }
    }
}

/// Arguments de Claude Code en mode conversation par flux : la consigne de départ en invite système, les outils POP
/// autorisés (serveur MCP « pop ») ; pour le reste, Claude Code demande l'autorisation à Forge par le flux (#613) : sans
/// `--permission-prompt-tool stdio`, il la refusait sans rien demander.
pub fn arguments_claude(config: &Path, consigne: &str, auto: bool) -> Vec<String> {
    let a = vec![
        "-p".into(),
        "--input-format".into(),
        "stream-json".into(),
        "--output-format".into(),
        "stream-json".into(),
        "--verbose".into(),
        "--mcp-config".into(),
        config.to_string_lossy().into(),
        "--allowedTools".into(),
        "mcp__pop".into(),
        "--permission-prompt-tool".into(),
        "stdio".into(),
        "--append-system-prompt".into(),
        consigne.into(),
    ];
    avec_mode(&a, auto, None)
}

/// Retire l'option `nom` et sa valeur des arguments.
fn sans_option(args: &[String], nom: &str) -> Vec<String> {
    let mut v = vec![];
    let mut i = 0;
    while i < args.len() {
        if args[i] == nom {
            i += 2;
        } else {
            v.push(args[i].clone());
            i += 1;
        }
    }
    v
}

/// Arguments de Claude Code dans le mode voulu (#663) : `--permission-mode auto` ou rien (il demande alors à Forge),
/// et `--resume <session>` pour reprendre la conversation quand on change de mode.
pub(crate) fn avec_mode(args: &[String], auto: bool, reprise: Option<&str>) -> Vec<String> {
    let mut v = sans_option(&sans_option(args, "--permission-mode"), "--resume");
    if auto {
        v.extend(["--permission-mode".into(), "auto".into()]);
    }
    if let Some(s) = reprise {
        v.extend(["--resume".into(), s.into()]);
    }
    v
}

/// Mode auto demandé dans ces arguments ?
fn auto_demande(args: &[String]) -> bool {
    args.windows(2)
        .any(|w| w[0] == "--permission-mode" && w[1] == "auto")
}

/// Ligne affichée quand le mode change, ou que Claude Code refuse le mode auto (#663).
fn ligne_mode(auto: bool, refus: bool) -> String {
    serde_json::json!({ "type": "mode", "auto": auto, "refus": refus }).to_string()
}

/// Image collée dans le terminal (#613), en base64 sans préfixe `data:`.
#[derive(Deserialize, Clone)]
pub struct Image {
    pub media_type: String,
    pub data: String,
}

/// Vérifie une image : PNG ou JPEG (type et contenu), 5 Mo au plus.
fn verifier_image(i: &Image) -> Result<(), String> {
    let octets = base64::engine::general_purpose::STANDARD
        .decode(i.data.as_bytes())
        .map_err(|_| "Image illisible.".to_string())?;
    if octets.len() > MAX_OCTETS_IMAGE {
        return Err("Image trop lourde : 5 Mo au plus.".into());
    }
    let ok = match i.media_type.as_str() {
        "image/png" => octets.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => octets.starts_with(&[0xFF, 0xD8, 0xFF]),
        _ => false,
    };
    if !ok {
        return Err("Format d'image non pris en charge : PNG ou JPEG seulement.".into());
    }
    Ok(())
}

/// Message de l'humain au format d'entrée de Claude Code : les images d'abord, puis le texte.
pub fn message(texte: &str, images: &[Image]) -> Result<String, String> {
    if images.len() > MAX_IMAGES {
        return Err(format!("{MAX_IMAGES} images au plus par message."));
    }
    let mut contenu = vec![];
    for i in images {
        verifier_image(i)?;
        contenu.push(serde_json::json!({ "type": "image", "source": { "type": "base64", "media_type": i.media_type, "data": i.data } }));
    }
    if !texte.is_empty() {
        contenu.push(serde_json::json!({ "type": "text", "text": texte }));
    }
    if contenu.is_empty() {
        return Err("Message vide.".into());
    }
    Ok(
        serde_json::json!({ "type": "user", "message": { "role": "user", "content": contenu } })
            .to_string(),
    )
}

/// Réponse de Forge à une demande d'autorisation : `oui`, `toujours` (avec les règles proposées par Claude Code pour
/// la session) ou `non`.
pub fn reponse(id: &str, demande: &Value, decision: &str) -> Result<String, String> {
    let r = match decision {
        "oui" | "toujours" => {
            let mut r = serde_json::json!({ "behavior": "allow", "updatedInput": demande.get("input").cloned().unwrap_or(Value::Object(Default::default())) });
            if decision == "toujours" {
                if let Some(s) = demande
                    .get("permission_suggestions")
                    .filter(|s| s.is_array())
                {
                    r["updatedPermissions"] = s.clone();
                }
            }
            r
        }
        "non" => {
            serde_json::json!({ "behavior": "deny", "message": "Refusé par l'humain dans Forge." })
        }
        _ => return Err("Décision inconnue.".into()),
    };
    Ok(serde_json::json!({ "type": "control_response", "response": { "subtype": "success", "request_id": id, "response": r } }).to_string())
}

fn envoyer(entree: &Mutex<ChildStdin>, ligne: &str) -> Result<(), String> {
    let mut e = entree.lock().unwrap();
    writeln!(e, "{ligne}")
        .and_then(|_| e.flush())
        .map_err(|_| "L'outil s'est arrêté : rouvrez-le avec « + Terminal ».".to_string())
}

/// Ligne affichée quand une demande a reçu sa réponse.
fn ligne_autorisation(id: &str, outil: &str, decision: &str, auto: bool) -> String {
    serde_json::json!({ "type": "autorisation", "request_id": id, "outil": outil, "decision": decision, "auto": auto })
        .to_string()
}

/// Une ligne de Claude Code : une demande d'autorisation est gardée (ou acceptée tout de suite si l'outil est
/// autorisé « toujours ») ; une demande annulée est oubliée. Rend la ligne à afficher.
fn traiter(
    ligne: String,
    demandes: &Mutex<Demandes>,
    entree: &Mutex<ChildStdin>,
    etat: &Mutex<EtatClaude>,
) -> String {
    let Ok(v) = serde_json::from_str::<Value>(&ligne) else {
        return ligne;
    };
    match v["type"].as_str() {
        Some("system") if v["subtype"] == "init" => {
            let mut e = etat.lock().unwrap();
            e.session = v["session_id"].as_str().map(String::from);
            e.mode = Some(
                v["permissionMode"]
                    .as_str()
                    .unwrap_or("default")
                    .to_string(),
            );
            ligne
        }
        Some("control_request") if v["request"]["subtype"] == "can_use_tool" => {
            let id = v["request_id"].as_str().unwrap_or_default().to_string();
            let outil = v["request"]["tool_name"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            let mut d = demandes.lock().unwrap();
            if d.toujours.contains(&outil) {
                if let Ok(r) = reponse(&id, &v["request"], "oui") {
                    if envoyer(entree, &r).is_ok() {
                        return ligne_autorisation(&id, &outil, "toujours", true);
                    }
                }
            }
            d.attente.insert(id, v["request"].clone());
            ligne
        }
        Some("control_cancel_request") => {
            if let Some(id) = v["request_id"].as_str() {
                demandes.lock().unwrap().attente.remove(id);
            }
            ligne
        }
        _ => ligne,
    }
}

/// Date d'arrivée d'une ligne JSON (#901), en millisecondes : `{"pop_at":…,` devant ses champs. L'heure s'affiche dans
/// les bulles de la discussion. Une ligne brute ou un objet vide reste tel quel.
fn dater(ligne: String, ms: u128) -> String {
    match ligne.strip_prefix('{') {
        Some(reste) if !reste.trim_start().starts_with('}') => format!("{{\"pop_at\":{ms},{reste}"),
        _ => ligne,
    }
}

fn ajouter(l: &Lignes, ligne: String) {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let ligne = dater(ligne, ms);
    let mut g = l.lock().unwrap();
    g.1.push(ligne);
    if g.1.len() > MAX_LIGNES {
        let trop = g.1.len() - MAX_LIGNES;
        g.1.drain(..trop);
        g.0 += trop;
    }
}

/// Commande sans fenêtre de console : un .cmd (installation npm) passe par cmd /c, un .exe se lance directement.
fn commande(exe: &Path, args: &[String], dossier: &Path, token: &str) -> Command {
    let mut c = if exe
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd"))
    {
        let mut c = Command::new("cmd");
        c.arg("/c").arg(exe);
        c
    } else {
        Command::new(exe)
    };
    c.args(args)
        .current_dir(dossier)
        // macOS et Linux : PATH complété (Homebrew, ~/.local/bin, npm) quand l'appli est ouverte depuis le Finder.
        .env("PATH", crate::agents_locaux::path_etendu())
        .env("POP_TOKEN", token)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const SANS_FENETRE: u32 = 0x0800_0000;
        c.creation_flags(SANS_FENETRE);
    }
    c
}

pub fn ouvrir(
    d: &Directs,
    agent: i64,
    exe: &Path,
    args: &[String],
    dossier: &Path,
    token: &str,
) -> Result<(), String> {
    let mut sessions = d.0.lock().unwrap();
    if let Some(s) = sessions.get_mut(&agent) {
        if s.process.try_wait().ok().flatten().is_none() {
            return Ok(());
        }
    }
    let mut c = commande(exe, args, dossier, token);
    c.stdin(Stdio::piped());
    let outil = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut p = c.spawn().map_err(|e| {
        let m = format!("Lancement impossible : {e}");
        pop_link::journal::erreur("terminal", &format!("agent {agent} · {outil} : {m}"));
        m
    })?;
    pop_link::journal::info("terminal", &format!("agent {agent} · {outil} lancé"));
    let lignes: Lignes = Arc::new(Mutex::new((0usize, Vec::new())));
    let demandes = Arc::new(Mutex::new(Demandes::default()));
    let etat = Arc::new(Mutex::new(EtatClaude::default()));
    let sortie = p.stdout.take().ok_or("Sortie indisponible.")?;
    let erreurs = p.stderr.take().ok_or("Sortie d'erreur indisponible.")?;
    let entree = Arc::new(Mutex::new(p.stdin.take().ok_or("Entrée indisponible.")?));
    let l1 = lignes.clone();
    let (d1, e1, s1) = (demandes.clone(), entree.clone(), etat.clone());
    let auto = auto_demande(args);
    std::thread::spawn(move || {
        for l in BufReader::new(sortie).lines().map_while(Result::ok) {
            if !l.trim().is_empty() {
                let avant = s1.lock().unwrap().mode.is_some();
                let l = traiter(l, &d1, &e1, &s1);
                // Mode auto demandé mais Claude Code démarre dans un autre mode (#663) : on le dit.
                let refus = auto
                    && !avant
                    && s1
                        .lock()
                        .unwrap()
                        .mode
                        .as_deref()
                        .is_some_and(|m| m != "auto");
                ajouter(&l1, l);
                if refus {
                    ajouter(&l1, ligne_mode(false, true));
                }
            }
        }
        pop_link::journal::info("terminal", &format!("agent {agent} · outil arrêté"));
        ajouter(&l1, serde_json::json!({ "type": "fin" }).to_string());
    });
    let l2 = lignes.clone();
    std::thread::spawn(move || {
        for l in BufReader::new(erreurs).lines().map_while(Result::ok) {
            if !l.trim().is_empty() {
                pop_link::journal::erreur("terminal", &format!("agent {agent} · {l}"));
                ajouter(
                    &l2,
                    serde_json::json!({ "type": "erreur", "text": l }).to_string(),
                );
            }
        }
    });
    // Une relance garde les lignes déjà affichées.
    if let Some(ancienne) = sessions.remove(&agent) {
        let (debut, l) = ancienne.lignes.lock().unwrap().clone();
        let mut g = lignes.lock().unwrap();
        g.0 = debut;
        g.1 = [l, std::mem::take(&mut g.1)].concat();
    }
    let relance = (
        exe.to_path_buf(),
        args.to_vec(),
        dossier.to_path_buf(),
        token.to_string(),
    );
    sessions.insert(
        agent,
        Session {
            entree,
            process: p,
            lignes,
            demandes,
            relance,
            etat,
        },
    );
    Ok(())
}

/// Relance l'outil d'un terminal à l'identique (après une connexion à Claude Code, #483).
pub fn relancer(d: &Directs, agent: i64) -> Result<(), String> {
    // Codex relit sa connexion à chaque message : rien à relancer.
    if d.1.lock().unwrap().contains_key(&agent) {
        return Ok(());
    }
    let r = {
        let mut sessions = d.0.lock().unwrap();
        let s = sessions
            .get_mut(&agent)
            .ok_or("Ce terminal n'est plus ouvert : rouvrez-le avec « + Terminal ».")?;
        let _ = s.process.kill();
        let _ = s.process.wait();
        s.relance.clone()
    };
    ouvrir(d, agent, &r.0, &r.1, &r.2, &r.3)
}

/// Change le mode d'autorisation d'un terminal Claude (#663) : Forge relance Claude Code dans le nouveau mode, en
/// reprenant sa conversation quand elle a commencé.
pub fn changer_mode(d: &Directs, agent: i64, auto: bool) -> Result<(), String> {
    if d.1.lock().unwrap().contains_key(&agent) {
        return Err("Le mode auto marche avec Claude pour l'instant.".into());
    }
    let (r, lignes) = {
        let mut sessions = d.0.lock().unwrap();
        let s = sessions
            .get_mut(&agent)
            .ok_or("Ce terminal n'est plus ouvert : rouvrez-le avec « + Terminal ».")?;
        let _ = s.process.kill();
        let _ = s.process.wait();
        let reprise = s.etat.lock().unwrap().session.clone();
        let mut r = s.relance.clone();
        r.1 = avec_mode(&r.1, auto, reprise.as_deref());
        (r, s.lignes.clone())
    };
    ajouter(&lignes, ligne_mode(auto, false));
    ouvrir(d, agent, &r.0, &r.1, &r.2, &r.3)
}

/// Écrit à l'agent : du texte et, au besoin, des images collées (#613) ; `vignettes` (data URL réduites) ne servent
/// qu'à l'affichage dans le fil.
pub fn ecrire(
    d: &Directs,
    agent: i64,
    texte: &str,
    images: &[Image],
    vignettes: &[String],
) -> Result<(), String> {
    if d.1.lock().unwrap().contains_key(&agent) {
        if !images.is_empty() {
            return Err("Les images collées marchent avec Claude pour l'instant.".into());
        }
        return ecrire_codex(d, agent, texte);
    }
    let mut sessions = d.0.lock().unwrap();
    let s = sessions
        .get_mut(&agent)
        .ok_or("Ce terminal n'est plus ouvert : rouvrez-le avec « + Terminal ».")?;
    let ligne = message(texte, images)?;
    envoyer(&s.entree, &ligne)?;
    let vignettes: Vec<&String> = vignettes
        .iter()
        .filter(|v| v.starts_with("data:image/") && v.len() <= MAX_VIGNETTE)
        .take(MAX_IMAGES)
        .collect();
    ajouter(
        &s.lignes,
        serde_json::json!({ "type": "moi", "text": texte, "images": images.len(), "vignettes": vignettes }).to_string(),
    );
    Ok(())
}

/// Réponse de l'humain à une demande d'autorisation (#613) : `oui`, `toujours` (cet outil, jusqu'à la fermeture du
/// terminal) ou `non`.
pub fn autoriser(d: &Directs, agent: i64, id: &str, decision: &str) -> Result<(), String> {
    let mut sessions = d.0.lock().unwrap();
    let s = sessions
        .get_mut(&agent)
        .ok_or("Ce terminal n'est plus ouvert : rouvrez-le avec « + Terminal ».")?;
    let mut dem = s.demandes.lock().unwrap();
    let demande = dem
        .attente
        .get(id)
        .cloned()
        .ok_or("Cette demande n'attend plus de réponse.")?;
    let r = reponse(id, &demande, decision)?;
    envoyer(&s.entree, &r)?;
    dem.attente.remove(id);
    let outil = demande["tool_name"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if decision == "toujours" {
        dem.toujours.insert(outil.clone());
    }
    drop(dem);
    pop_link::journal::info(
        "terminal",
        &format!("agent {agent} · autorisation {outil} : {decision}"),
    );
    ajouter(&s.lignes, ligne_autorisation(id, &outil, decision, false));
    Ok(())
}

#[derive(Serialize)]
pub struct Lecture {
    lignes: Vec<String>,
    /// Position à redonner au prochain appel.
    suite: usize,
    vivant: bool,
    /// Terminal Claude (#663) : `true` en mode auto, `false` s'il demande ; absent pour les autres IA.
    #[serde(skip_serializing_if = "Option::is_none")]
    auto: Option<bool>,
}

/// Lignes reçues depuis `depuis` (position absolue).
pub fn lire(d: &Directs, agent: i64, depuis: usize) -> Option<Lecture> {
    if let Some(s) = d.1.lock().unwrap().get(&agent) {
        return Some(lecture(&s.lignes, depuis, true));
    }
    let mut sessions = d.0.lock().unwrap();
    let s = sessions.get_mut(&agent)?;
    let vivant = s.process.try_wait().ok().flatten().is_none();
    let mode = s.etat.lock().unwrap().mode.clone();
    let demande = auto_demande(&s.relance.1);
    // Claude Code s'est arrêté sans démarrer alors que le mode auto était demandé (option refusée par sa version,
    // #663) : on le dit et on le relance en « Demander à chaque fois ».
    if demande && !vivant && mode.is_none() {
        let mut r = s.relance.clone();
        r.1 = avec_mode(&r.1, false, None);
        ajouter(&s.lignes, ligne_mode(false, true));
        drop(sessions);
        let _ = ouvrir(d, agent, &r.0, &r.1, &r.2, &r.3);
        return lire(d, agent, depuis);
    }
    let mut l = lecture(&s.lignes, depuis, vivant);
    l.auto = Some(demande && mode.as_deref().is_none_or(|m| m == "auto"));
    Some(l)
}

fn lecture(l: &Arc<Mutex<(usize, Vec<String>)>>, depuis: usize, vivant: bool) -> Lecture {
    let g = l.lock().unwrap();
    let debut = depuis.max(g.0) - g.0;
    Lecture {
        lignes: g.1.get(debut.min(g.1.len())..).unwrap_or_default().to_vec(),
        suite: g.0 + g.1.len(),
        vivant,
        auto: None,
    }
}

pub fn fermer(d: &Directs, agent: i64) {
    if let Some(mut s) = d.0.lock().unwrap().remove(&agent) {
        let _ = s.process.kill();
    }
    if let Some(mut s) = d.1.lock().unwrap().remove(&agent) {
        if let Some(t) = s.tour.as_mut() {
            let _ = t.kill();
        }
    }
}

/// Session de conversation d'un agent en direct (#776), pour le reprendre après un plantage de Forge.
pub fn session_de(d: &Directs, agent: i64) -> Option<String> {
    if let Some(s) = d.0.lock().unwrap().get(&agent) {
        return s.etat.lock().unwrap().session.clone();
    }
    d.1.lock()
        .unwrap()
        .get(&agent)
        .and_then(|s| s.session.lock().unwrap().clone())
}

/// Reprise d'une IA par tours (#776) : sa session repart d'où elle en était, sans consigne de départ.
pub fn reprendre_session(d: &Directs, agent: i64, session: &str) {
    if let Some(s) = d.1.lock().unwrap().get_mut(&agent) {
        *s.session.lock().unwrap() = Some(session.to_string());
        s.consigne = None;
    }
}

pub fn actifs(d: &Directs) -> Vec<i64> {
    let mut sessions = d.0.lock().unwrap();
    let mut v = vec![];
    for (a, s) in sessions.iter_mut() {
        if s.process.try_wait().ok().flatten().is_none() {
            v.push(*a);
        }
    }
    v.extend(d.1.lock().unwrap().keys().copied());
    v
}

/// Connexion de Codex au serveur MCP de POP : l'adresse, et la clé lue dans POP_TOKEN (jamais écrite).
pub fn config_codex(serveur: &str) -> Vec<String> {
    let mcp = format!("{}/mcp", serveur.trim_end_matches('/'));
    vec![
        "-c".into(),
        format!("mcp_servers.pop.url={mcp}"),
        "-c".into(),
        "mcp_servers.pop.bearer_token_env_var=POP_TOKEN".into(),
    ]
}

/// Arguments d'un tour de Codex : nouvelle session, ou reprise de la session `session`.
pub fn arguments_codex(config: &[String], session: Option<&str>, message: &str) -> Vec<String> {
    let mut a = config.to_vec();
    a.extend([
        "exec".into(),
        "--json".into(),
        "--skip-git-repo-check".into(),
    ]);
    if let Some(id) = session {
        a.extend(["resume".into(), id.into()]);
    }
    a.push(message.into());
    a
}

#[allow(clippy::too_many_arguments)]
pub fn ouvrir_codex(
    d: &Directs,
    agent: i64,
    outil: Tour,
    exe: &Path,
    config: Vec<String>,
    dossier: &Path,
    token: &str,
    consigne: &str,
) {
    let mut sessions = d.1.lock().unwrap();
    if sessions.contains_key(&agent) {
        return;
    }
    let lignes = Arc::new(Mutex::new((0usize, Vec::new())));
    ajouter(
        &lignes,
        serde_json::json!({ "type": "system", "subtype": "init", "model": outil.nom().to_lowercase() }).to_string(),
    );
    pop_link::journal::info("terminal", &format!("agent {agent} · {} prêt", outil.nom()));
    sessions.insert(
        agent,
        SessionCodex {
            outil,
            exe: exe.to_path_buf(),
            config,
            dossier: dossier.to_path_buf(),
            token: token.to_string(),
            consigne: Some(consigne.to_string()),
            session: Arc::new(Mutex::new(None)),
            cumul: Arc::new(Mutex::new(CumulCodex::default())),
            tour: None,
            lignes,
        },
    );
}

fn ecrire_codex(d: &Directs, agent: i64, texte: &str) -> Result<(), String> {
    ecrire_codex_affiche(d, agent, texte, texte)
}

/// Lance un tour avec `texte` ; le fil montre `affiche` comme message de l'humain.
fn ecrire_codex_affiche(d: &Directs, agent: i64, texte: &str, affiche: &str) -> Result<(), String> {
    let mut sessions = d.1.lock().unwrap();
    let s = sessions
        .get_mut(&agent)
        .ok_or("Ce terminal n'est plus ouvert : rouvrez-le avec « + Terminal ».")?;
    // Un message envoyé pendant une réponse l'interrompt : le nouveau message part tout de suite.
    if let Some(t) = s.tour.as_mut() {
        if t.try_wait().ok().flatten().is_none() {
            let _ = t.kill();
            let _ = t.wait();
            ajouter(&s.lignes, ligne_interrompu());
        }
    }
    let message = match s.consigne.take() {
        Some(c) => format!("{c}\n\n{texte}"),
        None => texte.to_string(),
    };
    let id = s.session.lock().unwrap().clone();
    // Nouvelle conversation : son cumul de jetons part de zéro.
    if id.is_none() {
        *s.cumul.lock().unwrap() = CumulCodex::default();
    }
    let args = match s.outil {
        Tour::Codex => arguments_codex(&s.config, id.as_deref(), &message),
        Tour::Cursor => arguments_cursor(id.as_deref(), &message),
        Tour::Gemini => arguments_gemini(id.as_deref(), &message),
    };
    let outil = s.outil;
    let mut p = commande(&s.exe, &args, &s.dossier, &s.token)
        .spawn()
        .map_err(|e| {
            let m = format!("Lancement de {} impossible : {e}", s.outil.nom());
            pop_link::journal::erreur("terminal", &format!("agent {agent} · {m}"));
            m
        })?;
    ajouter(
        &s.lignes,
        serde_json::json!({ "type": "moi", "text": affiche }).to_string(),
    );
    let sortie = p.stdout.take().ok_or("Sortie indisponible.")?;
    let erreurs = p.stderr.take().ok_or("Sortie d'erreur indisponible.")?;
    // Codex écrit sa progression sur la sortie d'erreur : gardée pour le journal et montrée seulement en cas d'échec.
    let derniers = Arc::new(Mutex::new(Vec::<String>::new()));
    let d2 = derniers.clone();
    let err = std::thread::spawn(move || {
        for l in BufReader::new(erreurs).lines().map_while(Result::ok) {
            if !l.trim().is_empty() {
                pop_link::journal::info(
                    "terminal",
                    &format!("agent {agent} · {} : {l}", outil.nom()),
                );
                let mut g = d2.lock().unwrap();
                g.push(l);
                if g.len() > 5 {
                    g.remove(0);
                }
            }
        }
    });
    let (lignes, session, cumul) = (s.lignes.clone(), s.session.clone(), s.cumul.clone());
    let debut = std::time::Instant::now();
    std::thread::spawn(move || {
        let mut fini = false;
        let mut texte_gemini = String::new();
        for l in BufReader::new(sortie).lines().map_while(Result::ok) {
            let ms = debut.elapsed().as_millis() as u64;
            let t = match outil {
                Tour::Codex => traduire_codex(&l, ms, &mut cumul.lock().unwrap()),
                Tour::Cursor => traduire_cursor(&l),
                Tour::Gemini => traduire_gemini(&l, &mut texte_gemini),
            };
            if let Some(id) = t.session {
                *session.lock().unwrap() = Some(id);
            }
            fini |= t.fin;
            for x in t.lignes {
                ajouter(&lignes, x);
            }
        }
        let _ = err.join();
        if !fini {
            let detail = derniers.lock().unwrap().join(" · ");
            let texte = if detail.is_empty() {
                format!("{} s'est arrêté sans répondre.", outil.nom())
            } else {
                detail
            };
            ajouter(
                &lignes,
                serde_json::json!({ "type": "erreur", "text": texte }).to_string(),
            );
            ajouter(
                &lignes,
                serde_json::json!({ "type": "result", "is_error": true }).to_string(),
            );
        }
    });
    s.tour = Some(p);
    Ok(())
}

/// Ligne du fil : la réponse en cours a été interrompue par l'humain.
fn ligne_interrompu() -> String {
    serde_json::json!({ "type": "interrompu" }).to_string()
}

/// Numéro des demandes de contrôle envoyées par POP Roblox à Claude Code (interruption).
static CONTROLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Demande d'interruption du protocole de contrôle de Claude Code (flux JSON) : arrête le tour en cours, la session
/// et son historique restent.
pub fn demande_interruption() -> String {
    let n = CONTROLE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    serde_json::json!({ "type": "control_request", "request_id": format!("pop-interruption-{n}"), "request": { "subtype": "interrupt" } }).to_string()
}

/// Interrompt la réponse en cours d'un agent en direct, sans fermer son terminal : Claude reçoit une demande
/// d'interruption ; Codex, Cursor et Gemini (un processus par tour) voient leur tour arrêté. On peut écrire ensuite.
pub fn interrompre(d: &Directs, agent: i64) -> Result<(), String> {
    if let Some(s) = d.1.lock().unwrap().get_mut(&agent) {
        let Some(t) = s.tour.as_mut() else {
            return Ok(());
        };
        if t.try_wait().ok().flatten().is_none() {
            let _ = t.kill();
            let _ = t.wait();
            ajouter(&s.lignes, ligne_interrompu());
        }
        return Ok(());
    }
    let sessions = d.0.lock().unwrap();
    let s = sessions
        .get(&agent)
        .ok_or("Ce terminal n'est plus ouvert : rouvrez-le avec « + Terminal ».")?;
    envoyer(&s.entree, &demande_interruption())?;
    // Les demandes d'autorisation en attente n'ont plus d'objet.
    s.demandes.lock().unwrap().attente.clear();
    ajouter(&s.lignes, ligne_interrompu());
    Ok(())
}

/// Dossier de configuration de Claude Code (`CLAUDE_CONFIG_DIR`, sinon `~/.claude`).
fn dossier_claude() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    let maison = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(maison).join(".claude"))
}

/// Transcription d'une session de Claude Code : `projects/<dossier>/<session>.jsonl`.
fn transcription(session: &str) -> Option<PathBuf> {
    if session.is_empty() || session.contains(['/', '\\', '.']) {
        return None;
    }
    let projets = dossier_claude()?.join("projects");
    std::fs::read_dir(projets)
        .ok()?
        .flatten()
        .map(|e| e.path().join(format!("{session}.jsonl")))
        .find(|p| p.is_file())
}

/// Message tapé par l'humain dans une ligne de transcription (pas un résultat d'outil, ni un message interne).
fn message_humain(v: &Value) -> bool {
    if v["type"] != "user" || v["isMeta"] == true || v["isSidechain"] == true {
        return false;
    }
    match &v["message"]["content"] {
        Value::String(t) => !t.starts_with("<command-") && !t.starts_with("<local-command"),
        Value::Array(a) => {
            !a.is_empty()
                && a.iter().all(|c| c["type"] != "tool_result")
                && a.iter()
                    .any(|c| c["type"] == "text" || c["type"] == "image")
        }
        _ => false,
    }
}

/// Coupe une transcription juste avant un message de l'humain : `depuis_fin` = 0 pour le dernier, 1 pour
/// l'avant-dernier… Rend les lignes gardées, ou `None` si ce message n'existe pas.
pub fn couper_transcription(contenu: &str, depuis_fin: usize) -> Option<String> {
    let lignes: Vec<&str> = contenu.lines().collect();
    let humains: Vec<usize> = lignes
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            serde_json::from_str::<Value>(l)
                .map(|v| message_humain(&v))
                .unwrap_or(false)
        })
        .map(|(i, _)| i)
        .collect();
    let i = *humains.get(humains.len().checked_sub(depuis_fin + 1)?)?;
    let mut s = lignes[..i].join("\n");
    if !s.is_empty() {
        s.push('\n');
    }
    Some(s)
}

/// Modifie un message déjà envoyé (`depuis_fin` : 0 pour le dernier) et repart de là.
/// - Claude : la conversation est reprise juste avant ce message (copie coupée de sa transcription, nouvelle
///   session), puis le message modifié part : Claude ne voit ni l'ancienne version ni ce qui a suivi.
/// - Codex, Cursor, Gemini : leur session ne se rembobine pas ; seul le dernier message se modifie, et l'agent reçoit
///   la correction en lui disant d'ignorer la version précédente.
pub fn modifier(d: &Directs, agent: i64, depuis_fin: usize, texte: &str) -> Result<(), String> {
    let marque = serde_json::json!({ "type": "remplace", "depuis_fin": depuis_fin }).to_string();
    // Le verrou des IA par tours est relâché avant la suite (qui le reprend).
    let tour =
        d.1.lock()
            .unwrap()
            .get(&agent)
            .map(|s| (s.outil.nom(), s.lignes.clone()));
    if let Some((nom, lignes)) = tour {
        if depuis_fin > 0 {
            return Err(format!("Avec {nom}, seul le dernier message se modifie."));
        }
        ajouter(&lignes, marque);
    } else {
        let (r, lignes, reprise) = {
            let mut sessions = d.0.lock().unwrap();
            let s = sessions
                .get_mut(&agent)
                .ok_or("Ce terminal n'est plus ouvert : rouvrez-le avec « + Terminal ».")?;
            let session = s
                .etat
                .lock()
                .unwrap()
                .session
                .clone()
                .ok_or("La conversation n'a pas encore commencé.")?;
            let source = transcription(&session).ok_or(
                "Transcription de Claude introuvable : impossible de reprendre avant ce message.",
            )?;
            let contenu = std::fs::read_to_string(&source)
                .map_err(|e| format!("Transcription de Claude illisible : {e}"))?;
            let coupe = couper_transcription(&contenu, depuis_fin)
                .ok_or("Ce message n'est plus dans la conversation de Claude.")?;
            let dossier = std::env::temp_dir().join("pop-roblox-reprises");
            std::fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
            let n = CONTROLE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let chemin = dossier.join(format!("{session}-{agent}-{n}.jsonl"));
            std::fs::write(&chemin, coupe).map_err(|e| e.to_string())?;
            let _ = s.process.kill();
            let _ = s.process.wait();
            // Laisse le lecteur de l'ancien processus écrire sa ligne de fin avant le nouveau message.
            std::thread::sleep(std::time::Duration::from_millis(300));
            (
                s.relance.clone(),
                s.lignes.clone(),
                chemin.to_string_lossy().to_string(),
            )
        };
        ajouter(&lignes, marque);
        let auto = auto_demande(&r.1);
        let base: Vec<String> = r.1.into_iter().filter(|a| a != "--fork-session").collect();
        let mut args = avec_mode(&base, auto, Some(&reprise));
        args.push("--fork-session".into());
        ouvrir(d, agent, &r.0, &args, &r.2, &r.3)?;
        return ecrire(d, agent, texte, &[], &[]);
    }
    let correction = format!(
        "Correction de mon dernier message : ignore la version précédente et fais plutôt ceci.\n\n{texte}"
    );
    ecrire_codex_affiche(d, agent, &correction, texte)
}

/// Arguments d'un tour de Cursor Agent (#636) : mode sans fenêtre, flux JSON, dossier et serveurs MCP approuvés.
pub fn arguments_cursor(session: Option<&str>, message: &str) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--trust",
        "--approve-mcps",
    ]
    .map(String::from)
    .to_vec();
    if let Some(id) = session {
        a.extend(["--resume".into(), id.into()]);
    }
    a.push(message.into());
    a
}

/// Arguments d'un tour de Gemini (Antigravity CLI, #640) : sans fenêtre, flux JSON, reprise de la conversation.
pub fn arguments_gemini(session: Option<&str>, message: &str) -> Vec<String> {
    let mut a: Vec<String> = vec!["--output-format".into(), "stream-json".into()];
    if let Some(id) = session {
        a.extend(["--conversation".into(), id.into()]);
    }
    a.extend(["-p".into(), message.into()]);
    a
}

/// Lit un fichier JSON de configuration (absent ou vide : objet vide) ; un fichier illisible n'est jamais écrasé.
fn objet_json(existant: Option<&str>, nom: &str) -> Result<serde_json::Value, String> {
    let v: serde_json::Value = match existant.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => serde_json::from_str(t)
            .map_err(|_| format!("{nom} est illisible : corrigez-le, Forge ne l'écrase pas."))?,
        None => serde_json::json!({}),
    };
    if v.is_object() {
        Ok(v)
    } else {
        Err(format!("{nom} n'est pas un objet JSON."))
    }
}

/// Serveur MCP « pop-roblox » pour Gemini (~/.gemini/config/mcp_config.json) : l'adresse seule, agy se connecte à POP
/// par OAuth (aucune clé dans le fichier). Les autres serveurs ne bougent pas.
pub fn mcp_gemini(existant: Option<&str>, serveur: &str) -> Result<String, String> {
    let mut v = objet_json(existant, "mcp_config.json")?;
    let serveurs = v
        .as_object_mut()
        .and_then(|o| {
            o.entry("mcpServers")
                .or_insert_with(|| serde_json::json!({}))
                .as_object_mut()
        })
        .ok_or("mcpServers n'est pas un objet dans mcp_config.json.")?;
    serveurs.insert(
        "pop-roblox".into(),
        serde_json::json!({ "serverUrl": format!("{}/mcp", serveur.trim_end_matches('/')) }),
    );
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

/// Autorise les outils de POP sans question en mode sans fenêtre (`mcp(pop-roblox/*)` dans permissions.allow de
/// ~/.gemini/antigravity-cli/settings.json) ; le reste des réglages ne bouge pas.
pub fn reglages_gemini(existant: Option<&str>) -> Result<String, String> {
    let mut v = objet_json(existant, "settings.json")?;
    let permissions = v
        .as_object_mut()
        .and_then(|o| {
            o.entry("permissions")
                .or_insert_with(|| serde_json::json!({}))
                .as_object_mut()
        })
        .ok_or("permissions n'est pas un objet dans settings.json.")?;
    let allow = permissions
        .entry("allow")
        .or_insert_with(|| serde_json::json!([]))
        .as_array_mut()
        .ok_or("permissions.allow n'est pas une liste dans settings.json.")?;
    let regle = serde_json::json!("mcp(pop-roblox/*)");
    if !allow.contains(&regle) {
        allow.push(regle);
    }
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

/// Événement de Gemini (`agy --output-format stream-json`) : le texte arrive par morceaux (`text_delta`), rassemblés
/// jusqu'à la fin de l'étape ; un outil s'affiche à la fin de son étape, avec son résultat.
pub fn traduire_gemini(ligne: &str, texte: &mut String) -> Traduction {
    use serde_json::{json, Value};
    let mut t = Traduction {
        lignes: vec![],
        session: None,
        fin: false,
    };
    let Ok(v) = serde_json::from_str::<Value>(ligne) else {
        return t;
    };
    let u = &v["step_update"];
    t.session = v["conversation_id"]
        .as_str()
        .or(u["conversation_id"].as_str())
        .or(v["result"]["conversation_id"].as_str())
        .map(String::from);
    match v["event"].as_str().unwrap_or("") {
        "step_update" => match u["step_type"].as_str().unwrap_or("") {
            "agent_response" => {
                texte.push_str(u["text_delta"].as_str().unwrap_or_default());
                if u["state"] == "DONE" && !texte.trim().is_empty() {
                    t.lignes.push(json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": std::mem::take(texte) }] } }).to_string());
                }
            }
            "tool" if u["state"] == "DONE" => {
                let i = &u["tool_info"];
                let nom = i["name"]
                    .as_str()
                    .or(u["tool_name"].as_str())
                    .unwrap_or("outil");
                t.lignes.push(json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "name": nom, "input": i["parameters"].clone() }] } }).to_string());
                let erreur = !i["error"].is_null();
                let contenu = if erreur {
                    i["error"]["message"]
                        .as_str()
                        .unwrap_or("erreur")
                        .to_string()
                } else {
                    i["output"]
                        .as_str()
                        .map(String::from)
                        .unwrap_or_else(|| i["output"].to_string())
                };
                t.lignes.push(json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "is_error": erreur, "content": contenu }] } }).to_string());
            }
            _ => {}
        },
        "result" => {
            t.fin = true;
            let r = &v["result"];
            let ms = (r["duration_seconds"].as_f64().unwrap_or(0.0) * 1000.0) as u64;
            let ok = r["status"] == "SUCCESS";
            if !ok {
                let m = r["error"].as_str().unwrap_or("Gemini a échoué.");
                t.lignes.push(json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": m }] } }).to_string());
            }
            t.lignes
                .push(json!({ "type": "result", "is_error": !ok, "duration_ms": ms }).to_string());
        }
        _ => {}
    }
    t
}

/// Ajoute le serveur MCP « pop-roblox » à la configuration de Cursor (~/.cursor/mcp.json) sans toucher aux autres
/// serveurs ; la clé reste dans POP_TOKEN (`${env:POP_TOKEN}`, jamais écrite). Un fichier illisible n'est pas écrasé.
pub fn mcp_cursor(existant: Option<&str>, serveur: &str) -> Result<String, String> {
    let mut v: serde_json::Value = match existant.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => serde_json::from_str(t).map_err(|_| {
            "~/.cursor/mcp.json est illisible : corrigez-le, Forge ne l'écrase pas.".to_string()
        })?,
        None => serde_json::json!({}),
    };
    let o = v
        .as_object_mut()
        .ok_or("~/.cursor/mcp.json n'est pas un objet JSON.")?;
    let serveurs = o
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}))
        .as_object_mut()
        .ok_or("mcpServers n'est pas un objet dans ~/.cursor/mcp.json.")?;
    serveurs.insert(
        "pop-roblox".into(),
        serde_json::json!({
            "url": format!("{}/mcp", serveur.trim_end_matches('/')),
            "headers": { "Authorization": "Bearer ${env:POP_TOKEN}" }
        }),
    );
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

/// Événement de Cursor Agent (`--output-format stream-json`), déjà proche du format de Claude Code : seuls les appels
/// d'outils (`tool_call`) sont traduits.
pub fn traduire_cursor(ligne: &str) -> Traduction {
    use serde_json::{json, Value};
    let mut t = Traduction {
        lignes: vec![],
        session: None,
        fin: false,
    };
    let Ok(v) = serde_json::from_str::<Value>(ligne) else {
        if !ligne.trim().is_empty() {
            t.lignes.push(ligne.to_string());
        }
        return t;
    };
    t.session = v["session_id"].as_str().map(String::from);
    match v["type"].as_str().unwrap_or("") {
        "system" | "assistant" => t.lignes.push(ligne.to_string()),
        "result" => {
            t.fin = true;
            t.lignes.push(ligne.to_string());
        }
        "tool_call" => {
            // { "tool_call": { "<genre>ToolCall": { "args": …, "result": … } } } ou { "function": { name, arguments } }
            let Some((genre, x)) = v["tool_call"].as_object().and_then(|o| o.iter().next()) else {
                return t;
            };
            let nom = x["name"]
                .as_str()
                .or(x["args"]["toolName"].as_str())
                .or(x["args"]["name"].as_str())
                .map(String::from)
                .unwrap_or_else(|| genre.trim_end_matches("ToolCall").to_string());
            if v["subtype"] == "started" {
                let args = if x["arguments"].is_null() {
                    x["args"].clone()
                } else {
                    x["arguments"].clone()
                };
                t.lignes.push(json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "name": nom, "input": args }] } }).to_string());
            } else if v["subtype"] == "completed" {
                let r = &x["result"];
                let erreur = !r["error"].is_null() || !r["failure"].is_null();
                let contenu = r["success"]["content"]
                    .as_str()
                    .map(String::from)
                    .or_else(|| r["error"]["message"].as_str().map(String::from))
                    .unwrap_or_else(|| r.to_string());
                t.lignes.push(json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "is_error": erreur, "content": contenu }] } }).to_string());
            }
        }
        _ => {}
    }
    t
}

/// Lignes du terminal tirées d'un événement de `codex exec --json`, au format du terminal de Claude Code.
pub struct Traduction {
    pub lignes: Vec<String>,
    pub session: Option<String>,
    /// Fin du tour (réussi ou non).
    pub fin: bool,
}

/// Jetons du tour au format de Claude Code (`usage` de sa ligne `result`), tirés du cumul de Codex (#733). Codex compte
/// le cache dans `input_tokens` : l'entrée affichée est ce qui reste hors cache. Pas de coût : Codex n'en donne pas.
/// `None` si Codex n'a pas donné ses jetons (le terminal affiche alors « jetons non communiqués »).
fn jetons_du_tour(u: &serde_json::Value, cumul: &mut CumulCodex) -> Option<serde_json::Value> {
    let n = |k: &str| u[k].as_u64();
    let c = CumulCodex {
        entree: n("input_tokens")?,
        cache_lu: n("cached_input_tokens").unwrap_or(0),
        cache_ecrit: n("cache_write_input_tokens").unwrap_or(0),
        sortie: n("output_tokens")?,
    };
    let p = *cumul;
    // Un cumul qui baisse : la conversation est repartie de zéro (nouvelle conversation, historique compacté) ; le
    // tour compte alors en entier.
    let p = if c.entree >= p.entree
        && c.cache_lu >= p.cache_lu
        && c.cache_ecrit >= p.cache_ecrit
        && c.sortie >= p.sortie
    {
        p
    } else {
        CumulCodex::default()
    };
    *cumul = c;
    let (cache_lu, cache_ecrit) = (c.cache_lu - p.cache_lu, c.cache_ecrit - p.cache_ecrit);
    Some(serde_json::json!({
        "input_tokens": (c.entree - p.entree).saturating_sub(cache_lu + cache_ecrit),
        "cache_read_input_tokens": cache_lu,
        "cache_creation_input_tokens": cache_ecrit,
        "output_tokens": c.sortie - p.sortie,
    }))
}

pub fn traduire_codex(ligne: &str, ms: u64, cumul: &mut CumulCodex) -> Traduction {
    use serde_json::{json, Value};
    let mut t = Traduction {
        lignes: vec![],
        session: None,
        fin: false,
    };
    let Ok(v) = serde_json::from_str::<Value>(ligne) else {
        if !ligne.trim().is_empty() {
            t.lignes.push(ligne.to_string());
        }
        return t;
    };
    let texte = |x: &Value| x.as_str().unwrap_or_default().to_string();
    let item = &v["item"];
    let genre = item["type"]
        .as_str()
        .or(item["item_type"].as_str())
        .unwrap_or("");
    match v["type"].as_str().unwrap_or("") {
        "thread.started" | "thread.resumed" => t.session = v["thread_id"].as_str().map(String::from),
        "item.started" => match genre {
            "mcp_tool_call" => t.lignes.push(json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use",
                "name": format!("mcp__{}__{}", texte(&item["server"]), texte(&item["tool"])), "input": item["arguments"].clone() }] } }).to_string()),
            "command_execution" => t.lignes.push(json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use",
                "name": "commande", "input": texte(&item["command"]) }] } }).to_string()),
            _ => {}
        },
        "item.completed" => match genre {
            "agent_message" | "assistant_message" => t.lignes.push(json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": texte(&item["text"]) }] } }).to_string()),
            "mcp_tool_call" | "command_execution" => {
                let erreur = item["status"].as_str() == Some("failed") || !item["error"].is_null();
                let contenu = if !item["error"].is_null() {
                    item["error"]["message"].as_str().map(String::from).unwrap_or_else(|| item["error"].to_string())
                } else if genre == "command_execution" {
                    texte(&item["aggregated_output"])
                } else {
                    item["result"]["content"][0]["text"].as_str().map(String::from).unwrap_or_else(|| texte(&item["status"]))
                };
                t.lignes.push(json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "is_error": erreur, "content": contenu }] } }).to_string());
            }
            "error" => t.lignes.push(json!({ "type": "erreur", "text": texte(&item["message"]) }).to_string()),
            _ => {}
        },
        "turn.completed" => {
            t.fin = true;
            let mut r = json!({ "type": "result", "is_error": false, "duration_ms": ms });
            if let Some(u) = jetons_du_tour(&v["usage"], cumul) {
                r["usage"] = u;
            }
            t.lignes.push(r.to_string());
        }
        "turn.failed" | "error" => {
            t.fin = true;
            let m = v["error"]["message"].as_str().or(v["message"].as_str()).unwrap_or("Codex a échoué.");
            t.lignes.push(json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": m }] } }).to_string());
            t.lignes.push(json!({ "type": "result", "is_error": true, "duration_ms": ms }).to_string());
        }
        _ => {}
    }
    t
}

#[cfg(test)]
mod tests {
    #[test]
    fn interruption_au_format_du_controle() {
        let v: serde_json::Value = serde_json::from_str(&super::demande_interruption()).unwrap();
        assert_eq!(v["type"], "control_request");
        assert_eq!(v["request"]["subtype"], "interrupt");
        assert!(v["request_id"]
            .as_str()
            .unwrap()
            .starts_with("pop-interruption-"));
        assert_ne!(super::demande_interruption(), super::demande_interruption());
    }

    #[test]
    fn transcription_coupee_avant_le_message_modifie() {
        let l = [
            r#"{"type":"summary","summary":"x"}"#,
            r#"{"type":"user","message":{"role":"user","content":"Premier"},"uuid":"u1"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"ok"}]},"uuid":"a1"}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"r"}]}}"#,
            r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"interne"}}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"Deuxième"}]},"uuid":"u2"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"ok 2"}]},"uuid":"a2"}"#,
        ]
        .join("\n");
        // Dernier message (« Deuxième ») : tout ce qui le précède reste.
        let c = super::couper_transcription(&l, 0).unwrap();
        assert!(c.contains("ok\"") && c.contains("interne") && !c.contains("Deuxième"));
        // Avant-dernier (« Premier ») : seul le résumé reste.
        let c = super::couper_transcription(&l, 1).unwrap();
        assert_eq!(c.trim(), r#"{"type":"summary","summary":"x"}"#);
        // Il n'y a que deux messages de l'humain.
        assert!(super::couper_transcription(&l, 2).is_none());
    }

    #[test]
    fn date_les_lignes_json_seulement() {
        let l = super::dater(r#"{"type":"moi","text":"go"}"#.into(), 1_700_000_000_000);
        assert_eq!(l, r#"{"pop_at":1700000000000,"type":"moi","text":"go"}"#);
        let v: serde_json::Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["pop_at"], 1_700_000_000_000u64);
        assert_eq!(super::dater("texte brut".into(), 1), "texte brut");
        assert_eq!(super::dater("{}".into(), 1), "{}");
        assert_eq!(super::dater("{ }".into(), 1), "{ }");
    }

    #[test]
    fn gemini_arguments_et_config() {
        assert_eq!(
            super::arguments_gemini(None, "Bonjour"),
            ["--output-format", "stream-json", "-p", "Bonjour"]
        );
        assert_eq!(
            &super::arguments_gemini(Some("c1"), "Suite")[2..],
            ["--conversation", "c1", "-p", "Suite"]
        );
        let m = super::mcp_gemini(
            Some(r#"{"mcpServers":{"autre":{"command":"x"}}}"#),
            "http://127.0.0.1:8190/",
        )
        .unwrap();
        let v: serde_json::Value = serde_json::from_str(&m).unwrap();
        assert_eq!(v["mcpServers"]["autre"]["command"], "x");
        assert_eq!(
            v["mcpServers"]["pop-roblox"]["serverUrl"],
            "http://127.0.0.1:8190/mcp"
        );
        assert!(!m.contains("pop_") && !m.contains("Authorization"));
        let r = super::reglages_gemini(Some(
            r#"{"theme":"sombre","permissions":{"allow":["command(git)"]}}"#,
        ))
        .unwrap();
        let w: serde_json::Value = serde_json::from_str(&r).unwrap();
        assert_eq!(w["theme"], "sombre");
        assert_eq!(
            w["permissions"]["allow"],
            serde_json::json!(["command(git)", "mcp(pop-roblox/*)"])
        );
        assert_eq!(super::reglages_gemini(Some(&r)).unwrap(), r);
        assert!(super::mcp_gemini(Some("{oups"), "https://x").is_err());
    }

    #[test]
    fn gemini_traduction() {
        let mut texte = String::new();
        let t = super::traduire_gemini(
            r#"{"event":"init","conversation_id":"g1","init":{}}"#,
            &mut texte,
        );
        assert_eq!(t.session.as_deref(), Some("g1"));
        let d = |x: &str, e: &str| {
            format!(
                r#"{{"event":"step_update","step_update":{{"conversation_id":"g1","step_index":2,"state":"{e}","step_type":"agent_response","text_delta":"{x}"}}}}"#
            )
        };
        assert!(super::traduire_gemini(&d("Bon", "ACTIVE"), &mut texte)
            .lignes
            .is_empty());
        let t = super::traduire_gemini(&d("jour", "DONE"), &mut texte);
        assert!(t.lignes[0].contains(r#""text":"Bonjour""#) && texte.is_empty());
        let t = super::traduire_gemini(
            r#"{"event":"step_update","step_update":{"conversation_id":"g1","step_index":4,"state":"DONE","step_type":"tool","tool_name":"list_tasks","tool_info":{"name":"list_tasks","parameters":{},"output":"3 tâches"}}}"#,
            &mut texte,
        );
        assert!(t.lignes[0].contains("list_tasks") && t.lignes[1].contains("3 tâches"));
        let t = super::traduire_gemini(
            r#"{"event":"result","result":{"conversation_id":"g1","status":"ERROR","error":"authentication required","duration_seconds":1.5}}"#,
            &mut texte,
        );
        assert!(
            t.fin
                && t.lignes[0].contains("authentication required")
                && t.lignes[1].contains(r#""duration_ms":1500"#)
        );
    }

    #[test]
    fn cursor_arguments_et_mcp() {
        let a = super::arguments_cursor(None, "Bonjour");
        assert_eq!(
            a,
            [
                "-p",
                "--output-format",
                "stream-json",
                "--trust",
                "--approve-mcps",
                "Bonjour"
            ]
        );
        let b = super::arguments_cursor(Some("s1"), "Suite");
        assert_eq!(&b[5..], ["--resume", "s1", "Suite"]);
        let m = super::mcp_cursor(
            Some(r#"{"mcpServers":{"autre":{"url":"x"}},"z":1}"#),
            "http://127.0.0.1:8190/",
        )
        .unwrap();
        let v: serde_json::Value = serde_json::from_str(&m).unwrap();
        assert_eq!(v["mcpServers"]["autre"]["url"], "x");
        assert_eq!(v["z"], 1);
        assert_eq!(
            v["mcpServers"]["pop-roblox"]["url"],
            "http://127.0.0.1:8190/mcp"
        );
        assert_eq!(
            v["mcpServers"]["pop-roblox"]["headers"]["Authorization"],
            "Bearer ${env:POP_TOKEN}"
        );
        assert!(!m.contains("pop_"));
        assert!(super::mcp_cursor(Some("{pas du json"), "https://x").is_err());
        assert!(super::mcp_cursor(None, "https://x")
            .unwrap()
            .contains("pop-roblox"));
    }

    #[test]
    fn cursor_traduction() {
        let t = super::traduire_cursor(
            r#"{"type":"system","subtype":"init","session_id":"s9","model":"auto"}"#,
        );
        assert_eq!(t.session.as_deref(), Some("s9"));
        let t = super::traduire_cursor(
            r#"{"type":"tool_call","subtype":"started","call_id":"c1","tool_call":{"mcpToolCall":{"args":{"toolName":"list_tasks"}}},"session_id":"s9"}"#,
        );
        assert!(t.lignes[0].contains(r#""name":"list_tasks""#) && t.lignes[0].contains("tool_use"));
        let t = super::traduire_cursor(
            r#"{"type":"tool_call","subtype":"completed","call_id":"c1","tool_call":{"readToolCall":{"args":{"path":"a"},"result":{"success":{"content":"3 tâches"}}}}}"#,
        );
        assert!(t.lignes[0].contains("3 tâches") && t.lignes[0].contains(r#""is_error":false"#));
        let t = super::traduire_cursor(
            r#"{"type":"result","subtype":"success","is_error":false,"duration_ms":900,"session_id":"s9"}"#,
        );
        assert!(t.fin && t.lignes.len() == 1);
        assert!(super::traduire_cursor(r#"{"type":"user","message":{}}"#)
            .lignes
            .is_empty());
    }

    #[test]
    fn codex_arguments() {
        let c = super::config_codex("http://127.0.0.1:8190/");
        assert_eq!(c[1], "mcp_servers.pop.url=http://127.0.0.1:8190/mcp");
        let a = super::arguments_codex(&c, None, "Bonjour");
        assert_eq!(
            &a[4..],
            ["exec", "--json", "--skip-git-repo-check", "Bonjour"]
        );
        let b = super::arguments_codex(&c, Some("th_1"), "Suite");
        assert_eq!(
            &b[4..],
            [
                "exec",
                "--json",
                "--skip-git-repo-check",
                "resume",
                "th_1",
                "Suite"
            ]
        );
    }

    #[test]
    fn codex_traduction() {
        let mut c = super::CumulCodex::default();
        let mut tr = |l: &str, ms: u64| super::traduire_codex(l, ms, &mut c);
        let t = tr(r#"{"type":"thread.started","thread_id":"th_9"}"#, 0);
        assert_eq!(t.session.as_deref(), Some("th_9"));
        let t = tr(
            r#"{"type":"item.completed","item":{"id":"i3","type":"agent_message","text":"Prêt."}}"#,
            0,
        );
        assert!(
            t.lignes[0].contains(r#""text":"Prêt.""#)
                && t.lignes[0].contains(r#""type":"assistant""#)
        );
        let t = tr(
            r#"{"type":"item.started","item":{"id":"i1","type":"mcp_tool_call","server":"pop","tool":"list_tasks","arguments":{}}}"#,
            0,
        );
        assert!(t.lignes[0].contains("mcp__pop__list_tasks"));
        let t = tr(
            r#"{"type":"item.completed","item":{"id":"i1","type":"mcp_tool_call","server":"pop","tool":"list_tasks","status":"completed","result":{"content":[{"type":"text","text":"3 tâches"}]}}}"#,
            0,
        );
        assert!(t.lignes[0].contains("3 tâches") && t.lignes[0].contains(r#""is_error":false"#));
        // Sans jetons : pas d'usage, le terminal affiche « jetons non communiqués ».
        let t = tr(r#"{"type":"turn.completed","usage":{}}"#, 1200);
        assert!(t.fin && t.lignes[0].contains(r#""duration_ms":1200"#));
        assert!(!t.lignes[0].contains("usage"));
        let t = tr(
            r#"{"type":"turn.failed","error":{"message":"Not logged in"}}"#,
            5,
        );
        assert!(
            t.fin
                && t.lignes[0].contains("Not logged in")
                && t.lignes[1].contains(r#""is_error":true"#)
        );
    }

    /// #733 : vraies lignes de codex-cli 0.166 (29/11), deux tours de la même conversation (`exec` puis `exec resume`) :
    /// Codex donne le cumul de la conversation, Forge en tire les jetons du tour au format de Claude Code.
    #[test]
    fn codex_jetons_du_tour() {
        let usage = |t: &super::Traduction| -> serde_json::Value {
            serde_json::from_str::<serde_json::Value>(&t.lignes[0]).unwrap()["usage"].clone()
        };
        let mut c = super::CumulCodex::default();
        let t = super::traduire_codex(
            r#"{"type":"turn.completed","usage":{"input_tokens":14650,"cached_input_tokens":11520,"cache_write_input_tokens":0,"output_tokens":6,"reasoning_output_tokens":0}}"#,
            900,
            &mut c,
        );
        assert_eq!(
            usage(&t),
            serde_json::json!({ "input_tokens": 3130, "cache_read_input_tokens": 11520, "cache_creation_input_tokens": 0, "output_tokens": 6 })
        );
        let t = super::traduire_codex(
            r#"{"type":"turn.completed","usage":{"input_tokens":29320,"cached_input_tokens":25984,"cache_write_input_tokens":0,"output_tokens":13,"reasoning_output_tokens":0}}"#,
            800,
            &mut c,
        );
        assert_eq!(
            usage(&t),
            serde_json::json!({ "input_tokens": 206, "cache_read_input_tokens": 14464, "cache_creation_input_tokens": 0, "output_tokens": 7 })
        );
        // Conversation repartie de zéro (cumul plus petit) : le tour compte en entier.
        let t = super::traduire_codex(
            r#"{"type":"turn.completed","usage":{"input_tokens":5000,"cached_input_tokens":1000,"cache_write_input_tokens":200,"output_tokens":4}}"#,
            700,
            &mut c,
        );
        assert_eq!(
            usage(&t),
            serde_json::json!({ "input_tokens": 3800, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 200, "output_tokens": 4 })
        );
    }

    use super::*;

    fn b64(o: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(o)
    }

    #[test]
    fn message_et_arguments() {
        let m: Value = serde_json::from_str(&message("dis \"bonjour\"", &[]).unwrap()).unwrap();
        assert_eq!(m["type"], "user");
        assert_eq!(m["message"]["content"][0]["text"], "dis \"bonjour\"");
        let a = arguments_claude(Path::new("c.json"), "Consigne", false);
        let pos = |x: &str| a.iter().position(|y| y == x).unwrap();
        assert_eq!(a[pos("--input-format") + 1], "stream-json");
        assert_eq!(a[pos("--output-format") + 1], "stream-json");
        assert_eq!(a[pos("--mcp-config") + 1], "c.json");
        assert_eq!(a[pos("--append-system-prompt") + 1], "Consigne");
        // #613 : sans cette option, Claude Code refuse tout outil hors POP sans rien demander.
        assert_eq!(a[pos("--permission-prompt-tool") + 1], "stdio");
        assert!(!a.iter().any(|x| x == "--permission-mode"));
    }

    /// #663 : le mode auto ajoute `--permission-mode auto` et garde la demande d'autorisation par le flux ; changer
    /// de mode remplace l'option et reprend la session, sans doublon.
    #[test]
    fn arguments_mode_auto() {
        let a = arguments_claude(Path::new("c.json"), "Consigne", true);
        let pos = |x: &str| a.iter().position(|y| y == x).unwrap();
        assert_eq!(a[pos("--permission-mode") + 1], "auto");
        assert_eq!(a[pos("--permission-prompt-tool") + 1], "stdio");
        assert!(auto_demande(&a));
        let b = avec_mode(&a, false, Some("s1"));
        assert!(!auto_demande(&b));
        assert!(!b.iter().any(|x| x == "--permission-mode"));
        assert_eq!(b[b.iter().position(|y| y == "--resume").unwrap() + 1], "s1");
        let c = avec_mode(&b, true, Some("s2"));
        assert_eq!(c.iter().filter(|x| *x == "--resume").count(), 1);
        assert_eq!(c.iter().filter(|x| *x == "--permission-mode").count(), 1);
        assert_eq!(c[c.iter().position(|y| y == "--resume").unwrap() + 1], "s2");
        // Le reste ne bouge pas.
        assert_eq!(
            c[c.iter()
                .position(|y| y == "--append-system-prompt")
                .unwrap()
                + 1],
            "Consigne"
        );
        let m: Value = serde_json::from_str(&ligne_mode(false, true)).unwrap();
        assert_eq!(
            (
                m["type"].as_str(),
                m["auto"].as_bool(),
                m["refus"].as_bool()
            ),
            (Some("mode"), Some(false), Some(true))
        );
    }

    /// Attend qu'une ligne contenant `n` arrive dans le terminal `agent`.
    #[cfg(unix)]
    fn attendre_ligne(d: &Directs, agent: i64, n: &str) -> Lecture {
        for _ in 0..200 {
            let l = lire(d, agent, 0).unwrap();
            if l.lignes.iter().any(|x| x.contains(n)) {
                return l;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("{n} absent : {:?}", lire(d, agent, 0).unwrap().lignes)
    }

    /// #663 : un faux Claude Code qui dit son mode dans `init` puis recopie ses arguments. En mode auto, le terminal
    /// est marqué auto ; changer de mode le relance avec `--resume` de sa session et sans `--permission-mode`.
    #[cfg(unix)]
    #[test]
    fn mode_auto_et_changement() {
        let d = Directs::default();
        let script = r#"m=default; case "$*" in *"--permission-mode auto"*) m=auto;; esac; echo "{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"s1\",\"permissionMode\":\"$m\"}"; echo "ARGS $*"; sleep 5"#;
        let args: Vec<String> = ["-c", script, "x", "--permission-mode", "auto"]
            .map(String::from)
            .to_vec();
        ouvrir(
            &d,
            9,
            Path::new("/bin/sh"),
            &args,
            Path::new("/tmp"),
            "pop_x",
        )
        .unwrap();
        let l = attendre_ligne(&d, 9, "ARGS");
        assert_eq!(l.auto, Some(true), "{:?}", l.lignes);
        assert!(!l.lignes.iter().any(|x| x.contains("\"refus\":true")));
        changer_mode(&d, 9, false).unwrap();
        let l = attendre_ligne(&d, 9, "--resume s1");
        assert_eq!(l.auto, Some(false));
        let derniere = l
            .lignes
            .iter()
            .rev()
            .find(|x| x.starts_with("ARGS"))
            .unwrap();
        assert!(!derniere.contains("--permission-mode"), "{derniere}");
        assert!(l
            .lignes
            .iter()
            .any(|x| x.contains("\"type\":\"mode\"") && x.contains("\"auto\":false")));
        changer_mode(&d, 9, true).unwrap();
        let l = attendre_ligne(&d, 9, "--permission-mode auto --resume s1");
        assert_eq!(l.auto, Some(true));
        fermer(&d, 9);
    }

    /// #663 : Claude Code qui refuse le mode auto, soit en s'arrêtant tout de suite, soit en démarrant dans un autre
    /// mode : Forge le dit et le terminal marche en « Demander à chaque fois ».
    #[cfg(unix)]
    #[test]
    fn mode_auto_refuse() {
        let d = Directs::default();
        // Ancienne version : l'option est refusée, l'outil s'arrête sans démarrer ; Forge le relance sans elle.
        let script = r#"case "$*" in *"--permission-mode"*) echo "error: option inconnue" >&2; exit 1;; esac; echo "{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"s1\",\"permissionMode\":\"default\"}"; echo "ARGS $*"; sleep 5"#;
        let args: Vec<String> = ["-c", script, "x", "--permission-mode", "auto"]
            .map(String::from)
            .to_vec();
        ouvrir(
            &d,
            10,
            Path::new("/bin/sh"),
            &args,
            Path::new("/tmp"),
            "pop_x",
        )
        .unwrap();
        let l = attendre_ligne(&d, 10, "ARGS");
        assert_eq!(l.auto, Some(false));
        assert!(
            l.lignes.iter().any(|x| x.contains("\"refus\":true")),
            "{:?}",
            l.lignes
        );
        assert!(l.vivant);
        fermer(&d, 10);
        // Mode auto accepté sur la ligne de commande mais pas appliqué : Forge le dit, sans relancer.
        let script = r#"echo "{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"s1\",\"permissionMode\":\"default\"}"; echo "ARGS $*"; sleep 5"#;
        let args: Vec<String> = ["-c", script, "x", "--permission-mode", "auto"]
            .map(String::from)
            .to_vec();
        ouvrir(
            &d,
            11,
            Path::new("/bin/sh"),
            &args,
            Path::new("/tmp"),
            "pop_x",
        )
        .unwrap();
        let l = attendre_ligne(&d, 11, "\"refus\":true");
        assert_eq!(l.auto, Some(false));
        fermer(&d, 11);
    }

    /// #613 : les images passent avant le texte ; format, contenu, taille et nombre vérifiés.
    #[test]
    fn images() {
        let png = Image {
            media_type: "image/png".into(),
            data: b64(b"\x89PNG\r\n\x1a\nxxxx"),
        };
        let m: Value =
            serde_json::from_str(&message("regarde", std::slice::from_ref(&png)).unwrap()).unwrap();
        let c = &m["message"]["content"];
        assert_eq!(c[0]["type"], "image");
        assert_eq!(c[0]["source"]["media_type"], "image/png");
        assert_eq!(c[1]["text"], "regarde");
        // Image seule : pas de bloc texte vide.
        let m: Value =
            serde_json::from_str(&message("", std::slice::from_ref(&png)).unwrap()).unwrap();
        assert_eq!(m["message"]["content"].as_array().unwrap().len(), 1);
        assert!(message("", &[]).is_err());
        let jpeg = Image {
            media_type: "image/jpeg".into(),
            data: b64(&[0xFF, 0xD8, 0xFF, 0xE0]),
        };
        assert!(message("", &[jpeg]).is_ok());
        // Un GIF, ou un PNG annoncé qui n'en est pas un : refusé.
        let gif = Image {
            media_type: "image/gif".into(),
            data: b64(b"GIF89a"),
        };
        assert!(message("", &[gif]).unwrap_err().contains("PNG ou JPEG"));
        let faux = Image {
            media_type: "image/png".into(),
            data: b64(b"pas une image"),
        };
        assert!(message("", &[faux]).is_err());
        let mut gros = b"\x89PNG\r\n\x1a\n".to_vec();
        gros.resize(MAX_OCTETS_IMAGE + 1, 0);
        let gros = Image {
            media_type: "image/png".into(),
            data: b64(&gros),
        };
        assert!(message("", &[gros]).unwrap_err().contains("5 Mo"));
        assert!(message("", &vec![png; MAX_IMAGES + 1]).is_err());
    }

    /// #613 : réponses au format du protocole de contrôle de Claude Code.
    #[test]
    fn reponses() {
        let dem = serde_json::json!({ "subtype": "can_use_tool", "tool_name": "Write", "input": { "file_path": "a.txt" },
            "permission_suggestions": [{ "type": "setMode", "mode": "acceptEdits", "destination": "session" }] });
        let r: Value = serde_json::from_str(&reponse("r1", &dem, "oui").unwrap()).unwrap();
        assert_eq!(r["type"], "control_response");
        assert_eq!(r["response"]["request_id"], "r1");
        assert_eq!(r["response"]["response"]["behavior"], "allow");
        assert_eq!(
            r["response"]["response"]["updatedInput"]["file_path"],
            "a.txt"
        );
        assert!(r["response"]["response"]
            .get("updatedPermissions")
            .is_none());
        let r: Value = serde_json::from_str(&reponse("r1", &dem, "toujours").unwrap()).unwrap();
        assert_eq!(
            r["response"]["response"]["updatedPermissions"][0]["mode"],
            "acceptEdits"
        );
        let r: Value = serde_json::from_str(&reponse("r1", &dem, "non").unwrap()).unwrap();
        assert_eq!(r["response"]["response"]["behavior"], "deny");
        assert!(reponse("r1", &dem, "peut-être").is_err());
    }

    /// Un faux Claude Code (script shell) qui demande deux fois l'autorisation pour Write puis recopie ses réponses :
    /// l'humain répond « toujours » à la première, Forge répond tout seul à la seconde.
    #[cfg(unix)]
    #[test]
    fn autorisations() {
        let d = Directs::default();
        let script = r#"for i in 1 2; do echo "{\"type\":\"control_request\",\"request_id\":\"r$i\",\"request\":{\"subtype\":\"can_use_tool\",\"tool_name\":\"Write\",\"input\":{}}}"; read rep; echo "$rep"; done; sleep 5"#;
        ouvrir(
            &d,
            8,
            Path::new("/bin/sh"),
            &["-c".into(), script.into()],
            Path::new("/tmp"),
            "pop_x",
        )
        .unwrap();
        let attendre = |n: &str| {
            for _ in 0..100 {
                let l = lire(&d, 8, 0).unwrap().lignes;
                if l.iter().any(|x| x.contains(n)) {
                    return l;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            panic!("{n} absent : {:?}", lire(&d, 8, 0).unwrap().lignes)
        };
        attendre("\"r1\"");
        assert!(autoriser(&d, 8, "inconnue", "oui").is_err());
        autoriser(&d, 8, "r1", "toujours").unwrap();
        // La seconde demande est acceptée sans l'humain, et le faux outil a bien reçu deux réponses « allow ».
        let l = attendre("\"auto\":true");
        assert_eq!(
            l.iter()
                .filter(|x| x.contains("control_response") && x.contains("allow"))
                .count(),
            2,
            "{l:?}"
        );
        assert!(autoriser(&d, 8, "r1", "oui").is_err(), "déjà répondue");
        fermer(&d, 8);
    }

    /// Un faux outil (cat sous Unix) : ce qu'on écrit ressort, dans l'ordre, et la session s'arrête à la fermeture.
    #[cfg(unix)]
    #[test]
    fn aller_retour() {
        let d = Directs::default();
        ouvrir(
            &d,
            7,
            Path::new("/bin/cat"),
            &[],
            Path::new("/tmp"),
            "pop_x",
        )
        .unwrap();
        ecrire(&d, 7, "bonjour", &[], &[]).unwrap();
        let mut l = vec![];
        for _ in 0..50 {
            l = lire(&d, 7, 0).unwrap().lignes;
            if l.len() >= 2 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(l.iter().any(|x| x.contains("\"moi\"")), "{l:?}");
        assert!(
            l.iter()
                .any(|x| x.contains("\"user\"") && x.contains("bonjour")),
            "{l:?}"
        );
        let r = lire(&d, 7, 0).unwrap();
        assert!(r.vivant && lire(&d, 7, r.suite).unwrap().lignes.is_empty());
        assert_eq!(actifs(&d), [7]);
        // Relance : même outil, lignes gardées, de nouveau vivant.
        let avant = lire(&d, 7, 0).unwrap().lignes.len();
        relancer(&d, 7).unwrap();
        let r = lire(&d, 7, 0).unwrap();
        assert!(r.vivant && r.lignes.len() >= avant, "{:?}", r.lignes);
        fermer(&d, 7);
        assert!(lire(&d, 7, 0).is_none() && actifs(&d).is_empty());
    }
}
