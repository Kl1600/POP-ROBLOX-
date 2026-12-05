//! Où vit la clé Open Cloud (#4) : le trousseau du système, jamais un fichier, la base ou le journal.
//!
//! - Windows : Gestionnaire d'identification ; macOS : Trousseau ; Linux : Secret Service (GNOME Keyring, KWallet…).
//! - Le serveur tourne dans le processus de l'application : il lit le trousseau lui-même, au moment de l'appel,
//!   et la copie en mémoire est effacée (`Zeroizing`) dès que l'appel est fini.
//! - Mode sans trousseau (tests, ou `POP_ROBLOX_TROUSSEAU=memoire` pour un essai) : la clé reste en mémoire et
//!   disparaît à la fermeture de l'application.
use std::sync::Mutex;
use zeroize::Zeroizing;

/// Service et compte du trousseau. Propres à POP Roblox : rien de commun avec POP Forge.
const SERVICE: &str = "pop-roblox";
const COMPTE: &str = "open-cloud-api-key";

pub trait Coffre: Send + Sync {
    /// Nom affiché du lieu de stockage.
    fn nom(&self) -> &'static str;
    fn lire(&self) -> Result<Option<Zeroizing<String>>, String>;
    fn ecrire(&self, cle: &str) -> Result<(), String>;
    fn effacer(&self) -> Result<(), String>;
}

/// Trousseau du système (crate `keyring`).
pub struct Trousseau;

impl Trousseau {
    fn entree() -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, COMPTE).map_err(texte)
    }
}

/// Message d'erreur du trousseau, en français. Ne contient jamais la clé (`keyring` ne la met pas dans ses erreurs).
fn texte(e: keyring::Error) -> String {
    match e {
        keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_) => format!(
            "le trousseau du système ne répond pas ({}). Sous Linux, il faut un service Secret Service \
             (GNOME Keyring ou KWallet) ouvert.",
            e
        ),
        autre => autre.to_string(),
    }
}

impl Coffre for Trousseau {
    fn nom(&self) -> &'static str {
        if cfg!(target_os = "windows") {
            "Gestionnaire d'identification Windows"
        } else if cfg!(target_os = "macos") {
            "Trousseau macOS"
        } else {
            "Secret Service (trousseau Linux)"
        }
    }
    fn lire(&self) -> Result<Option<Zeroizing<String>>, String> {
        match Self::entree()?.get_password() {
            Ok(c) => Ok(Some(Zeroizing::new(c))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(texte(e)),
        }
    }
    fn ecrire(&self, cle: &str) -> Result<(), String> {
        Self::entree()?.set_password(cle).map_err(texte)
    }
    fn effacer(&self) -> Result<(), String> {
        match Self::entree()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(texte(e)),
        }
    }
}

/// Coffre en mémoire (tests, essais sans trousseau).
#[derive(Default)]
pub struct Memoire(Mutex<Option<Zeroizing<String>>>);

impl Coffre for Memoire {
    fn nom(&self) -> &'static str {
        "mémoire (mode test, perdu à la fermeture)"
    }
    fn lire(&self) -> Result<Option<Zeroizing<String>>, String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn ecrire(&self, cle: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(Zeroizing::new(cle.to_string()));
        Ok(())
    }
    fn effacer(&self) -> Result<(), String> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

/// Coffre choisi au démarrage : le trousseau, sauf `POP_ROBLOX_TROUSSEAU=memoire`.
pub fn du_systeme() -> std::sync::Arc<dyn Coffre> {
    if std::env::var("POP_ROBLOX_TROUSSEAU").is_ok_and(|v| v.eq_ignore_ascii_case("memoire")) {
        tracing::warn!("clé Open Cloud gardée en mémoire seulement (POP_ROBLOX_TROUSSEAU=memoire)");
        std::sync::Arc::new(Memoire::default())
    } else {
        std::sync::Arc::new(Trousseau)
    }
}

/// Les appels au trousseau peuvent bloquer (D-Bus, invite du système) : hors des fils de tokio.
pub async fn lire(c: &std::sync::Arc<dyn Coffre>) -> Result<Option<Zeroizing<String>>, String> {
    let c = c.clone();
    tokio::task::spawn_blocking(move || c.lire())
        .await
        .map_err(|e| e.to_string())?
}

pub async fn ecrire(c: &std::sync::Arc<dyn Coffre>, cle: Zeroizing<String>) -> Result<(), String> {
    let c = c.clone();
    tokio::task::spawn_blocking(move || c.ecrire(&cle))
        .await
        .map_err(|e| e.to_string())?
}

pub async fn effacer(c: &std::sync::Arc<dyn Coffre>) -> Result<(), String> {
    let c = c.clone();
    tokio::task::spawn_blocking(move || c.effacer())
        .await
        .map_err(|e| e.to_string())?
}
