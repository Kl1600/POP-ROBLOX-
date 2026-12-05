//! Galerie des modèles Blender (#954) : chaque modèle fait dans Blender (essai de Forge ou `blender_build` d'un agent)
//! reste sur le PC, dans « POP Roblox\creations\blender\<id> » : `modele.glb` (aperçu 3D), `apercu.png` (vignette),
//! le FBX à envoyer sur Roblox, ses textures `T_*.png` (#972, à côté du FBX, qui y renvoie) et `infos.json` (nom, créateur, date, chiffres). Forge relit ce dossier au démarrage.
use crate::blender::Resultat;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Ajouté à la fin du script de l'essai : export FBX pour Roblox (même export que `blender_build`). Réglages de la doc
/// de Roblox (« Export settings ») : « Apply Scalings » = « FBX Unit Scale », textures copiées et embarquées ; Y en
/// haut comme dans Roblox ; maillages triangulés (la limite de Roblox se compte en triangles).
pub const EXPORT_FBX: &str = "\n\n# --- POP : export FBX pour Roblox (Y en haut, triangles, unité du FBX, textures embarquées) ---\nimport bpy as _pop_bpy, os as _pop_os\nif \"pop_textures\" in globals(): pop_textures()\n_pop_bpy.ops.export_scene.fbx(filepath=_pop_os.path.join(TRAVAIL, \"sortie.fbx\"), object_types={\"MESH\"}, use_mesh_modifiers=True, mesh_smooth_type=\"FACE\", use_triangles=True, apply_unit_scale=True, apply_scale_options=\"FBX_SCALE_UNITS\", global_scale=1.0, axis_forward=\"-Z\", axis_up=\"Y\", add_leaf_bones=False, bake_anim=False, path_mode=\"COPY\", embed_textures=True)\n";

/// Une entrée de la galerie (contenu de `infos.json`).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Infos {
    pub id: String,
    pub nom: String,
    /// Nom de l'agent, ou « Essai » pour l'essai de Forge.
    pub createur: String,
    /// Secondes depuis 1970.
    pub date: u64,
    pub triangles: u64,
    pub objets: u64,
    /// Taille du glTF en octets.
    pub taille: u64,
    /// Nom du FBX à envoyer sur Roblox (vide si le script n'en a pas produit).
    #[serde(default)]
    pub fbx: String,
    /// Textures du modèle (#972) : `T_<nom>.png`, à côté du FBX.
    #[serde(default)]
    pub textures: Vec<String>,
    /// Ce que Blender a mesuré (dimensions en cm, triangles par maillage, textures…) : contrôlé avant l'envoi sur
    /// Roblox.
    #[serde(default)]
    pub mesures: serde_json::Value,
    /// Asset de la bibliothèque publique où le modèle a été publié à son import dans UEFN (#955).
    #[serde(default)]
    pub publie: Option<i64>,
    /// Chemin complet du FBX (rempli à la lecture).
    #[serde(default, skip_deserializing)]
    pub chemin: String,
}

/// Dossier de la galerie : à côté du dossier de Blender, dans « POP Roblox\creations\blender ».
pub fn dossier() -> PathBuf {
    let b = crate::blender::dossier();
    b.parent()
        .map(|p| p.join("creations"))
        .unwrap_or(b)
        .join("blender")
}

/// Nom de fichier sûr (lettres et chiffres ASCII, `_`), 40 caractères au plus.
fn propre(n: &str) -> String {
    let s: String = n
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        "Modele".into()
    } else {
        s
    }
}

/// Un identifiant vient de Forge : refusé s'il pourrait sortir du dossier de la galerie.
fn valide(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 80 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        bail!("Modèle inconnu.");
    }
    Ok(())
}

/// Garde un modèle dans la galerie de `base` ; rend ses infos (avec le chemin du FBX).
pub fn garder(base: &Path, nom: &str, createur: &str, r: &Resultat) -> Result<Infos> {
    let date = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let fichier = propre(nom);
    let id = format!("{fichier}_{date}_{:04x}", rand::random::<u16>());
    let d = base.join(&id);
    std::fs::create_dir_all(&d).context("Dossier de la galerie impossible à créer")?;
    std::fs::write(d.join("modele.glb"), &r.glb)?;
    std::fs::write(d.join("apercu.png"), &r.apercu)?;
    let mut fbx = String::new();
    if let Some((_, data)) = r.autres.iter().find(|(n, _)| n == "sortie.fbx") {
        fbx = format!("{fichier}_{date}.fbx");
        std::fs::write(d.join(&fbx), data)?;
    }
    let mut textures = vec![];
    for (n, data) in r
        .autres
        .iter()
        .filter(|(n, _)| crate::blender::est_texture(n))
    {
        std::fs::write(d.join(n), data)?;
        textures.push(n.clone());
    }
    let nom: String = nom.trim().chars().take(60).collect();
    let mut i = Infos {
        id,
        nom: if nom.is_empty() {
            "Modèle".into()
        } else {
            nom
        },
        createur: createur.trim().chars().take(60).collect(),
        date,
        triangles: r.triangles,
        objets: r.objets,
        taille: r.glb.len() as u64,
        fbx,
        textures,
        mesures: r.infos.clone(),
        publie: None,
        chemin: String::new(),
    };
    std::fs::write(d.join("infos.json"), serde_json::to_vec_pretty(&i)?)?;
    if !i.fbx.is_empty() {
        i.chemin = d.join(&i.fbx).to_string_lossy().into_owned();
    }
    Ok(i)
}

/// Les modèles de la galerie de `base`, le plus récent d'abord (120 au plus).
pub fn liste(base: &Path) -> Vec<Infos> {
    let mut v: Vec<Infos> = std::fs::read_dir(base)
        .map(|it| {
            it.flatten()
                .filter_map(|e| {
                    let d = e.path();
                    let mut i: Infos =
                        serde_json::from_slice(&std::fs::read(d.join("infos.json")).ok()?).ok()?;
                    // L'identifiant est le nom du dossier, quoi que dise le fichier.
                    i.id = e.file_name().to_string_lossy().into_owned();
                    valide(&i.id).ok()?;
                    if !i.fbx.is_empty() && d.join(&i.fbx).is_file() {
                        i.chemin = d.join(&i.fbx).to_string_lossy().into_owned();
                    } else {
                        i.fbx.clear();
                    }
                    i.textures
                        .retain(|t| crate::blender::est_texture(t) && d.join(t).is_file());
                    Some(i)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
    v.truncate(120);
    v
}

/// Un fichier d'un modèle : `modele.glb` ou `apercu.png`.
pub fn lire(base: &Path, id: &str, quoi: &str) -> Result<Vec<u8>> {
    valide(id)?;
    if !["modele.glb", "apercu.png"].contains(&quoi) {
        bail!("Fichier refusé.");
    }
    std::fs::read(base.join(id).join(quoi)).map_err(|_| anyhow!("Modèle introuvable."))
}

/// Supprime un modèle de la galerie (après la confirmation de l'utilisateur dans Forge).
pub fn supprimer(base: &Path, id: &str) -> Result<()> {
    valide(id)?;
    let d = base.join(id);
    if !d.join("infos.json").is_file() {
        bail!("Modèle introuvable.");
    }
    std::fs::remove_dir_all(&d).context("Suppression impossible")
}

/// Taille d'un morceau envoyé à POP pour la bibliothèque (#955).
const MORCEAU: usize = 4 << 20;

/// Bibliothèque (#955) : un morceau d'un fichier du modèle (`modele.glb`, `apercu.png`, `fbx` ou une texture) à partir de
/// `offset`, en base64, avec ses infos et la taille totale du fichier.
pub fn morceau(base: &Path, id: &str, quoi: &str, offset: usize) -> Result<serde_json::Value> {
    use base64::Engine;
    let i = liste(base)
        .into_iter()
        .find(|i| i.id == id)
        .ok_or_else(|| anyhow!("Modèle introuvable dans la galerie de Forge."))?;
    let data = match quoi {
        "fbx" if !i.chemin.is_empty() => std::fs::read(&i.chemin)?,
        "fbx" => bail!("Ce modèle n'a pas de FBX."),
        t if i.textures.iter().any(|x| x == t) => std::fs::read(base.join(id).join(t))?,
        _ => lire(base, id, quoi)?,
    };
    let bout = &data[offset.min(data.len())..(offset + MORCEAU).min(data.len())];
    Ok(serde_json::json!({ "infos": i, "total": data.len(),
        "data": base64::engine::general_purpose::STANDARD.encode(bout) }))
}

/// Textures d'un FBX de la galerie (#972) : chemins des `T_*.png` gardés à côté de lui (vide pour un autre fichier).
pub fn textures_du_fbx(fbx: &Path) -> Vec<PathBuf> {
    let Some(d) = fbx.parent() else {
        return vec![];
    };
    let Some(i) = std::fs::read(d.join("infos.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Infos>(&b).ok())
    else {
        return vec![];
    };
    let nom = fbx.file_name().map(|n| n.to_string_lossy().into_owned());
    if i.fbx.is_empty() || nom.as_deref() != Some(i.fbx.as_str()) {
        return vec![];
    }
    i.textures
        .iter()
        .filter(|t| crate::blender::est_texture(t))
        .map(|t| d.join(t))
        .filter(|p| p.is_file())
        .collect()
}

/// Note dans la galerie l'asset de la bibliothèque où le modèle est publié (#955).
pub fn marquer_publie(base: &Path, id: &str, asset: i64) -> Result<()> {
    valide(id)?;
    let f = base.join(id).join("infos.json");
    let mut i: Infos = serde_json::from_slice(&std::fs::read(&f).context("Modèle introuvable.")?)?;
    i.publie = Some(asset);
    std::fs::write(f, serde_json::to_vec_pretty(&i)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garder_lister_lire_supprimer() {
        let base = std::env::temp_dir().join(format!("pop-galerie-{}", rand::random::<u32>()));
        let mut r = Resultat {
            glb: b"glTF-test".to_vec(),
            apercu: b"png".to_vec(),
            triangles: 12,
            objets: 1,
            infos: serde_json::Value::Null,
            autres: vec![
                ("sortie.fbx".into(), b"fbx".to_vec()),
                ("T_Pierre.png".into(), b"tex".to_vec()),
                ("sortie.json".into(), b"{}".to_vec()),
            ],
        };
        let a = garder(&base, "Tour en pierre !", "Claude", &r).unwrap();
        assert!(a.id.starts_with("Tour_en_pierre_") && a.fbx.ends_with(".fbx"));
        assert!(Path::new(&a.chemin).is_file());
        // Textures (#972) : gardées à côté du FBX, retrouvées pour l'import, lues pour la bibliothèque.
        assert_eq!(a.textures, ["T_Pierre.png"]);
        let t = textures_du_fbx(Path::new(&a.chemin));
        assert_eq!(t, [base.join(&a.id).join("T_Pierre.png")]);
        assert_eq!(std::fs::read(&t[0]).unwrap(), b"tex");
        assert!(textures_du_fbx(&base.join(&a.id).join("autre.fbx")).is_empty());
        assert_eq!(
            morceau(&base, &a.id, "T_Pierre.png", 0).unwrap()["data"],
            "dGV4"
        );
        assert!(morceau(&base, &a.id, "infos.json", 0).is_err());
        assert!(morceau(&base, &a.id, "T_Autre.png", 0).is_err());
        r.autres.clear();
        let b = garder(&base, "", "Essai", &r).unwrap();
        assert!(b.nom == "Modèle" && b.fbx.is_empty() && b.chemin.is_empty());
        let l = liste(&base);
        let x = l.iter().find(|i| i.id == a.id).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(
            (x.nom.as_str(), x.createur.as_str()),
            ("Tour en pierre !", "Claude")
        );
        assert_eq!(
            (x.triangles, x.objets, x.taille, &x.chemin),
            (12, 1, 9, &a.chemin)
        );
        assert_eq!(x.textures, ["T_Pierre.png"]);
        assert_eq!(lire(&base, &a.id, "modele.glb").unwrap(), b"glTF-test");
        assert_eq!(lire(&base, &a.id, "apercu.png").unwrap(), b"png");
        // Rien hors de la galerie.
        assert!(lire(&base, "../x", "modele.glb").is_err());
        assert!(lire(&base, &a.id, "infos.json").is_err());
        assert!(supprimer(&base, "..").is_err() && supprimer(&base, "inconnu_1").is_err());
        // Bibliothèque (#955) : fichiers lus en morceaux, publication notée.
        let m = morceau(&base, &a.id, "fbx", 1).unwrap();
        assert_eq!(
            (m["total"].as_u64(), m["data"].as_str()),
            (Some(3), Some("Yng="))
        );
        assert!(morceau(&base, &b.id, "fbx", 0).is_err());
        marquer_publie(&base, &a.id, 42).unwrap();
        assert_eq!(
            liste(&base).iter().find(|i| i.id == a.id).unwrap().publie,
            Some(42)
        );
        supprimer(&base, &a.id).unwrap();
        assert_eq!(
            liste(&base).iter().map(|i| &i.id).collect::<Vec<_>>(),
            [&b.id]
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
