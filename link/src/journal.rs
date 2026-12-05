//! Journal sur le disque (#597) : ce que fait le relais et ce qui va mal dans POP Roblox, gardé sur le PC après une
//! fermeture ou un plantage, pour qu'un utilisateur puisse le joindre à une demande d'aide.
//!
//! Rien n'est écrit tant que [`ouvrir`] n'a pas été appelé : `pop-link.exe` (ligne de commande) garde sa sortie
//! console et n'écrit pas de fichier. Forge l'ouvre au démarrage dans `%LOCALAPPDATA%\app.pop.roblox\logs`.
//!
//! - `forge.log`, une ligne par entrée : `2026-11-28 14:03:12 INFO  relais  action → résultat`.
//! - Rotation : au-delà de [`TAILLE_MAX`], `forge.log` devient `forge.1.log`, `forge.1.log` devient `forge.2.log` ;
//!   on garde [`FICHIERS`] fichiers au plus.
//! - Aucun secret : les jetons et codes enregistrés avec [`secret`] et tout ce qui ressemble à un jeton sont
//!   remplacés par `[masqué]` avant l'écriture (voir [`masquer`]).
//! - Le journal ne quitte jamais le PC : c'est l'utilisateur qui choisit de le copier ou de l'envoyer.
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

/// Taille au-delà de laquelle `forge.log` passe en `forge.1.log`.
pub const TAILLE_MAX: u64 = 5 * 1024 * 1024;
/// Nombre de fichiers gardés : `forge.log`, `forge.1.log`, `forge.2.log`.
pub const FICHIERS: usize = 3;
/// Nom du fichier courant.
pub const NOM: &str = "forge.log";
/// Remplace un secret dans le journal.
pub const MASQUE: &str = "[masqué]";

/// Un journal dans un dossier (séparé de l'état global pour être testé).
pub struct Journal {
    dossier: PathBuf,
    max: u64,
    secrets: Vec<String>,
}

impl Journal {
    pub fn new(dossier: &Path, max: u64) -> std::io::Result<Journal> {
        fs::create_dir_all(dossier)?;
        Ok(Journal {
            dossier: dossier.to_path_buf(),
            max,
            secrets: Vec::new(),
        })
    }

    fn chemin(&self, i: usize) -> PathBuf {
        if i == 0 {
            self.dossier.join(NOM)
        } else {
            self.dossier.join(format!("forge.{i}.log"))
        }
    }

    /// Retient un secret à masquer (jeton, code d'appairage). Trop court, il masquerait des mots ordinaires.
    pub fn secret(&mut self, s: &str) {
        let s = s.trim();
        if s.len() >= 6 && !self.secrets.iter().any(|x| x == s) {
            self.secrets.push(s.to_string());
            // Le plus long d'abord : un secret contenu dans un autre ne laisse pas de morceau visible.
            self.secrets.sort_by_key(|x| std::cmp::Reverse(x.len()));
        }
    }

    /// Écrit une ligne (secrets masqués, retours à la ligne aplatis), après une rotation si besoin.
    pub fn ecrire(
        &self,
        horodatage: &str,
        niveau: &str,
        source: &str,
        msg: &str,
    ) -> std::io::Result<()> {
        let msg = masquer(msg, &self.secrets).replace(['\r', '\n'], " ⏎ ");
        let ligne = format!("{horodatage} {niveau:<5} {source:<8} {msg}\n");
        let taille = fs::metadata(self.chemin(0)).map(|m| m.len()).unwrap_or(0);
        if taille > 0 && taille + ligne.len() as u64 > self.max {
            self.tourner();
        }
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.chemin(0))?;
        f.write_all(ligne.as_bytes())
    }

    fn tourner(&self) {
        let _ = fs::remove_file(self.chemin(FICHIERS - 1));
        for i in (0..FICHIERS - 1).rev() {
            let _ = fs::rename(self.chemin(i), self.chemin(i + 1));
        }
    }

    /// Les `n` dernières lignes, du fichier précédent aussi si le fichier courant vient de tourner.
    pub fn dernieres_lignes(&self, n: usize) -> String {
        let mut lignes: Vec<String> = Vec::new();
        for i in 0..FICHIERS {
            if lignes.len() >= n {
                break;
            }
            let Some(txt) = fin_du_fichier(&self.chemin(i), 256 * 1024) else {
                continue;
            };
            let mut avant: Vec<String> = txt.lines().map(str::to_string).collect();
            avant.append(&mut lignes);
            lignes = avant;
        }
        let debut = lignes.len().saturating_sub(n);
        lignes[debut..].join("\n")
    }
}

/// Lit au plus `max` octets à la fin d'un fichier, en commençant à une ligne entière.
fn fin_du_fichier(p: &Path, max: u64) -> Option<String> {
    let mut f = fs::File::open(p).ok()?;
    let taille = f.metadata().ok()?.len();
    let depart = taille.saturating_sub(max);
    f.seek(SeekFrom::Start(depart)).ok()?;
    let mut b = Vec::new();
    f.read_to_end(&mut b).ok()?;
    let txt = String::from_utf8_lossy(&b).to_string();
    Some(if depart > 0 {
        txt.split_once('\n')
            .map(|(_, r)| r.to_string())
            .unwrap_or_default()
    } else {
        txt
    })
}

/// Masque les secrets connus, les en-têtes d'authentification et tout ce qui ressemble à un jeton : une suite d'au
/// moins 20 lettres, chiffres, `-` ou `_` qui contient au moins un chiffre (les jetons de POP font 64 caractères
/// hexadécimaux). Les chemins et les phrases, faits de mots plus courts, restent lisibles.
pub fn masquer(txt: &str, secrets: &[String]) -> String {
    let mut t = txt.to_string();
    for s in secrets {
        t = t.replace(s.as_str(), MASQUE);
    }
    let mut out = String::with_capacity(t.len());
    let mut mot = String::new();
    let mut apres_bearer = false;
    let vider = |mot: &mut String, out: &mut String, apres_bearer: &mut bool| {
        if mot.is_empty() {
            return;
        }
        let jeton = mot.len() >= 20 && mot.chars().any(|c| c.is_ascii_digit());
        if jeton || (*apres_bearer && mot.len() >= 6) {
            out.push_str(MASQUE);
        } else {
            out.push_str(mot);
        }
        *apres_bearer = mot.eq_ignore_ascii_case("bearer");
        mot.clear();
    };
    for c in t.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            mot.push(c);
        } else {
            vider(&mut mot, &mut out, &mut apres_bearer);
            if c != ' ' {
                apres_bearer = false;
            }
            out.push(c);
        }
    }
    vider(&mut mot, &mut out, &mut apres_bearer);
    out
}

// ---------- Journal de l'application (un seul par processus) ----------

static GLOBAL: OnceLock<Mutex<Option<Journal>>> = OnceLock::new();

fn global() -> &'static Mutex<Option<Journal>> {
    GLOBAL.get_or_init(|| Mutex::new(None))
}

/// Ouvre le journal dans ce dossier (créé si besoin). Sans cet appel, [`ecrire`] ne fait rien.
pub fn ouvrir(dossier: &Path) -> std::io::Result<()> {
    let j = Journal::new(dossier, TAILLE_MAX)?;
    let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
    // Une réouverture garde les secrets déjà connus.
    let secrets = g.take().map(|a| a.secrets).unwrap_or_default();
    *g = Some(Journal { secrets, ..j });
    Ok(())
}

/// Dossier du journal, s'il est ouvert.
pub fn dossier() -> Option<PathBuf> {
    let g = global().lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().map(|j| j.dossier.clone())
}

/// Retient un secret à masquer dans toutes les lignes suivantes (jeton, code d'appairage).
pub fn secret(s: &str) {
    let mut g = global().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(j) = g.as_mut() {
        j.secret(s)
    }
}

/// Écrit une ligne : `niveau` « INFO », « ERREUR » ou « PANIQUE », `source` « relais », « forge », « terminal »…
/// Une erreur d'écriture (disque plein, droits) est ignorée : le journal ne doit jamais faire échouer Forge.
pub fn ecrire(niveau: &str, source: &str, msg: &str) {
    // `lock` peut échouer pendant une panique : on écrit quand même (`into_inner`).
    let g = global().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(j) = g.as_ref() {
        let _ = j.ecrire(&horodatage(), niveau, source, msg);
    }
}

pub fn info(source: &str, msg: &str) {
    ecrire("INFO", source, msg)
}

pub fn erreur(source: &str, msg: &str) {
    ecrire("ERREUR", source, msg)
}

/// Les `n` dernières lignes du journal (vide s'il n'est pas ouvert).
pub fn dernieres_lignes(n: usize) -> String {
    let g = global().lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref()
        .map(|j| j.dernieres_lignes(n))
        .unwrap_or_default()
}

/// Date et heure locales, « 2026-11-28 14:03:12 ».
pub fn horodatage() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        // SAFETY : GetLocalTime remplit la structure passée, sans autre effet.
        let t = unsafe {
            let mut t = std::mem::zeroed();
            GetLocalTime(&mut t);
            t
        };
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        )
    }
    #[cfg(not(windows))]
    {
        // Hors Windows (tests, CI) : heure UTC.
        let s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let (j, r) = (s.div_euclid(86400), s.rem_euclid(86400));
        // Jour civil depuis le 1/1/1970 (algorithme de Howard Hinnant).
        let z = j + 719468;
        let ere = z.div_euclid(146097);
        let doe = z - ere * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let jour = doy - (153 * mp + 2) / 5 + 1;
        let mois = if mp < 10 { mp + 3 } else { mp - 9 };
        let an = yoe + ere * 400 + if mois <= 2 { 1 } else { 0 };
        format!(
            "{an:04}-{mois:02}-{jour:02} {:02}:{:02}:{:02}",
            r / 3600,
            r / 60 % 60,
            r % 60
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier_test(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pop-journal-{nom}-{}", rand::random::<u32>()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn ecrit_et_relit_les_lignes() {
        let d = dossier_test("lire");
        let j = Journal::new(&d, TAILLE_MAX).unwrap();
        for i in 0..5 {
            j.ecrire(
                "2026-11-28 10:00:00",
                "INFO",
                "relais",
                &format!("action {i}"),
            )
            .unwrap();
        }
        let fin = j.dernieres_lignes(2);
        assert_eq!(fin.lines().count(), 2);
        assert!(fin.ends_with("action 4"));
        assert!(fin.contains("INFO  relais   action 3"));
        // Un nouveau journal sur le même dossier (Forge relancé) ajoute à la suite.
        let j2 = Journal::new(&d, TAILLE_MAX).unwrap();
        j2.ecrire("2026-11-28 10:01:00", "INFO", "forge", "redémarrage")
            .unwrap();
        let tout = j2.dernieres_lignes(100);
        assert!(tout.contains("action 0") && tout.ends_with("redémarrage"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn rotation_au_plus_trois_fichiers() {
        let d = dossier_test("rotation");
        let j = Journal::new(&d, 5_000).unwrap();
        let long = "x".repeat(400);
        for i in 0..200 {
            j.ecrire(
                "2026-11-28 10:00:00",
                "INFO",
                "relais",
                &format!("{i} {long}"),
            )
            .unwrap();
        }
        let fichiers: Vec<String> = fs::read_dir(&d)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(fichiers.len(), FICHIERS, "{fichiers:?}");
        assert!(d.join("forge.1.log").exists() && d.join("forge.2.log").exists());
        for f in &fichiers {
            assert!(
                fs::metadata(d.join(f)).unwrap().len() <= 5_000,
                "{f} trop gros"
            );
        }
        // Les dernières lignes restent lisibles, la plus récente en dernier.
        assert!(j
            .dernieres_lignes(3)
            .lines()
            .last()
            .unwrap()
            .contains(" 199 "));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn rotation_a_cinq_mo() {
        // Critère 3 : un journal de plus de 5 Mo passe en forge.1.log.
        let d = dossier_test("5mo");
        let j = Journal::new(&d, TAILLE_MAX).unwrap();
        let ligne = "y".repeat(1000);
        for _ in 0..5_300 {
            j.ecrire("2026-11-28 10:00:00", "INFO", "test", &ligne)
                .unwrap();
        }
        assert!(d.join("forge.1.log").exists());
        assert!(fs::metadata(d.join(NOM)).unwrap().len() < TAILLE_MAX);
        assert!(fs::metadata(d.join("forge.1.log")).unwrap().len() <= TAILLE_MAX);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn aucun_secret_dans_le_fichier() {
        let d = dossier_test("secrets");
        let mut j = Journal::new(&d, TAILLE_MAX).unwrap();
        let jeton = "3f9a0c1e7b2d4a6f8e0c2b4d6f8a0c1e3b5d7f9a1c3e5b7d9f1a3c5e7b9d1f3a";
        j.secret("K7Q2M9XA");
        j.ecrire("t", "INFO", "relais", "appairage avec le code K7Q2M9XA")
            .unwrap();
        j.ecrire(
            "t",
            "INFO",
            "relais",
            &format!("connexion ws://127.0.0.1:8190/api/relay/ws?token={jeton}"),
        )
        .unwrap();
        j.ecrire("t", "ERREUR", "relais", "Authorization: Bearer abcdefgh")
            .unwrap();
        j.ecrire("t", "INFO", "relais", &format!("{{\"token\":\"{jeton}\"}}"))
            .unwrap();
        let txt = fs::read_to_string(d.join(NOM)).unwrap();
        assert!(
            !txt.contains("K7Q2M9XA") && !txt.contains(jeton) && !txt.contains("abcdefgh"),
            "{txt}"
        );
        assert_eq!(txt.matches(MASQUE).count(), 4, "{txt}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn masquer_laisse_les_textes_ordinaires() {
        let s: Vec<String> = vec![];
        for t in [
            r"C:\Users\Yanis\Documents\Fortnite Projects\AuraDuels",
            "python → 152 acteurs dans le niveau ouvert",
            "relais en erreur : connexion refusée (127.0.0.1:8000)",
            "build_verse_project → 3 erreurs",
        ] {
            assert_eq!(masquer(t, &s), t);
        }
        assert_eq!(
            masquer("Bearer abc", &s),
            "Bearer abc",
            "trop court pour un jeton"
        );
    }

    #[test]
    fn retours_a_la_ligne_aplatis() {
        let d = dossier_test("lignes");
        let j = Journal::new(&d, TAILLE_MAX).unwrap();
        j.ecrire("t", "PANIQUE", "forge", "ligne 1\nligne 2")
            .unwrap();
        assert_eq!(j.dernieres_lignes(10).lines().count(), 1);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn horodatage_lisible() {
        let h = horodatage();
        assert_eq!(h.len(), 19, "{h}");
        assert!(h.starts_with("20"), "{h}");
    }
}
