//! Blender dans Forge (#351) : base des outils Texte 3D/2D (#324), Low Mesh (#325) et 3D Studio (#327).
//!
//! - Blender n'est ni inclus dans l'installateur ni modifié (licence GPL) : il est téléchargé au premier usage, après
//!   l'accord de l'utilisateur, depuis download.blender.org seulement, vérifié par l'empreinte SHA-256 publiée à côté,
//!   et décompressé dans le dossier de Forge. Version LTS fixée ci-dessous.
//! - Un script tourne isolé (Windows) : AppContainer sans aucun droit (ni réseau, ni fichiers de l'utilisateur), accès
//!   seulement à son dossier de travail temporaire ; Job Object avec mémoire maximale ; arrêt au temps maximum.
//! - Résultat : un fichier glTF (`.glb`), un aperçu PNG et le nombre de triangles.
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Version LTS fixée (5.2 LTS, support jusqu'en juillet 2028, #964) ; une nouvelle version demande une mise à jour
/// de Forge. Une installation plus ancienne (4.5) reste en place et Forge propose la mise à jour sur le même disque.
pub const VERSION: &str = "5.2.5";
const SERIE: &str = "5.2";
/// Temps maximum d'un script, par défaut.
pub const DELAI: Duration = Duration::from_secs(120);
/// Mémoire maximale de Blender (tous ses processus).
pub const MEMOIRE: u64 = 4 << 30;
/// Taille maximale d'un fichier produit rendu à POP.
const SORTIE_MAX: u64 = 50 << 20;

fn zip_nom() -> String {
    format!("blender-{VERSION}-windows-x64.zip")
}
pub fn url_zip() -> String {
    format!(
        "https://download.blender.org/release/Blender{SERIE}/{}",
        zip_nom()
    )
}
fn url_empreintes() -> String {
    format!("https://download.blender.org/release/Blender{SERIE}/blender-{VERSION}.sha256")
}

/// Dossier de Blender dans les données de POP Roblox (`crate::dossier_donnees()`, puis `blender`).
pub fn dossier() -> PathBuf {
    crate::dossier_donnees().join("blender")
}

/// Fichier qui garde le dossier d'installation choisi (#770), dans le dossier de Forge : absent = `dossier()`.
fn fichier_emplacement() -> PathBuf {
    dossier().join("emplacement.txt")
}

/// Dossier où Blender est installé : le disque choisi à l'installation (#770), sinon le dossier de Forge.
pub fn installation() -> PathBuf {
    std::fs::read_to_string(fichier_emplacement())
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(dossier)
}

fn racine_version_dans(base: &Path) -> PathBuf {
    base.join(VERSION)
}

/// Dossier d'installation sur le disque `lettre` (« D: ») : `D:\POP Roblox\blender`, ou le dossier de Forge si
/// c'est son disque (#770). None si la lettre n'en est pas une.
pub fn dossier_sur(lettre: &str) -> Option<PathBuf> {
    let l = lettre.trim().trim_end_matches(['\\', '/']);
    let mut c = l.chars();
    let (Some(x), Some(':'), None) = (c.next(), c.next(), c.next()) else {
        return None;
    };
    if !x.is_ascii_alphabetic() {
        return None;
    }
    let lettre = format!("{}:", x.to_ascii_uppercase());
    let defaut = dossier();
    if disque(&defaut).eq_ignore_ascii_case(&lettre) {
        return Some(defaut);
    }
    Some(PathBuf::from(format!("{lettre}\\POP Roblox\\blender")))
}

/// Un disque où installer Blender (#770).
#[derive(Serialize, Clone, Debug)]
pub struct Disque {
    /// « C: » ; vide hors Windows (seul le dossier de Forge est proposé).
    pub lettre: String,
    /// Dossier où Blender serait installé.
    pub dossier: String,
    /// Octets libres (None si inconnu).
    pub libre: Option<u64>,
    /// Disque de l'emplacement actuel (choix par défaut).
    pub actuel: bool,
}

/// Disques fixes du PC avec leur place libre (Windows) ; ailleurs, l'emplacement actuel seulement.
pub fn disques() -> Vec<Disque> {
    let actuel = installation();
    let lettre_actuelle = disque(&actuel);
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
        const DRIVE_FIXED: u32 = 3;
        // SAFETY: aucun argument.
        let masque = unsafe { GetLogicalDrives() };
        let mut v = Vec::new();
        for i in 0..26u32 {
            if masque & (1 << i) == 0 {
                continue;
            }
            let lettre = format!("{}:", (b'A' + i as u8) as char);
            let racine: Vec<u16> = format!("{lettre}\\").encode_utf16().chain([0]).collect();
            // SAFETY: chemin terminé par un zéro.
            if unsafe { GetDriveTypeW(racine.as_ptr()) } != DRIVE_FIXED {
                continue;
            }
            let Some(d) = (if lettre.eq_ignore_ascii_case(&lettre_actuelle) {
                Some(actuel.clone())
            } else {
                dossier_sur(&lettre)
            }) else {
                continue;
            };
            v.push(Disque {
                libre: place_libre(Path::new(&format!("{lettre}\\"))),
                actuel: lettre.eq_ignore_ascii_case(&lettre_actuelle),
                dossier: d.display().to_string(),
                lettre,
            });
        }
        if !v.is_empty() {
            return v;
        }
    }
    vec![Disque {
        libre: place_libre(&actuel),
        actuel: true,
        dossier: actuel.display().to_string(),
        lettre: if cfg!(windows) {
            lettre_actuelle
        } else {
            String::new()
        },
    }]
}

/// `blender.exe` s'il est installé (dossier complet : la décompression a fini).
pub fn executable() -> Option<PathBuf> {
    executable_dans(&racine_version_dans(&installation()), VERSION)
}

/// `blender.exe` d'une version décompressée dans `racine` : dossier `blender-<version>-windows-x64` du zip, sinon le
/// premier sous-dossier qui en contient un (nom du dossier changé par Blender).
fn executable_dans(racine: &Path, version: &str) -> Option<PathBuf> {
    if !racine.join(".complet").exists() {
        return None;
    }
    let exe = racine
        .join(format!("blender-{version}-windows-x64"))
        .join("blender.exe");
    if exe.exists() {
        return Some(exe);
    }
    std::fs::read_dir(racine)
        .ok()?
        .flatten()
        .map(|e| e.path().join("blender.exe"))
        .find(|e| e.exists())
}

/// Version plus ancienne déjà installée dans `base` (dossier `4.5.11` complet…), la plus récente d'abord : Forge
/// propose alors la mise à jour vers `VERSION` sur le même disque (#964). Elle n'est jamais effacée par Forge.
fn ancienne_dans(base: &Path) -> Option<String> {
    let num = |v: &str| -> Vec<u32> { v.split('.').map(|x| x.parse().unwrap_or(0)).collect() };
    std::fs::read_dir(base)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|v| {
            v != VERSION
                && v.chars().all(|c| c.is_ascii_digit() || c == '.')
                && v.contains('.')
                && num(v) < num(VERSION)
                && executable_dans(&base.join(v), v).is_some()
        })
        .max_by_key(|v| num(v))
}

/// Téléchargement en cours (un seul à la fois) et octets reçus.
pub static EN_COURS: AtomicBool = AtomicBool::new(false);
pub static RECU: AtomicU64 = AtomicU64::new(0);
pub static TOTAL: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize, Clone)]
pub struct Etat {
    pub installe: bool,
    pub version: &'static str,
    /// Version plus ancienne installée (« 4.5.11 ») quand `VERSION` ne l'est pas : mise à jour proposée (#964).
    pub ancienne: Option<String>,
    /// Taille du téléchargement en octets, annoncée avant tout téléchargement (0 si inconnue).
    pub taille: u64,
    /// Téléchargement en cours : octets reçus, puis `decompression`.
    pub recu: Option<u64>,
    pub decompression: bool,
    /// L'isolation n'existe que sous Windows : ailleurs, Blender n'est pas proposé (`raison` dit pourquoi).
    pub disponible: bool,
    /// Pourquoi Blender n'est pas proposé sur ce système (None sous Windows).
    pub raison: Option<&'static str>,
    /// Dossier où Blender est (ou sera, par défaut) installé (#770).
    pub dossier: String,
    /// Disques proposés pour l'installation, avec leur place libre (#770).
    pub disques: Vec<Disque>,
    /// Place à prévoir pour l'installation, en octets (#716).
    pub besoin: u64,
}

/// Taille annoncée : demandée au serveur de Blender (HEAD), sans rien télécharger.
pub async fn taille() -> u64 {
    let c = reqwest::Client::new();
    match c.head(url_zip()).send().await {
        Ok(r) if r.status().is_success() => r
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        _ => 0,
    }
}

pub static DECOMPRESSION: AtomicBool = AtomicBool::new(false);

/// Hors Windows, Blender n'est pas proposé : POP Roblox ne sait l'isoler (ni réseau, ni fichiers de l'utilisateur)
/// qu'avec un AppContainer et un Job Object de Windows. Lancé sans isolation, un script d'IA pourrait lire les fichiers
/// de l'utilisateur ou appeler Internet : on préfère ne pas le lancer.
pub const INDISPONIBLE: &str = "Blender n'est proposé que sous Windows : sous macOS et Linux, POP Roblox ne sait pas encore l'isoler (sans réseau, limité à son dossier de travail), et ne lance pas sans isolation un script écrit par une IA.";

pub async fn etat() -> Etat {
    let installe = executable().is_some();
    let en_cours = EN_COURS.load(Ordering::Relaxed);
    let t = TOTAL.load(Ordering::Relaxed);
    let taille = if installe || !cfg!(windows) {
        0
    } else if t > 0 {
        t
    } else {
        taille().await
    };
    Etat {
        installe,
        version: VERSION,
        ancienne: if installe {
            None
        } else {
            ancienne_dans(&installation())
        },
        taille,
        dossier: installation().display().to_string(),
        disques: if installe { vec![] } else { disques() },
        besoin: besoin_estime(if taille > 0 { taille } else { 420 << 20 }),
        recu: en_cours.then(|| RECU.load(Ordering::Relaxed)),
        decompression: en_cours && DECOMPRESSION.load(Ordering::Relaxed),
        disponible: cfg!(windows),
        raison: (!cfg!(windows)).then_some(INDISPONIBLE),
    }
}

/// Empreinte du zip dans le fichier publié par Blender (« <sha256>  <nom> » par ligne).
fn empreinte_publiee(fichier: &str, nom: &str) -> Option<String> {
    fichier.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let h = it.next()?;
        let n = it.next()?.trim_start_matches('*');
        (n == nom && h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| h.to_ascii_lowercase())
    })
}

/// Octets libres sur le disque qui contient `d` (None si inconnu, hors Windows).
fn place_libre(d: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let mut chemin: Vec<u16> = d.as_os_str().encode_wide().collect();
        chemin.push(0);
        let mut libre = 0u64;
        // SAFETY: chemin terminé par un zéro ; les autres pointeurs peuvent être nuls.
        let ok = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                chemin.as_ptr(),
                &mut libre,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(libre)
    }
    #[cfg(not(windows))]
    {
        let _ = d;
        None
    }
}

/// Place libre du disque de `d`, même si `d` n'existe pas encore (on remonte au premier dossier existant).
fn place_libre_proche(d: &Path) -> Option<u64> {
    d.ancestors()
        .find(|a| a.exists())
        .and_then(place_libre)
        .or_else(|| place_libre(d))
}

/// Lettre du disque pour le message (« C: »), sinon le dossier.
fn disque(d: &Path) -> String {
    match d.components().next() {
        Some(std::path::Component::Prefix(p)) => p.as_os_str().to_string_lossy().into_owned(),
        _ => d.display().to_string(),
    }
}

fn go(o: u64) -> String {
    format!("{:.1}", o as f64 / 1e9).replace('.', ",")
}

/// Refuse avec un message clair s'il manque de la place (#716) : `besoin` octets sur le disque de `d`.
fn assez_de_place(d: &Path, besoin: u64, libre: Option<u64>) -> Result<()> {
    match libre {
        Some(l) if l < besoin => bail!(
            "Il faut environ {} Go libres sur le disque {} pour installer Blender (il en reste {} Go). Libérez de la place puis réessayez.",
            go(besoin),
            disque(d),
            go(l)
        ),
        _ => Ok(()),
    }
}

/// Place à prévoir avant le téléchargement : le zip, puis sa décompression (environ 3,5 fois le zip), plus 200 Mo.
fn besoin_estime(zip: u64) -> u64 {
    zip + zip * 7 / 2 + (200 << 20)
}

/// Télécharge, vérifie et décompresse Blender. À n'appeler qu'après l'accord de l'utilisateur. `lettre` : disque
/// choisi (« D: », #770) ; None = emplacement actuel.
pub async fn installer(lettre: Option<String>) -> Result<()> {
    if !cfg!(windows) {
        bail!(INDISPONIBLE);
    }
    let d = match lettre.as_deref().filter(|l| !l.trim().is_empty()) {
        Some(l) => dossier_sur(l).ok_or_else(|| anyhow!("Disque « {l} » invalide."))?,
        None => installation(),
    };
    if EN_COURS.swap(true, Ordering::SeqCst) {
        bail!("Installation de Blender déjà en cours.");
    }
    RECU.store(0, Ordering::Relaxed);
    DECOMPRESSION.store(false, Ordering::Relaxed);
    let r = installer_vraiment(&d).await.and_then(|_| retenir(&d));
    if r.is_err() {
        // Rien de partiel ne reste après un échec (#716).
        let _ = std::fs::remove_dir_all(racine_version_dans(&d));
        let _ = std::fs::remove_file(d.join(format!("{}.part", zip_nom())));
    }
    EN_COURS.store(false, Ordering::SeqCst);
    r
}

/// Garde le dossier d'installation pour que le relais y trouve Blender (#770) ; le dossier de Forge n'a pas besoin
/// d'être noté.
fn retenir(d: &Path) -> Result<()> {
    let f = fichier_emplacement();
    if d == dossier() {
        let _ = std::fs::remove_file(&f);
        return Ok(());
    }
    std::fs::create_dir_all(dossier())?;
    std::fs::write(&f, d.display().to_string())
        .context("Emplacement de Blender impossible à enregistrer")
}

async fn installer_vraiment(d: &Path) -> Result<()> {
    let c = reqwest::Client::new();
    let publiees = c
        .get(url_empreintes())
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .context("Empreintes de Blender introuvables sur download.blender.org")?
        .text()
        .await?;
    let attendue = empreinte_publiee(&publiees, &zip_nom())
        .ok_or_else(|| anyhow!("Empreinte de {} absente du fichier publié.", zip_nom()))?;
    // Place vérifiée avant tout téléchargement (#770) : un disque trop petit est refusé tout de suite.
    let annonce = taille().await;
    assez_de_place(
        d,
        besoin_estime(if annonce > 0 { annonce } else { 420 << 20 }),
        place_libre_proche(d),
    )?;
    let d = d.to_path_buf();
    std::fs::create_dir_all(&d)
        .with_context(|| format!("Dossier {} impossible à créer", d.display()))?;
    let part = d.join(format!("{}.part", zip_nom()));
    let mut rep = c
        .get(url_zip())
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .context("Téléchargement de Blender impossible")?;
    TOTAL.store(rep.content_length().unwrap_or(0), Ordering::Relaxed);
    let zip = rep.content_length().unwrap_or(420 << 20);
    assez_de_place(&d, besoin_estime(zip), place_libre(&d))?;
    let mut f = std::fs::File::create(&part)?;
    let mut h = Sha256::new();
    let mut n = 0u64;
    while let Some(b) = rep.chunk().await.context("Téléchargement interrompu")? {
        use std::io::Write;
        f.write_all(&b)?;
        h.update(&b);
        n += b.len() as u64;
        RECU.store(n, Ordering::Relaxed);
    }
    drop(f);
    if hex::encode(h.finalize()) != attendue {
        let _ = std::fs::remove_file(&part);
        bail!("Le fichier de Blender téléchargé est incomplet ou altéré : réessayez.");
    }
    DECOMPRESSION.store(true, Ordering::Relaxed);
    let racine = racine_version_dans(&d);
    let _ = std::fs::remove_dir_all(&racine);
    let (p, r, dd) = (part.clone(), racine.clone(), d.clone());
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&p)?)?;
        // Taille exacte une fois décompressé, lue dans le zip (#716).
        let mut total = 0u64;
        for i in 0..z.len() {
            total += z.by_index_raw(i).map(|f| f.size()).unwrap_or(0);
        }
        assez_de_place(&dd, total + (100 << 20), place_libre(&dd))?;
        z.extract(&r).map_err(|e| {
            anyhow!(
                "Décompression de Blender impossible : {}",
                e.to_string()
                    .split(": ")
                    .last()
                    .unwrap_or("erreur inconnue")
            )
        })?;
        Ok(())
    })
    .await??;
    let _ = std::fs::remove_file(&part);
    #[cfg(windows)]
    isolation::autoriser_lecture(&racine)?;
    std::fs::write(racine.join(".complet"), VERSION)?;
    Ok(())
}

/// Texture d'un modèle (#972) : `T_<nom>.png`, nom simple (lettres et chiffres ASCII, `_`).
pub fn est_texture(nom: &str) -> bool {
    nom.len() <= 80
        && nom.starts_with("T_")
        && nom.ends_with(".png")
        && nom[..nom.len() - 4]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Résultat d'un script Blender.
#[derive(Serialize, Debug)]
pub struct Resultat {
    /// Fichier glTF binaire produit.
    #[serde(skip)]
    pub glb: Vec<u8>,
    /// Aperçu PNG.
    #[serde(skip)]
    pub apercu: Vec<u8>,
    pub triangles: u64,
    pub objets: u64,
    /// Ce que l'enveloppe a mesuré (#956) : dimensions en cm, triangles par maillage, matériaux, avertissements…
    #[serde(skip)]
    pub infos: serde_json::Value,
    /// Autres fichiers produits par le script (`sortie.fbx`, `sortie.png`…) et textures `T_*.png` (#972), par nom.
    #[serde(skip)]
    pub autres: Vec<(String, Vec<u8>)>,
}

/// Script ajouté autour de celui de l'IA ou de l'outil : journal dans le dossier de travail, outils `pop_materiau`,
/// et `pop_finaliser` (#956), erreur avec sa ligne, export glTF si le script n'a rien exporté,
/// mesures (triangles, dimensions en cm, matériaux, avertissements) et aperçu PNG (Cycles sur le processeur : pas
/// besoin de carte graphique) ; 4 vues si le script pose `POP_APERCU_VUES = True`. Vérifié avec Blender 5.2 (et 4.5) par
/// le test `enveloppe_avec_blender`.
pub const ENVELOPPE: &str = r#"
import bpy, os, sys, json, math, traceback
from mathutils import Vector
T = os.path.dirname(os.path.abspath(__file__))
sys.stdout = sys.stderr = open(os.path.join(T, "journal.txt"), "w", encoding="utf-8", buffering=1)
def fin(msg):
    open(os.path.join(T, "erreur.txt"), "w", encoding="utf-8").write(msg)
    sys.exit(1)
# --- Outils de POP pour les scripts (#956) : matériau simple, finition pour Roblox. ---
def pop_materiau(nom, couleur, rugosite=0.6, metal=0.0):
    """Matériau PBR simple (Principled BSDF), exporté en FBX et glTF. couleur : (r, g, b) de 0 à 1 ou '#RRGGBB'."""
    if isinstance(couleur, str):
        h = couleur.lstrip('#')
        couleur = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
        couleur = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in couleur]
    m = bpy.data.materials.get(nom) or bpy.data.materials.new(nom)
    if bpy.app.version < (5, 0):
        m.use_nodes = True  # Blender 5 : toujours en nœuds (use_nodes déprécié, retiré en 6.0)
    b = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    b.inputs["Base Color"].default_value = (*couleur[:3], 1)
    b.inputs["Roughness"].default_value = rugosite
    b.inputs["Metallic"].default_value = metal
    m.diffuse_color = (*couleur[:3], 1)
    return m
def pop_finaliser(nom, objets=None, lissage=None, uv=True):
    """Prépare pour Roblox : un seul objet (une MeshPart) `nom` (modificateurs appliqués), transformations appliquées, pivot au centre
    de la base (au sol, z = 0), arêtes vives au-delà de `lissage` degrés (None : faces plates), UV dépliées."""
    sc = bpy.context.scene
    objets = objets or [o for o in sc.objects if o.type in ("MESH", "CURVE", "FONT")]
    if not objets:
        raise ValueError("pop_finaliser : aucun objet à finaliser")
    if bpy.context.object and bpy.context.object.mode != "OBJECT":
        bpy.ops.object.mode_set(mode="OBJECT")
    bpy.ops.object.select_all(action="DESELECT")
    for o in objets:
        o.hide_set(False)
        o.select_set(True)
    bpy.context.view_layer.objects.active = objets[0]
    bpy.ops.object.convert(target="MESH")
    if len(objets) > 1:
        bpy.ops.object.join()
    o = bpy.context.view_layer.objects.active
    o.name = o.data.name = nom
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    vs = o.data.vertices
    if len(vs):
        lo = [min(v.co[i] for v in vs) for i in range(3)]
        hi = [max(v.co[i] for v in vs) for i in range(3)]
        d = Vector(((lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2, lo[2]))
        for v in vs:
            v.co -= d
    o.location = (0, 0, 0)
    for p in o.data.polygons:
        p.use_smooth = lissage is not None
    if lissage is not None:
        e = o.modifiers.new("pop_aretes", "EDGE_SPLIT")
        e.split_angle = math.radians(lissage)
        bpy.ops.object.modifier_apply(modifier=e.name)
    if uv:
        bpy.ops.object.mode_set(mode="EDIT")
        bpy.ops.mesh.select_all(action="SELECT")
        bpy.ops.uv.smart_project(angle_limit=math.radians(66), island_margin=0.02)
        bpy.ops.object.mode_set(mode="OBJECT")
    return o
TEXTURES = {"liste": None, "avert": []}
def pop_textures():
    """Textures des matériaux exportés (#972) : chaque image d'un nœud Image Texture (cuite, peinte ou chargée) est
    enregistrée en T_<nom>.png dans TRAVAIL, à côté du FBX (4096 px au plus ; puissance de deux conseillée), et le
    matériau y renvoie : le FBX exporté ensuite cite T_<nom>.png, le glTF l'embarque. Appelé par l'export FBX de POP."""
    if TEXTURES["liste"] is not None:
        return TEXTURES["liste"]
    liste, avert, vues, noms = [], TEXTURES["avert"], set(), set()
    objs = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    mats = {s.material for o in objs for s in o.material_slots if s.material and s.material.node_tree}
    for m in sorted(mats, key=lambda m: m.name):
        for n in m.node_tree.nodes:
            im = n.image if n.type == "TEX_IMAGE" else None
            if im is None or im.name in vues:
                continue
            vues.add(im.name)
            base = os.path.splitext(im.name)[0] if im.name.lower().endswith((".png", ".jpg", ".jpeg", ".tga", ".exr", ".tif", ".tiff", ".bmp")) else im.name
            base = "".join(c if c.isascii() and c.isalnum() else "_" for c in base).strip("_")
            base = base[2:] if base.upper().startswith("T_") else base
            nom, i = "T_" + (base[:50] or "Texture"), 1
            while nom.lower() in noms:
                i += 1
                nom = "T_%s_%d" % (base[:46] or "Texture", i)
            w, h = im.size
            if not w or not h:
                avert.append("Texture %s (matériau %s) vide ou introuvable : elle n'est pas exportée." % (im.name, m.name))
                continue
            if max(w, h) > 4096:
                f = 4096 / max(w, h)
                im.scale(max(1, round(w * f)), max(1, round(h * f)))
                avert.append("Texture %s réduite de %d × %d à %d × %d (4096 px au plus dans Roblox)." % (nom, w, h, im.size[0], im.size[1]))
                w, h = im.size
            if w & (w - 1) or h & (h - 1):
                avert.append("Texture %s : %d × %d n'est pas une puissance de deux (512, 1024, 2048…) , conseillée pour Roblox." % (nom, w, h))
            chemin = os.path.join(T, nom + ".png")
            im.filepath_raw = chemin
            im.file_format = "PNG"
            im.save()
            if im.packed_file:
                im.unpack(method="REMOVE")
            im.filepath = chemin
            noms.add(nom.lower())
            liste.append({"fichier": nom + ".png", "taille": [w, h], "materiau": m.name})
    TEXTURES["liste"] = liste
    return liste
G = {"__name__": "__main__", "TRAVAIL": T, "pop_materiau": pop_materiau, "pop_finaliser": pop_finaliser, "pop_textures": pop_textures}
def erreur_claire(e, src):
    """Erreur du script avec sa ligne (#956) : « script.py, ligne N : code », l'erreur, puis la fin de la pile."""
    n = e.lineno if isinstance(e, SyntaxError) and e.filename == "script.py" else None
    for f in traceback.extract_tb(e.__traceback__):
        if f.filename == "script.py":
            n = f.lineno
    lignes = src.splitlines()
    tete = "script.py, ligne %d : %s\n" % (n, lignes[n - 1].strip()) if n and 0 < n <= len(lignes) else ""
    pile = "".join(traceback.format_exception(type(e), e, e.__traceback__, limit=-3)).strip()
    return tete + traceback.format_exception_only(type(e), e)[-1].strip() + "\n\nFin de la pile :\n" + pile
# Scène vide : sans le cube, la caméra et la lampe de la scène par défaut.
bpy.ops.wm.read_factory_settings(use_empty=True)
src = ""
try:
    src = open(os.path.join(T, "script.py"), encoding="utf-8").read()
    exec(compile(src, "script.py", "exec"), G)
except SystemExit:
    raise
except BaseException as e:
    fin(erreur_claire(e, src))
if bpy.context.object and bpy.context.object.mode != "OBJECT":
    bpy.ops.object.mode_set(mode="OBJECT")
sc = bpy.context.scene
tous = [o for o in sc.objects if o.type == "MESH"]
objets = tous
if not objets:
    fin("Le script n'a créé aucun objet 3D.")
dg = bpy.context.evaluated_depsgraph_get()
cm = lambda v: [round(x * 100, 1) for x in v]
tri = 0
pts = []
details = []
avert = []
for o in objets:
    e = o.evaluated_get(dg)
    m = e.to_mesh()
    m.calc_loop_triangles()
    ws = [e.matrix_world @ v.co for v in m.vertices]
    pts += ws
    t = len(m.loop_triangles)
    tri += t
    mats = sorted({s.material.name for s in o.material_slots if s.material})
    ngons = sum(1 for p in m.polygons if len(p.vertices) > 4)
    dims = [max(v[i] for v in ws) - min(v[i] for v in ws) for i in range(3)] if ws else [0, 0, 0]
    uv = len(m.uv_layers) > 0
    details.append({"nom": o.name, "triangles": t, "dimensions_cm": cm(dims), "materiaux": mats, "uv": uv, "ngons": ngons})
    e.to_mesh_clear()
    if o.hide_get() or o.hide_render or o.hide_viewport:
        avert.append("%s est caché : il est quand même exporté. Supprimez-le s'il ne sert pas." % o.name)
    if any(abs(s - 1) > 1e-4 for s in o.scale) or any(abs(r) > 1e-4 for r in o.rotation_euler):
        avert.append("%s : rotation ou échelle non appliquée (pop_finaliser ou transform_apply)." % o.name)
    if not mats:
        avert.append("%s n'a aucun matériau." % o.name)
    if not uv:
        avert.append("%s n'a pas d'UV (pop_finaliser les déplie)." % o.name)
    if ngons:
        avert.append("%s : %d n-gones (faces de plus de 4 côtés), à éviter." % (o.name, ngons))
if not pts:
    fin("Le script n'a créé que des objets vides (sans sommet).")
lo = Vector((min(p.x for p in pts), min(p.y for p in pts), min(p.z for p in pts)))
hi = Vector((max(p.x for p in pts), max(p.y for p in pts), max(p.z for p in pts)))
if len(objets) > 1:
    avert.append("%d objets : Roblox fera une MeshPart par objet dans un Model. Joignez-les (pop_finaliser) sauf s'ils doivent bouger à part." % len(objets))
if abs(lo.z) > 0.01 or abs(lo.x + hi.x) > 0.02 or abs(lo.y + hi.y) > 0.02:
    avert.append("Pivot : l'objet doit être posé au sol (z min = 0) et centré sur l'origine en X et Y.")
if len(objets) == 1 and objets[0].location.length > 0.001:
    avert.append("L'origine de l'objet n'est pas en (0, 0, 0) : elle sert de pivot dans Roblox.")
infos = {"triangles": tri, "objets": len(objets), "dimensions_cm": cm(hi - lo), "min_cm": cm(lo), "max_cm": cm(hi),
         "materiaux": sorted({x for d in details for x in d["materiaux"]}),
         "maillages": [{"nom": d["nom"], "triangles": d["triangles"]} for d in details],
         "details": details[:20], "avertissements": avert[:20]}
# Textures (#972) : déjà enregistrées par l'export FBX de POP, sinon maintenant (glTF et création).
infos["textures"] = pop_textures()
infos["avertissements"] = (avert + TEXTURES["avert"])[:20]
sortie = os.path.join(T, "sortie.glb")
if not os.path.exists(sortie):
    bpy.ops.export_scene.gltf(filepath=sortie, export_format="GLB")
c = (lo + hi) / 2
r = max((hi - lo).length / 2, 0.01)
cam = bpy.data.objects.new("pop_camera", bpy.data.cameras.new("pop_camera"))
sc.collection.objects.link(cam)
sc.camera = cam
sol = bpy.data.objects.new("pop_soleil", bpy.data.lights.new("pop_soleil", "SUN"))
sol.data.energy = 3
sol.rotation_euler = (math.radians(50), 0, math.radians(30))
sc.collection.objects.link(sol)
if sc.world is None:
    sc.world = bpy.data.worlds.new("pop_monde")
    # Blender 5 : un nouveau monde a ses nœuds (fond à 0,05) et ignore world.color ; même gris qu'en 4.5.
    for n in (sc.world.node_tree.nodes if sc.world.node_tree else []):
        if n.type == "BACKGROUND":
            n.inputs["Color"].default_value = (0.35, 0.35, 0.35, 1)
sc.world.color = (0.35, 0.35, 0.35)
sc.render.engine = "CYCLES"
sc.cycles.device = "CPU"
sc.render.resolution_percentage = 100
sc.render.film_transparent = True
sc.render.image_settings.file_format = "PNG"
def vue(chemin, d, ortho, taille, c=c, r=r):
    """Rend une vue : caméra du côté de la direction d, cadrée sur la sphère (c, r)."""
    d = Vector(d).normalized()
    cam.location = c + d * r * 4
    cam.rotation_euler = (-d).to_track_quat("-Z", "Y" if abs(d.z) < 0.99 else "X").to_euler()
    cam.data.type = "ORTHO" if ortho else "PERSP"
    cam.data.ortho_scale = r * 2.2
    cam.data.angle = math.radians(40)
    cam.data.clip_end = r * 100
    if not ortho:
        cam.location = c + d * r / math.sin(math.radians(20)) * 1.15
    sc.render.resolution_x = sc.render.resolution_y = taille
    sc.render.filepath = chemin
    bpy.ops.render.render(write_still=True)
if G.get("POP_APERCU_VUES") is True:
    # Planche de 4 vues (#956) : 3/4 en haut à gauche, face (depuis -Y) en haut à droite, côté (depuis +X) en bas à
    # gauche, dessus en bas à droite ; face, côté et dessus en vue orthographique (proportions exactes).
    import numpy as np
    sc.cycles.samples = 8
    n = 384
    vues = [((1.0, -1.2, 0.8), False), ((0, -1, 0), True), ((1, 0, 0), True), ((0, 0, 1), True)]
    planche = np.zeros((2 * n, 2 * n, 4), dtype=np.float32)
    # Repère d'échelle dans la vue de face : un avatar Roblox d'environ 5,5 studs (154 cm), gris, à droite de l'objet.
    bpy.ops.mesh.primitive_cylinder_add(vertices=12, radius=0.25, depth=1.54, location=(hi.x + 0.45, c.y, 0.77))
    joueur = bpy.context.object
    joueur.name = "pop_avatar_154cm"
    joueur.data.materials.append(pop_materiau("pop_gris", (0.5, 0.5, 0.5)))
    jl, jh = Vector((lo.x, lo.y, min(lo.z, 0))), Vector((hi.x + 0.7, hi.y, max(hi.z, 1.54)))
    for i, (d, ortho) in enumerate(vues):
        f = os.path.join(T, "vue%d.png" % i)
        joueur.hide_render = i != 1
        if i == 1:
            vue(f, d, ortho, n, (jl + jh) / 2, max((jh - jl).length / 2, 0.01))
        else:
            vue(f, d, ortho, n)
        im = bpy.data.images.load(f)
        px = np.array(im.pixels[:], dtype=np.float32).reshape(n, n, 4)
        bpy.data.images.remove(im)
        ligne, col = 1 - i // 2, i % 2
        planche[ligne * n:(ligne + 1) * n, col * n:(col + 1) * n] = px
        os.remove(f)
    planche[n - 1:n + 1, :, :] = (0.5, 0.5, 0.5, 1)
    planche[:, n - 1:n + 1, :] = (0.5, 0.5, 0.5, 1)
    im = bpy.data.images.new("pop_planche", 2 * n, 2 * n, alpha=True)
    im.pixels = planche.ravel()
    im.filepath_raw = os.path.join(T, "apercu.png")
    im.file_format = "PNG"
    im.save()
    infos["apercu"] = "4 vues : 3/4 (haut gauche), face depuis -Y (haut droite), côté depuis +X (bas gauche), dessus (bas droite)"
else:
    sc.cycles.samples = 16
    vue(os.path.join(T, "apercu.png"), (1.0, -1.2, 0.8), False, 512)
json.dump(infos, open(os.path.join(T, "infos.json"), "w"), ensure_ascii=False)
"#;

/// Message clair pour une erreur du script (accès refusé par l'isolation, réseau…).
pub fn expliquer(erreur: &str) -> String {
    let e = erreur.to_lowercase();
    let dernier = erreur.trim().lines().last().unwrap_or("").trim();
    if e.contains("10013")
        || e.contains("socket")
        || e.contains("urlopen")
        || e.contains("getaddrinfo")
        || e.contains("11001")
    {
        format!("Accès réseau interdit : un script Blender lancé par Forge ne peut pas se connecter à Internet. ({dernier})")
    } else if e.contains("permissionerror")
        || e.contains("access is denied")
        || e.contains("accès refusé")
        || e.contains("winerror 5")
    {
        format!("Accès refusé : un script Blender lancé par Forge ne peut lire et écrire que dans son dossier de travail. ({dernier})")
    } else {
        format!("Le script Blender a échoué : {}", erreur.trim())
    }
}

/// Message quand Blender n'est pas installé : ce qu'il faut cliquer, exactement.
pub const PAS_INSTALLE: &str =
    "Blender n'est pas installé : POP Roblox → Outils → Blender, « Installer Blender ».";

/// Pourquoi Blender ne peut pas lancer de script maintenant (None : il est prêt). L'installation n'est jamais lancée
/// d'ici : elle télécharge environ 400 Mo et attend l'accord de l'utilisateur (bouton « Installer Blender »).
pub fn manque() -> Option<String> {
    if executable().is_some() {
        return None;
    }
    if EN_COURS.load(Ordering::Relaxed) {
        let (r, t) = (RECU.load(Ordering::Relaxed), TOTAL.load(Ordering::Relaxed));
        let avance = if t > 0 {
            format!(" ({} %)", r * 100 / t)
        } else {
            String::new()
        };
        return Some(format!(
            "Blender est en cours d'installation dans POP Roblox{avance} : réessayez dans quelques minutes."
        ));
    }
    if !cfg!(windows) {
        return Some(INDISPONIBLE.into());
    }
    Some(match ancienne_dans(&installation()) {
        Some(a) => format!(
            "Blender {a} est trop ancien : POP Roblox → Outils → Blender, « Mettre à jour Blender » (Blender {VERSION} LTS)."
        ),
        None => PAS_INSTALLE.into(),
    })
}

/// État de Blender sans appel réseau (pour `studio_status` et avant `blender_build`).
pub fn etat_local() -> serde_json::Value {
    let installe = executable().is_some();
    serde_json::json!({
        "installe": installe,
        "version": if installe { Some(VERSION) } else { None },
        "version_attendue": VERSION,
        "ancienne": if installe { None } else { ancienne_dans(&installation()) },
        "disponible": cfg!(windows),
        "installation_en_cours": EN_COURS.load(Ordering::Relaxed),
        "message": manque(),
    })
}

/// Lance un script Blender isolé, avec des fichiers d'entrée copiés dans son dossier de travail.
pub async fn lancer(
    script: &str,
    entrees: Vec<(String, Vec<u8>)>,
    delai: Duration,
) -> Result<Resultat> {
    if let Some(m) = manque() {
        bail!(m);
    }
    let exe = executable().ok_or_else(|| anyhow!(PAS_INSTALLE))?;
    let travail =
        dossier()
            .join("travail")
            .join(format!("{}-{}", std::process::id(), rand::random::<u32>()));
    std::fs::create_dir_all(&travail)?;
    let r = lancer_dans(&exe, &travail, script, entrees, delai).await;
    let _ = std::fs::remove_dir_all(&travail);
    r
}

async fn lancer_dans(
    exe: &Path,
    travail: &Path,
    script: &str,
    entrees: Vec<(String, Vec<u8>)>,
    delai: Duration,
) -> Result<Resultat> {
    for (nom, data) in entrees {
        // Nom simple seulement : pas de chemin.
        let nom: String = nom
            .chars()
            .filter(|c| c.is_alphanumeric() || "._- ".contains(*c))
            .collect();
        if nom.is_empty() || nom.starts_with('.') || nom == "script.py" || nom == "pop_lancer.py" {
            bail!("Nom de fichier d'entrée refusé.");
        }
        std::fs::write(travail.join(nom), data)?;
    }
    std::fs::write(travail.join("script.py"), script)?;
    std::fs::write(travail.join("pop_lancer.py"), ENVELOPPE)?;
    std::fs::create_dir_all(travail.join("utilisateur"))?;
    let args: Vec<String> = vec![
        "--background".into(),
        "--factory-startup".into(),
        "--python-exit-code".into(),
        "1".into(),
        "--python".into(),
        travail.join("pop_lancer.py").to_string_lossy().into_owned(),
    ];
    let (e, t) = (exe.to_path_buf(), travail.to_path_buf());
    let fin = tokio::task::spawn_blocking(move || executer(&e, &args, &t, delai)).await??;
    let lire = |n: &str| std::fs::read_to_string(travail.join(n)).unwrap_or_default();
    match fin {
        Fin::Delai => bail!(
            "Le script Blender a dépassé {} s : il a été arrêté.",
            delai.as_secs()
        ),
        Fin::Code(0) => {}
        Fin::Code(_) => {
            let err = lire("erreur.txt");
            let journal = lire("journal.txt");
            let texte = if err.trim().is_empty() {
                journal
                    .lines()
                    .rev()
                    .take(6)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                err
            };
            if texte.trim().is_empty() {
                bail!("Blender s'est arrêté sans message (mémoire maximale atteinte, ou isolation refusée par Windows).");
            }
            bail!("{}", expliquer(&texte));
        }
    }
    let glb = travail.join("sortie.glb");
    let m = std::fs::metadata(&glb).context("Blender n'a produit aucun fichier glTF.")?;
    if m.len() > SORTIE_MAX {
        bail!(
            "Le modèle produit est trop gros ({} Mo, 50 Mo au plus).",
            m.len() >> 20
        );
    }
    let infos: serde_json::Value = serde_json::from_str(&lire("infos.json")).unwrap_or_default();
    Ok(Resultat {
        autres: fichiers_produits(travail)?,
        glb: std::fs::read(&glb)?,
        apercu: std::fs::read(travail.join("apercu.png")).unwrap_or_default(),
        triangles: infos["triangles"].as_u64().unwrap_or(0),
        objets: infos["objets"].as_u64().unwrap_or(0),
        infos,
    })
}

/// Fichiers produits par le script, à part le glTF : `sortie.*` et textures `T_*.png` (#972).
fn fichiers_produits(travail: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut autres = vec![];
    for e in std::fs::read_dir(travail)?.flatten() {
        let nom = e.file_name().to_string_lossy().into_owned();
        // Textures des matériaux (#972) : T_<nom>.png, à côté du FBX.
        if (nom.starts_with("sortie.") && nom != "sortie.glb" || est_texture(&nom))
            && e.metadata().map(|m| m.len() <= SORTIE_MAX).unwrap_or(false)
        {
            autres.push((nom, std::fs::read(e.path())?));
        }
    }
    Ok(autres)
}

#[derive(Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Fin {
    Code(u32),
    Delai,
}

#[cfg(not(windows))]
fn executer(_exe: &Path, _args: &[String], _travail: &Path, _delai: Duration) -> Result<Fin> {
    bail!(INDISPONIBLE)
}

#[cfg(windows)]
fn executer(exe: &Path, args: &[String], travail: &Path, delai: Duration) -> Result<Fin> {
    // Le dossier d'installation choisi (D:\POP Roblox\blender, #770) se lit aussi, sans héritage (#802).
    isolation::autoriser_dossier(&installation())?;
    isolation::autoriser_travail(travail)?;
    isolation::lancer(exe, args, travail, delai)
}

/// Variables d'environnement du processus isolé (#802). Windows a besoin de ses variables système pour créer un
/// processus dans un AppContainer (il y redirige LOCALAPPDATA, USERPROFILE, TEMP…) : sans elles, CreateProcessW
/// échoue avec ERROR_ENVVAR_NOT_FOUND (os error 203). On les reprend de Forge (valeurs par défaut sinon), sans le
/// reste de son environnement (PATH de l'utilisateur, jetons…), puis on place temporaires et préférences de Blender
/// dans le dossier de travail. `lire` lit une variable de Forge.
#[cfg_attr(not(windows), allow(dead_code))]
fn variables_isolees(
    travail: &str,
    lire: impl Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let lire = |k: &str| lire(k).filter(|v| !v.is_empty() && !v.contains('\0'));
    let racine = lire("SystemRoot")
        .or_else(|| lire("windir"))
        .unwrap_or_else(|| "C:\\Windows".into());
    let lecteur = lire("SystemDrive").unwrap_or_else(|| racine.chars().take(2).collect());
    let profil = lire("USERPROFILE")
        .or_else(|| Some(format!("{}{}", lire("HOMEDRIVE")?, lire("HOMEPATH")?)))
        .unwrap_or_else(|| format!("{lecteur}\\Users\\Default"));
    let local = lire("LOCALAPPDATA").unwrap_or_else(|| format!("{profil}\\AppData\\Local"));
    let itinerant = lire("APPDATA").unwrap_or_else(|| format!("{profil}\\AppData\\Roaming"));
    let mut v: Vec<(String, String)> = vec![
        ("SystemRoot".into(), racine.clone()),
        ("windir".into(), racine.clone()),
        ("SystemDrive".into(), lecteur),
        (
            "ComSpec".into(),
            lire("ComSpec").unwrap_or_else(|| format!("{racine}\\system32\\cmd.exe")),
        ),
        (
            "PATHEXT".into(),
            lire("PATHEXT").unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".into()),
        ),
        (
            "Path".into(),
            format!("{racine}\\system32;{racine};{racine}\\System32\\Wbem"),
        ),
        ("USERPROFILE".into(), profil),
        ("LOCALAPPDATA".into(), local),
        ("APPDATA".into(), itinerant),
        (
            "NUMBER_OF_PROCESSORS".into(),
            lire("NUMBER_OF_PROCESSORS").unwrap_or_else(|| "4".into()),
        ),
    ];
    for k in [
        "ALLUSERSPROFILE",
        "ProgramData",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "CommonProgramFiles",
        "CommonProgramFiles(x86)",
        "CommonProgramW6432",
        "PUBLIC",
        "HOMEDRIVE",
        "HOMEPATH",
        "USERNAME",
        "USERDOMAIN",
        "COMPUTERNAME",
        "OS",
        "PROCESSOR_ARCHITECTURE",
        "PROCESSOR_IDENTIFIER",
        "PROCESSOR_LEVEL",
        "PROCESSOR_REVISION",
    ] {
        if let Some(x) = lire(k) {
            v.push((k.into(), x));
        }
    }
    v.extend([
        ("TEMP".into(), travail.to_string()),
        ("TMP".into(), travail.to_string()),
        (
            "BLENDER_USER_RESOURCES".into(),
            format!("{travail}\\utilisateur"),
        ),
        (
            "BLENDER_USER_CONFIG".into(),
            format!("{travail}\\utilisateur\\config"),
        ),
        (
            "BLENDER_USER_SCRIPTS".into(),
            format!("{travail}\\utilisateur\\scripts"),
        ),
        ("PYTHONNOUSERSITE".into(), "1".into()),
    ]);
    // Trié sans tenir compte de la casse, comme Windows l'attend d'un bloc d'environnement.
    v.sort_by_key(|(k, _)| k.to_uppercase());
    v
}

/// Bloc d'environnement pour CreateProcessW avec CREATE_UNICODE_ENVIRONMENT : « clé=valeur » en UTF-16, chacun
/// terminé par un zéro, et un zéro de plus à la fin (#802).
#[cfg_attr(not(windows), allow(dead_code))]
fn bloc_environnement(vars: &[(String, String)]) -> Vec<u16> {
    let mut b: Vec<u16> = Vec::new();
    for (k, v) in vars {
        b.extend(format!("{k}={v}").encode_utf16());
        b.push(0);
    }
    if b.is_empty() {
        b.push(0);
    }
    b.push(0);
    b
}

/// Isolation Windows : AppContainer sans capacité (pas de réseau, pas de fichiers de l'utilisateur) et Job Object.
#[cfg(windows)]
mod isolation {
    use super::Fin;
    use anyhow::{bail, Result};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::Isolation::*;
    use windows_sys::Win32::Security::*;
    use windows_sys::Win32::System::JobObjects::*;
    use windows_sys::Win32::System::Threading::*;

    const NOM: &str = "POP.Forge.Blender";

    fn large(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// SID de l'AppContainer de Forge (créé au premier usage).
    struct Sid(PSID);
    impl Drop for Sid {
        fn drop(&mut self) {
            unsafe { FreeSid(self.0) };
        }
    }

    fn sid() -> Result<Sid> {
        let nom = large(NOM);
        let affiche = large("POP Roblox · Blender");
        let mut s: PSID = std::ptr::null_mut();
        let hr = unsafe {
            CreateAppContainerProfile(
                nom.as_ptr(),
                affiche.as_ptr(),
                affiche.as_ptr(),
                std::ptr::null(),
                0,
                &mut s,
            )
        };
        if hr < 0 {
            let hr2 = unsafe { DeriveAppContainerSidFromAppContainerName(nom.as_ptr(), &mut s) };
            if hr2 < 0 {
                bail!("Isolation de Blender impossible (AppContainer, code {hr:#x}).");
            }
        }
        Ok(Sid(s))
    }

    fn sid_texte(s: &Sid) -> Result<String> {
        let mut p: *mut u16 = std::ptr::null_mut();
        if unsafe { ConvertSidToStringSidW(s.0, &mut p) } == 0 {
            bail!("Isolation de Blender impossible (SID).");
        }
        let mut n = 0;
        while unsafe { *p.add(n) } != 0 {
            n += 1;
        }
        let t = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
        unsafe { LocalFree(p as _) };
        Ok(t)
    }

    /// Droits du conteneur sur un dossier (et tout ce qu'il contient), par icacls.
    fn accorder(dossier: &Path, droits: &str) -> Result<()> {
        let s = sid_texte(&sid()?)?;
        let o = std::process::Command::new("icacls")
            .arg(dossier)
            .arg("/grant")
            .arg(format!("*{s}:(OI)(CI){droits}"))
            .arg("/T")
            .arg("/Q")
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output()?;
        if !o.status.success() {
            bail!(
                "Isolation de Blender impossible (droits sur {}) : {}",
                dossier.display(),
                String::from_utf8_lossy(&o.stderr).trim()
            );
        }
        Ok(())
    }

    /// Lecture du dossier lui-même, sans héritage ni récursion (rapide) : dossier d'installation choisi (#802).
    pub fn autoriser_dossier(dossier: &Path) -> Result<()> {
        let s = sid_texte(&sid()?)?;
        let o = std::process::Command::new("icacls")
            .arg(dossier)
            .arg("/grant")
            .arg(format!("*{s}:(RX)"))
            .arg("/Q")
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output()?;
        if !o.status.success() {
            bail!(
                "Isolation de Blender impossible (droits sur {}) : {}",
                dossier.display(),
                String::from_utf8_lossy(&o.stderr).trim()
            );
        }
        Ok(())
    }

    /// Lecture et exécution de Blender par le conteneur (une fois, après la décompression).
    pub fn autoriser_lecture(racine: &Path) -> Result<()> {
        accorder(racine, "(RX)")
    }

    /// Lecture et écriture du dossier de travail, et de lui seul.
    pub fn autoriser_travail(travail: &Path) -> Result<()> {
        accorder(travail, "(M)")
    }

    struct H(HANDLE);
    impl Drop for H {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    pub fn lancer(exe: &Path, args: &[String], travail: &Path, delai: Duration) -> Result<Fin> {
        let s = sid()?;
        let mut caps = SECURITY_CAPABILITIES {
            AppContainerSid: s.0,
            Capabilities: std::ptr::null_mut(),
            CapabilityCount: 0,
            Reserved: 0,
        };
        // Liste d'attributs : les capacités de sécurité (aucune) de l'AppContainer.
        let mut taille: usize = 0;
        unsafe { InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut taille) };
        let mut tampon = vec![0u8; taille];
        let liste = tampon.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        if unsafe { InitializeProcThreadAttributeList(liste, 1, 0, &mut taille) } == 0 {
            bail!("Isolation de Blender impossible (attributs).");
        }
        let ok = unsafe {
            UpdateProcThreadAttribute(
                liste,
                0,
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                &mut caps as *mut _ as *const _,
                std::mem::size_of::<SECURITY_CAPABILITIES>(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if ok == 0 {
            unsafe { DeleteProcThreadAttributeList(liste) };
            bail!("Isolation de Blender impossible (capacités).");
        }
        let mut si: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
        si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        si.lpAttributeList = liste;
        // Ligne de commande : chaque argument entre guillemets.
        let mut ligne = format!("\"{}\"", exe.display());
        for a in args {
            ligne.push_str(&format!(" \"{}\"", a.replace('"', "")));
        }
        let mut ligne = large(&ligne);
        // Environnement réduit (#802) : variables système de Windows, temporaires et préférences de Blender dans le
        // dossier de travail.
        let env = super::bloc_environnement(&super::variables_isolees(
            &travail.display().to_string(),
            |k| std::env::var(k).ok(),
        ));
        let dossier: Vec<u16> = travail.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            CreateProcessW(
                std::ptr::null(),
                ligne.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT
                    | CREATE_SUSPENDED
                    | CREATE_UNICODE_ENVIRONMENT
                    | 0x0800_0000,
                env.as_ptr() as *const _,
                dossier.as_ptr(),
                &si.StartupInfo,
                &mut pi,
            )
        };
        // Erreur lue tout de suite, avant tout autre appel à Windows (#802).
        let e = std::io::Error::last_os_error();
        unsafe { DeleteProcThreadAttributeList(liste) };
        if ok == 0 {
            bail!("Blender n'a pas pu démarrer dans son isolation : {e}");
        }
        let (processus, fil) = (H(pi.hProcess), H(pi.hThread));
        // Job Object : mémoire maximale, et tout s'arrête si Forge ferme le job.
        let job = H(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) });
        if job.0.is_null() {
            unsafe { TerminateProcess(processus.0, 1) };
            bail!("Isolation de Blender impossible (job).");
        }
        let mut lim: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        lim.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_JOB_MEMORY
            | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        lim.JobMemoryLimit = super::MEMOIRE as usize;
        let ok = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                &lim as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } != 0
            && unsafe { AssignProcessToJobObject(job.0, processus.0) } != 0;
        if !ok {
            unsafe { TerminateProcess(processus.0, 1) };
            bail!("Isolation de Blender impossible (limites).");
        }
        unsafe { ResumeThread(fil.0) };
        let ms = delai.as_millis().min(u32::MAX as u128 - 1) as u32;
        if unsafe { WaitForSingleObject(processus.0, ms) } == WAIT_TIMEOUT {
            unsafe { TerminateJobObject(job.0, 1) };
            unsafe { WaitForSingleObject(processus.0, 5000) };
            return Ok(Fin::Delai);
        }
        let mut code = 0u32;
        unsafe { GetExitCodeProcess(processus.0, &mut code) };
        Ok(Fin::Code(code))
    }
}

#[cfg(test)]
mod place {
    use super::*;

    #[test]
    fn place_verifiee() {
        let d = Path::new("C:/Users/kl/AppData/Local/POP Roblox/blender");
        assert!(besoin_estime(400 << 20) > 1_800_000_000);
        assert!(assez_de_place(d, 2_000_000_000, Some(3_000_000_000)).is_ok());
        assert!(
            assez_de_place(d, 2_000_000_000, None).is_ok(),
            "place inconnue : on essaie"
        );
        let e = assez_de_place(d, 2_000_000_000, Some(500_000_000))
            .unwrap_err()
            .to_string();
        assert!(e.contains("2,0 Go") && e.contains("0,5 Go"), "{e}");
    }
    #[test]
    fn chemin_d_installation() {
        // Un autre disque : `<disque>:\POP Roblox\blender` (#770).
        assert_eq!(
            dossier_sur("d:").unwrap(),
            PathBuf::from("D:\\POP Roblox\\blender")
        );
        assert_eq!(
            dossier_sur("E:\\").unwrap(),
            PathBuf::from("E:\\POP Roblox\\blender")
        );
        for faux in ["", "D", "DD:", "1:", "C:\\Windows", "../x"] {
            assert!(dossier_sur(faux).is_none(), "{faux}");
        }
        // Sans choix enregistré, Blender est cherché dans le dossier de Forge.
        if !fichier_emplacement().exists() {
            assert_eq!(installation(), dossier());
        }
        let v = disques();
        assert!(!v.is_empty() && v.iter().filter(|d| d.actuel).count() == 1);
        assert!(v.iter().all(|d| !d.dossier.is_empty()));
    }

    #[test]
    fn environnement_isole() {
        // Forge sans aucune variable : les indispensables ont une valeur par défaut (#802).
        let v = variables_isolees("D:\\t", |_| None);
        let get = |k: &str| v.iter().find(|(c, _)| c == k).map(|(_, x)| x.clone());
        for k in [
            "SystemRoot",
            "windir",
            "SystemDrive",
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "ComSpec",
            "Path",
        ] {
            assert!(get(k).is_some_and(|x| !x.is_empty()), "{k}");
        }
        assert_eq!(get("TEMP").as_deref(), Some("D:\\t"));
        assert_eq!(get("SystemDrive").as_deref(), Some("C:"));
        // Avec Forge : valeurs reprises, secrets et PATH de l'utilisateur non transmis.
        let v = variables_isolees("C:\\t", |k| match k {
            "SystemRoot" => Some("E:\\Win".into()),
            "LOCALAPPDATA" => Some("E:\\L".into()),
            "Path" | "PATH" => Some("C:\\outils".into()),
            "GITHUB_TOKEN" => Some("secret".into()),
            "TEMP" => Some("C:\\autre".into()),
            _ => None,
        });
        let get = |k: &str| v.iter().find(|(c, _)| c == k).map(|(_, x)| x.clone());
        assert_eq!(get("LOCALAPPDATA").as_deref(), Some("E:\\L"));
        assert_eq!(get("TEMP").as_deref(), Some("C:\\t"));
        assert!(get("Path").unwrap().starts_with("E:\\Win\\system32"));
        assert!(v
            .iter()
            .all(|(k, x)| k != "GITHUB_TOKEN" && !x.contains("outils")));
        // Une seule fois chaque clé, triées sans la casse.
        let cles: Vec<String> = v.iter().map(|(k, _)| k.to_uppercase()).collect();
        let mut triees = cles.clone();
        triees.sort();
        triees.dedup();
        assert_eq!(cles, triees);
        // Bloc UTF-16 : chaque paire terminée par un zéro, deux zéros à la fin, aucun zéro double avant.
        let b = bloc_environnement(&v);
        assert_eq!(&b[b.len() - 2..], &[0, 0]);
        assert!(!b[..b.len() - 1].windows(2).any(|w| w == [0, 0]));
        assert_eq!(b.iter().filter(|&&c| c == 0).count(), v.len() + 1);
        assert_eq!(bloc_environnement(&[]), vec![0, 0]);
    }

    /// #964 : une installation 4.5 complète est vue comme ancienne (mise à jour proposée) ; une version incomplète,
    /// plus récente ou la version actuelle ne le sont pas.
    #[test]
    fn ancienne_version_reperee() {
        let b = std::env::temp_dir().join(format!("pop964-{}", rand::random::<u32>()));
        let poser = |v: &str, complet: bool, dossier: &str| {
            let r = b.join(v).join(dossier);
            std::fs::create_dir_all(&r).unwrap();
            std::fs::write(r.join("blender.exe"), "").unwrap();
            if complet {
                std::fs::write(b.join(v).join(".complet"), v).unwrap();
            }
        };
        assert_eq!(ancienne_dans(&b), None);
        poser("4.2.3", false, "blender-4.2.3-windows-x64");
        assert_eq!(ancienne_dans(&b), None, "décompression pas finie");
        poser("4.5.11", true, "blender-4.5.11-windows-x64");
        poser("4.2.9", true, "autre-nom");
        poser("6.0.0", true, "blender-6.0.0-windows-x64");
        poser(VERSION, true, &format!("blender-{VERSION}-windows-x64"));
        assert_eq!(ancienne_dans(&b).as_deref(), Some("4.5.11"));
        assert!(executable_dans(&b.join("4.2.9"), "4.2.9").is_some());
        std::fs::remove_dir_all(&b).unwrap();
    }

    #[test]
    fn disque_trop_petit_refuse() {
        let d = Path::new("D:\\POP Roblox\\blender");
        let e = assez_de_place(d, besoin_estime(420 << 20), Some(1_000_000_000))
            .unwrap_err()
            .to_string();
        assert!(
            e.starts_with("Il faut environ") && e.contains("Libérez"),
            "{e}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empreinte_du_fichier_publie() {
        let f = "aa  blender-5.2.5-linux-x64.tar.xz\n\
                 0123456789abcdef0123456789abcdef0123456789ABCDEF0123456789abcdef  blender-5.2.5-windows-x64.zip\n";
        assert_eq!(
            empreinte_publiee(f, &zip_nom()).as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(empreinte_publiee(f, "autre.zip"), None);
        assert_eq!(
            url_zip(),
            "https://download.blender.org/release/Blender5.2/blender-5.2.5-windows-x64.zip"
        );
        assert_eq!(
            url_empreintes(),
            "https://download.blender.org/release/Blender5.2/blender-5.2.5.sha256"
        );
    }

    #[test]
    fn messages_clairs() {
        assert!(expliquer(
            "Traceback…\nPermissionError: [WinError 10013] An attempt was made to access a socket"
        )
        .starts_with("Accès réseau interdit"));
        assert!(expliquer(
            "urllib.error.URLError: <urlopen error [Errno 11001] getaddrinfo failed>"
        )
        .starts_with("Accès réseau interdit"));
        assert!(expliquer("PermissionError: [Errno 13] Permission denied: 'C:\\\\Users\\\\x\\\\Documents\\\\a.txt'\nPermissionError").starts_with("Accès refusé"));
        assert!(expliquer("NameError: name 'x' is not defined")
            .starts_with("Le script Blender a échoué"));
    }

    /// #956, #964 : l'enveloppe avec un vrai Blender 5.2 (module Python `bpy`, chemin dans POP_BPY_PYTHON ; sans lui, le
    /// test ne vérifie rien) : mesures en cm, avertissements, planche de 4 vues, erreur avec sa ligne.
    #[test]
    fn enveloppe_avec_blender() {
        let Some(py) = std::env::var_os("POP_BPY_PYTHON") else {
            eprintln!("POP_BPY_PYTHON absent : enveloppe non vérifiée");
            return;
        };
        let lancer = |script: &str| {
            let t = std::env::temp_dir().join(format!("pop956-{}", rand::random::<u32>()));
            std::fs::create_dir_all(&t).unwrap();
            std::fs::write(t.join("script.py"), script).unwrap();
            std::fs::write(t.join("pop_lancer.py"), ENVELOPPE).unwrap();
            let ok = std::process::Command::new(&py)
                .arg(t.join("pop_lancer.py"))
                .status()
                .unwrap()
                .success();
            let lire = |n: &str| std::fs::read(t.join(n)).unwrap_or_default();
            let r = (
                ok,
                lire("infos.json"),
                lire("apercu.png"),
                lire("erreur.txt"),
            );
            let _ = std::fs::remove_dir_all(&t);
            r
        };
        // Un cube de 2 m posé au sol, pivot au centre : 200 cm, aucun avertissement, planche de 768 px.
        let (ok, infos, png, _) = lancer("import bpy\nbpy.ops.mesh.primitive_cube_add(size=2, location=(0, 0, 1))\nbpy.context.object.data.materials.append(pop_materiau('Gris', '#808080'))\no = pop_finaliser('Cube', lissage=30)\nPOP_APERCU_VUES = True\n");
        assert!(ok);
        let i: serde_json::Value = serde_json::from_slice(&infos).unwrap();
        assert_eq!(
            i["dimensions_cm"],
            serde_json::json!([200.0, 200.0, 200.0]),
            "{i}"
        );
        assert_eq!(
            (i["triangles"].as_u64(), i["objets"].as_u64()),
            (Some(12), Some(1))
        );
        assert_eq!(
            i["maillages"],
            serde_json::json!([{ "nom": "Cube", "triangles": 12 }])
        );
        assert_eq!(i["avertissements"], serde_json::json!([]), "{i}");
        assert!(i["apercu"].as_str().unwrap().contains("4 vues"));
        assert_eq!(&png[16..24], &[0, 0, 3, 0, 0, 0, 3, 0], "PNG de 768 × 768");
        // Mal posé, non joint, sans matériau : avertissements ; ancien aperçu (une vue de 512 px) sans le drapeau.
        let (ok, infos, png, _) = lancer("import bpy\nbpy.ops.mesh.primitive_cube_add(location=(3, 0, 0))\nbpy.ops.mesh.primitive_cube_add(location=(0, 0, 0))\n");
        assert!(ok);
        let a = serde_json::from_slice::<serde_json::Value>(&infos).unwrap()["avertissements"]
            .to_string();
        assert!(
            a.contains("Pivot") && a.contains("2 objets") && a.contains("aucun matériau"),
            "{a}"
        );
        assert_eq!(&png[16..24], &[0, 0, 2, 0, 0, 0, 2, 0], "PNG de 512 × 512");
        // Erreur : la ligne du script et son code d'abord.
        let (ok, _, _, err) =
            lancer("import bpy\n\nx = 1\nbpy.ops.mesh.primitive_cube_add(taille=2)\n");
        let err = String::from_utf8(err).unwrap();
        assert!(!ok);
        assert!(
            err.starts_with(
                "script.py, ligne 4 : bpy.ops.mesh.primitive_cube_add(taille=2)\nTypeError"
            ),
            "{err}"
        );
        let (_, _, _, err) = lancer("import bpy\nif True\n    pass\n");
        assert!(String::from_utf8(err)
            .unwrap()
            .starts_with("script.py, ligne 2 : if True\nSyntaxError"));
    }

    /// #972 : une texture cuite (Cycles) et une texture peinte trop grande, avec l'export FBX de POP : la création de
    /// la galerie contient le FBX et les T_*.png, que le FBX cite et que le glTF embarque.
    #[test]
    fn textures_avec_blender() {
        let Some(py) = std::env::var_os("POP_BPY_PYTHON") else {
            eprintln!("POP_BPY_PYTHON absent : textures non vérifiées");
            return;
        };
        let t = std::env::temp_dir().join(format!("pop972-{}", rand::random::<u32>()));
        std::fs::create_dir_all(&t).unwrap();
        let script = "import bpy\nsc = bpy.context.scene\nbpy.ops.mesh.primitive_cube_add(size=2, location=(0, 0, 1))\no = pop_finaliser('Caisse')\nm = pop_materiau('Bois', '#806040')\no.data.materials.append(m)\nnt = m.node_tree\nb = next(n for n in nt.nodes if n.type == 'BSDF_PRINCIPLED')\nt = nt.nodes.new('ShaderNodeTexImage')\nt.image = bpy.data.images.new('Bois cuit', 64, 64)\nnt.nodes.active = t\nsc.render.engine = 'CYCLES'\nsc.cycles.samples = 1\nsc.render.bake.use_pass_direct = sc.render.bake.use_pass_indirect = False\nbpy.context.view_layer.objects.active = o\no.select_set(True)\nbpy.ops.object.bake(type='DIFFUSE')\nnt.links.new(t.outputs['Color'], b.inputs['Base Color'])\nt2 = nt.nodes.new('ShaderNodeTexImage')\nt2.image = bpy.data.images.new('rugo.png', 5000, 8)\nt2.image.pack()\nnt.links.new(t2.outputs['Color'], b.inputs['Roughness'])\n";
        std::fs::write(
            t.join("script.py"),
            format!("{script}{}", crate::galerie::EXPORT_FBX),
        )
        .unwrap();
        std::fs::write(t.join("pop_lancer.py"), ENVELOPPE).unwrap();
        let ok = std::process::Command::new(&py)
            .arg(t.join("pop_lancer.py"))
            .status()
            .unwrap()
            .success();
        let lire = |n: &str| std::fs::read(t.join(n)).unwrap_or_default();
        assert!(ok, "{}", String::from_utf8_lossy(&lire("erreur.txt")));
        let infos: serde_json::Value = serde_json::from_slice(&lire("infos.json")).unwrap();
        assert_eq!(
            infos["textures"],
            serde_json::json!([{ "fichier": "T_Bois_cuit.png", "taille": [64, 64], "materiau": "Bois" },
                { "fichier": "T_rugo.png", "taille": [4096, 7], "materiau": "Bois" }]),
            "{infos}"
        );
        let a = infos["avertissements"].to_string();
        assert!(
            a.contains("réduite") && a.contains("puissance de deux"),
            "{a}"
        );
        // La texture cuite a la couleur du bois (#806040), pas du noir.
        let px = std::process::Command::new(&py)
            .arg("-c")
            .arg("import bpy, sys; p = bpy.data.images.load(sys.argv[-1]).pixels; print('PX=%d,%d,%d' % tuple(round(p[i] * 255) for i in range(3)))")
            .arg(t.join("T_Bois_cuit.png"))
            .output()
            .unwrap();
        let px = String::from_utf8_lossy(&px.stdout).into_owned();
        let v: Vec<i32> = px
            .split("PX=")
            .nth(1)
            .unwrap_or("")
            .trim()
            .split(',')
            .filter_map(|x| x.parse().ok())
            .collect();
        assert!(
            v.len() == 3 && v.iter().zip([128, 96, 64]).all(|(a, b)| (a - b).abs() <= 4),
            "{px}"
        );
        let fbx = lire("sortie.fbx");
        let cite = |n: &[u8]| fbx.windows(n.len()).any(|w| w == n);
        assert!(cite(b"T_Bois_cuit.png") && cite(b"T_rugo.png"));
        let glb = lire("sortie.glb");
        assert!(glb.windows(11).any(|w| w == b"T_Bois_cuit"));
        // La création de la galerie garde le FBX et ses textures.
        let r = Resultat {
            glb,
            apercu: lire("apercu.png"),
            triangles: 12,
            objets: 1,
            infos,
            autres: fichiers_produits(&t).unwrap(),
        };
        let base = t.join("galerie");
        let i = crate::galerie::garder(&base, "Caisse", "Claude", &r).unwrap();
        for f in [
            "T_Bois_cuit.png",
            "T_rugo.png",
            &i.fbx,
            "modele.glb",
            "apercu.png",
        ] {
            assert!(base.join(&i.id).join(f).is_file(), "{f}");
        }
        assert_eq!(
            crate::galerie::textures_du_fbx(Path::new(&i.chemin)).len(),
            2
        );
        let _ = std::fs::remove_dir_all(&t);
    }

    #[tokio::test]
    async fn sans_blender_message_clair() {
        if executable().is_none() {
            let e = lancer("import bpy", vec![], DELAI)
                .await
                .unwrap_err()
                .to_string();
            if cfg!(windows) {
                assert!(e.contains("« Installer Blender »"), "{e}");
            } else {
                assert_eq!(e, INDISPONIBLE);
            }
            let etat = etat_local();
            assert_eq!(etat["installe"], false);
            assert_eq!(etat["message"], e.as_str());
        }
    }
}
