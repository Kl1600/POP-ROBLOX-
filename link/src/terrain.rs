//! Terrain (Landscape) peint d'après le plan (#854) : le serveur calcule une image par couche ; le relais la mélange
//! par transparence avec la couche actuelle du terrain, sur le GPU d'UEFN, puis l'importe
//! (`landscape_import_weightmap_from_render_target`). Avant d'écrire, il sauvegarde chaque couche en PNG dans les
//! données de Forge : l'annulation la réimporte, le terrain revient à l'identique. UEFN ne sait pas créer de terrain
//! par script : l'humain le crée en mode Landscape (voir KB/UEFN.md).

use crate::mcpdriver::Mcp;
use anyhow::{anyhow, bail, Result};
use base64::Engine;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Dossier des images et des sauvegardes du terrain (%LOCALAPPDATA%\POP Roblox\terrain).
fn dossier() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir)
        .join("POP Roblox")
        .join("terrain")
}

/// Le terrain du niveau : origine (coin, cm), pas (cm par point), nombre de points par côté, couches peignables.
const PY_INFO: &str = r#"import unreal, json
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
tout = sub.get_all_level_actors()
lands = [a for a in tout if a.get_class().get_name() == 'Landscape']
if not lands:
    print('TERRAIN=null')
else:
    land = lands[0]
    proxies = [a for a in tout if isinstance(a, unreal.LandscapeProxy)]
    x0 = y0 = 1e18; x1 = y1 = -1e18
    for p in proxies:
        o, e = p.get_actor_bounds(False)
        if e.x <= 0 or e.y <= 0: continue
        x0 = min(x0, o.x - e.x); y0 = min(y0, o.y - e.y); x1 = max(x1, o.x + e.x); y1 = max(y1, o.y + e.y)
    t = land.get_actor_transform()
    pas = t.scale3d.x
    mat = land.get_editor_property('landscape_material')
    print('TERRAIN=' + json.dumps({
        'origin': [t.translation.x, t.translation.y],
        'step': pas,
        'n': int(round((x1 - x0) / pas)) + 1 if x1 > x0 else 0,
        'extent': [x0, y0, x1, y1],
        'z': t.translation.z,
        'layers': [str(n) for n in land.get_target_layer_names(False)],
        'material': mat.get_path_name() if mat else None,
    }))
"#;

/// Fonctions communes : dessiner une image sur une cible de rendu et l'importer dans une couche.
const PY_COMMUN: &str = r#"import unreal, json, os
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
world = unreal.EditorLevelLibrary.get_editor_world()
land = [a for a in sub.get_all_level_actors() if a.get_class().get_name() == 'Landscape'][0]
R = unreal.RenderingLibrary
def texture(chemin):
    tex = R.import_file_as_texture2d(world, chemin)
    if tex is None: raise Exception('image illisible : ' + chemin)
    try: tex.set_editor_property('srgb', False)
    except Exception: pass
    return tex
def dessiner(rt, tex, mode):
    canvas, taille, ctx = R.begin_draw_canvas_to_render_target(world, rt)
    canvas.draw_texture(tex, unreal.Vector2D(0, 0), unreal.Vector2D(N, N), unreal.Vector2D(0, 0), unreal.Vector2D(1, 1), unreal.LinearColor(1, 1, 1, 1), mode, 0.0, unreal.Vector2D(0.5, 0.5))
    R.end_draw_canvas_to_render_target(world, ctx)
"#;

/// Peindre : sauvegarde de chaque couche, puis image de la couche dessinée par transparence par-dessus, puis import.
const PY_PEINDRE: &str = r#"
faites = []
for nom, chemin in A['layers'].items():
    rt = R.create_render_target2d(world, N, N, unreal.TextureRenderTargetFormat.RTF_RGBA8)
    if not land.render_weightmap(unreal.Transform(), unreal.Box2D(), nom, rt):
        raise Exception('couche illisible : ' + nom)
    R.export_render_target(world, rt, A['backup'], 'sauvegarde_' + nom)
    brut = os.path.join(A['backup'], 'sauvegarde_' + nom)
    if os.path.exists(brut): os.replace(brut, brut + '.png')
    dessiner(rt, texture(chemin), unreal.BlendMode.BLEND_TRANSLUCENT)
    if not land.landscape_import_weightmap_from_render_target(rt, nom):
        raise Exception('UEFN refuse de peindre la couche ' + nom)
    faites.append(nom)
print('PEINT=' + json.dumps(faites))
"#;

/// Remettre les couches sauvegardées.
const PY_REMETTRE: &str = r#"
faites = []
for f in sorted(os.listdir(A['backup'])):
    if not (f.startswith('sauvegarde_') and f.endswith('.png')): continue
    nom = f[len('sauvegarde_'):-4]
    rt = R.create_render_target2d(world, N, N, unreal.TextureRenderTargetFormat.RTF_RGBA8)
    dessiner(rt, texture(os.path.join(A['backup'], f)), unreal.BlendMode.BLEND_OPAQUE)
    if not land.landscape_import_weightmap_from_render_target(rt, nom):
        raise Exception('UEFN refuse de remettre la couche ' + nom)
    faites.append(nom)
print('REMIS=' + json.dumps(faites))
"#;

fn ligne(out: &str, prefixe: &str) -> Option<Value> {
    out.lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix(prefixe))
        .and_then(|l| serde_json::from_str(l).ok())
}

fn script(entete: &str, args: &Value, corps: &str) -> Result<String> {
    Ok(format!(
        "{entete}\nA = json.loads({})\nN = int(A['n'])\n{corps}",
        serde_json::to_string(&args.to_string())?
    ))
}

/// Sortie du script `PY_INFO` → terrain, ou refus en français.
fn lire_info(out: &str) -> Result<Value> {
    match ligne(out, "TERRAIN=") {
        Some(Value::Null) => bail!(
            "Aucun terrain (Landscape) dans le niveau : POP ne peut pas en créer un par script. Demandez à votre humain d'en créer un dans UEFN, comme l'explique l'aide de POP Roblox « Créer un terrain » (mode Landscape, puis les fiches de ses couches et Save All)."
        ),
        Some(v) => Ok(v),
        None => Err(anyhow!("UEFN n'a pas décrit le terrain : {}", out.trim())),
    }
}

/// `terrain_info` : le terrain du niveau, ou une erreur claire s'il n'y en a pas.
pub async fn info(m: &mut Mcp) -> Result<Value> {
    lire_info(&m.python(PY_INFO).await?)
}

/// `terrain_paint` : `layers` = {couche: PNG en base64} ; rend le jeton de la sauvegarde (pour l'annulation).
pub async fn peindre(m: &mut Mcp, a: &Value) -> Result<Value> {
    let t = info(m).await?;
    let n = t["n"].as_u64().unwrap_or(0);
    if n == 0 {
        bail!("Terrain sans étendue lisible.");
    }
    let couches: Vec<String> = t["layers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect();
    let jeton = format!(
        "{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    let dir = dossier().join(&jeton);
    std::fs::create_dir_all(&dir)?;
    let mut chemins = serde_json::Map::new();
    for (nom, b64) in a["layers"].as_object().into_iter().flatten() {
        if !couches.iter().any(|c| c == nom) {
            bail!(
                "La couche « {nom} » n'est pas peignable sur ce terrain (couches : {}). Votre humain crée sa fiche dans UEFN : mode Landscape → Paint → « + ».",
                couches.join(", ")
            );
        }
        let png = base64::engine::general_purpose::STANDARD.decode(b64.as_str().unwrap_or(""))?;
        let f = dir.join(format!("peinture_{nom}.png"));
        std::fs::write(&f, png)?;
        chemins.insert(nom.clone(), json!(f.to_string_lossy()));
    }
    let args = json!({ "n": n, "layers": chemins, "backup": dir.to_string_lossy() });
    let out = m.python(&script(PY_COMMUN, &args, PY_PEINDRE)?).await?;
    let faites = ligne(&out, "PEINT=")
        .ok_or_else(|| anyhow!("UEFN n'a pas confirmé la peinture : {}", out.trim()))?;
    Ok(json!({ "backup": jeton, "painted": faites, "n": n }))
}

/// `terrain_restore` : réimporte la sauvegarde `backup` (jeton rendu par `terrain_paint`).
pub async fn remettre(m: &mut Mcp, a: &Value) -> Result<Value> {
    let jeton = a["backup"].as_str().unwrap_or("");
    if jeton.is_empty() || !jeton.chars().all(|c| c.is_ascii_digit()) {
        bail!("Sauvegarde du terrain invalide.");
    }
    let dir = dossier().join(jeton);
    if !dir.is_dir() {
        bail!("Sauvegarde du terrain introuvable sur ce PC ({}) : elle a été faite sur un autre PC, ou effacée.", dir.display());
    }
    let t = info(m).await?;
    let args = json!({ "n": t["n"], "backup": dir.to_string_lossy() });
    let out = m.python(&script(PY_COMMUN, &args, PY_REMETTRE)?).await?;
    let faites = ligne(&out, "REMIS=").ok_or_else(|| {
        anyhow!(
            "UEFN n'a pas confirmé le retour du terrain : {}",
            out.trim()
        )
    })?;
    Ok(json!({ "restored": faites }))
}

#[cfg(test)]
mod tests {
    use crate::mcpdriver::Mcp;
    use serde_json::json;

    /// Sans terrain : refus qui renvoie à l'aide « Créer un terrain » ; avec : la description.
    #[test]
    fn sans_terrain() {
        let e = super::lire_info(
            "…
TERRAIN=null
",
        )
        .unwrap_err()
        .to_string();
        assert!(
            e.contains("Aucun terrain") && e.contains("« Créer un terrain »"),
            "{e}"
        );
        let v = super::lire_info("TERRAIN={\"n\": 505, \"layers\": [\"Layer1\"]}").unwrap();
        assert_eq!(v["n"], 505);
        assert!(super::lire_info("Traceback").is_err());
    }

    /// Capture seule sur le vrai UEFN (ignorée) : `POP_VUE` = « x,y,z,tangage,lacet » → `POP_CAPTURE`.
    #[tokio::test]
    #[ignore]
    async fn capture_vrai_uefn() {
        let mut m = Mcp::new(
            crate::mcpdriver::find_url(None, std::path::Path::new(".")),
            Default::default(),
        );
        m.connect_with(true).await.unwrap();
        let v: Vec<f64> = std::env::var("POP_VUE")
            .unwrap()
            .split(',')
            .map(|x| x.trim().parse().unwrap())
            .collect();
        let png = m
            .capture(
                &json!([v[0], v[1], v[2]]),
                &json!([v[3], v[4], 0.0]),
                1280,
                1280,
            )
            .await
            .unwrap();
        std::fs::write(std::env::var("POP_CAPTURE").unwrap(), png).unwrap();
    }

    /// Peinture sur le vrai UEFN (ignorée) : `POP_TERRAIN` = fichier JSON {layers: {couche: PNG base64}} ; peint,
    /// capture (`POP_VUE` → `POP_CAPTURE`), puis remet le terrain et capture de nouveau (`POP_CAPTURE_APRES`).
    #[tokio::test]
    #[ignore]
    async fn peinture_vrai_uefn() {
        let mut m = Mcp::new(
            crate::mcpdriver::find_url(None, std::path::Path::new(".")),
            Default::default(),
        );
        m.connect_with(true).await.unwrap();
        println!("terrain : {}", super::info(&mut m).await.unwrap());
        let a: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(std::env::var("POP_TERRAIN").unwrap()).unwrap(),
        )
        .unwrap();
        let r = super::peindre(&mut m, &a).await.unwrap();
        println!("peint : {r}");
        let v: Vec<f64> = std::env::var("POP_VUE")
            .unwrap()
            .split(',')
            .map(|x| x.trim().parse().unwrap())
            .collect();
        let (loc, rot) = (json!([v[0], v[1], v[2]]), json!([v[3], v[4], 0.0]));
        if let Ok(f) = std::env::var("POP_CAPTURE") {
            std::fs::write(f, m.capture(&loc, &rot, 1280, 1280).await.unwrap()).unwrap();
        }
        if std::env::var("POP_ENVOI").as_deref() == Ok("1") {
            println!("envoi en session : {:?}", m.push_session(false).await);
        }
        if std::env::var("POP_GARDER").as_deref() != Ok("1") {
            let d = super::remettre(&mut m, &json!({ "backup": r["backup"] }))
                .await
                .unwrap();
            println!("remis : {d}");
            if let Ok(f) = std::env::var("POP_CAPTURE_APRES") {
                std::fs::write(f, m.capture(&loc, &rot, 1280, 1280).await.unwrap()).unwrap();
            }
        }
    }
}
