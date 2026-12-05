//! Rester connecté (#536) : jeton de reprise de session de POP, gardé par Forge sur le PC. La WebView de Forge peut
//! perdre son cookie (fermeture brutale, mise à jour) ; au lancement, la page de POP présente ce jeton pour rouvrir la
//! session sans redemander les identifiants. Sous Windows, le fichier est chiffré pour l'utilisateur (DPAPI) ; il est
//! rangé dans « %LOCALAPPDATA%\POP Roblox », que l'installateur et ses mises à jour ne touchent pas.
use std::path::PathBuf;

fn fichier() -> PathBuf {
    pop_link::blender::dossier()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(std::env::temp_dir)
        .join("session.jeton")
}

#[cfg(windows)]
fn chiffrer(d: &[u8], proteger: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::*;
    let entree = CRYPT_INTEGER_BLOB {
        cbData: d.len() as u32,
        pbData: d.as_ptr() as *mut u8,
    };
    let mut sortie = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        if proteger {
            CryptProtectData(
                &entree,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut sortie,
            )
        } else {
            CryptUnprotectData(
                &entree,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut sortie,
            )
        }
    };
    if ok == 0 || sortie.pbData.is_null() {
        return None;
    }
    let v = unsafe { std::slice::from_raw_parts(sortie.pbData, sortie.cbData as usize) }.to_vec();
    unsafe { LocalFree(sortie.pbData as _) };
    Some(v)
}

#[cfg(not(windows))]
fn chiffrer(d: &[u8], _proteger: bool) -> Option<Vec<u8>> {
    Some(d.to_vec())
}

/// Le jeton gardé, s'il y en a un.
#[tauri::command]
pub fn jeton_lire() -> Option<String> {
    let d = std::fs::read(fichier()).ok()?;
    String::from_utf8(chiffrer(&d, false)?)
        .ok()
        .filter(|s| !s.is_empty())
}

/// Garde le jeton (ou l'efface avec `None`, à la déconnexion).
#[tauri::command]
pub fn jeton_ecrire(jeton: Option<String>) -> Result<(), String> {
    let f = fichier();
    match jeton.filter(|j| !j.is_empty()) {
        None => {
            let _ = std::fs::remove_file(&f);
            Ok(())
        }
        Some(j) => {
            if let Some(p) = f.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let c = chiffrer(j.as_bytes(), true).ok_or("Chiffrement du jeton impossible.")?;
            std::fs::write(&f, c).map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecrire_lire_effacer() {
        std::env::set_var(
            "LOCALAPPDATA",
            std::env::temp_dir().join(format!("pop-jeton-{}", std::process::id())),
        );
        assert_eq!(jeton_lire(), None);
        jeton_ecrire(Some("abc".into())).unwrap();
        assert_eq!(jeton_lire().as_deref(), Some("abc"));
        jeton_ecrire(None).unwrap();
        assert_eq!(jeton_lire(), None);
    }
}
