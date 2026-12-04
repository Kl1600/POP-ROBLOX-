//! Catalogue des assets de Fortnite (#815) : scan des props de la galerie (pose loin de l'île, mesure, vignette, retrait)
//! et validation par un envoi en session (le seul juge de ce qu'Epic accepte dans une île). Repris de la map Escape
//! (`catalog_props.py`, `try_props.py`, `validate_push.py`, octobre 2026).
use crate::mcpdriver::Mcp;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

/// Rangée des props essayés : loin de l'île, un tous les 15 m, dans un dossier à part.
pub const RANG_Y: f64 = -60000.0;
pub const PAS: f64 = 1500.0;
pub const DOSSIER: &str = "POP_Catalogue";

/// Cherche les classes de props dont le nom contient l'un des mots, les pose en rang, les mesure. Les acteurs restent
/// posés (pour les vignettes) : `PY_RETIRER` les enlève ensuite. Une classe qui n'est pas un acteur (préréglage, classe
/// de données) ne se pose pas : elle est ignorée.
pub const PY_SCAN: &str = r#"import unreal, json
A = json.loads(ARGS)
ar = unreal.AssetRegistryHelpers.get_asset_registry()
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
skip = set(A.get('skip', []))
# Dans UEFN, les props de la galerie sont des BlueprintGeneratedClass (nom déjà en _C) ; un projet a des Blueprint.
try:
    f = unreal.ARFilter(package_paths=[A['folder']], recursive_paths=True, class_paths=[unreal.TopLevelAssetPath('/Script/Engine', 'BlueprintGeneratedClass'), unreal.TopLevelAssetPath('/Script/Engine', 'Blueprint')])
except Exception:
    f = unreal.ARFilter(package_paths=[A['folder']], recursive_paths=True, class_names=['BlueprintGeneratedClass', 'Blueprint'])
tous = ar.get_assets(f)
trouves = []
vus = set()
for q in A['queries']:
    ql = q.lower(); n = 0
    for d in tous:
        nom = str(d.asset_name); pkg = str(d.package_name)
        if ql not in nom.lower(): continue
        low = (pkg + '/' + nom).lower()
        if 'device' in low or '/verse' in low or '/_verse' in low: continue
        cls = pkg + '.' + (nom if nom.endswith('_C') else nom + '_C')
        if cls in skip or cls in vus: continue
        vus.add(cls); trouves.append((q, cls)); n += 1
        if n >= A['limit']: break
items = []; ignores = []
for i, (q, cls) in enumerate(trouves):
    x = A['x0'] + i * A['pas']
    try:
        obj = unreal.EditorAssetLibrary.load_asset(cls)
        act = sub.spawn_actor_from_object(obj, unreal.Vector(x, A['y'], 0), unreal.Rotator(0, 0, 0)) if obj is not None else None
    except Exception as e:
        act = None
    if act is None:
        ignores.append(cls); continue
    act.set_actor_label('POP_Catalogue_' + str(i)); act.set_folder_path(A['dossier'])
    o, e = act.get_actor_bounds(False)
    mn = [o.x - e.x - x, o.y - e.y - A['y'], o.z - e.z]
    mx = [o.x + e.x - x, o.y + e.y - A['y'], o.z + e.z]
    items.append({'query': q, 'class': cls, 'path': act.get_path_name(), 'x': x, 'min': [round(v, 1) for v in mn], 'max': [round(v, 1) for v in mx]})
print('SCAN=' + json.dumps({'version': unreal.SystemLibrary.get_engine_version(), 'items': items, 'ignored': ignores}))
"#;

/// Pose les classes à valider en rang ; rend leur acteur et leur label (le journal d'UEFN nomme l'acteur fautif).
pub const PY_POSER_ESSAIS: &str = r#"import unreal, json
A = json.loads(ARGS)
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
out = []
for i, cls in enumerate(A['classes']):
    x = A['x0'] + i * A['pas']
    try:
        obj = unreal.EditorAssetLibrary.load_asset(cls)
        act = sub.spawn_actor_from_object(obj, unreal.Vector(x, A['y'], 0), unreal.Rotator(0, 0, 0)) if obj is not None else None
    except Exception:
        act = None
    if act is None:
        out.append({'class': cls, 'path': None, 'label': None}); continue
    label = 'POP_Essai_' + str(i)
    act.set_actor_label(label); act.set_folder_path(A['dossier'])
    out.append({'class': cls, 'path': act.get_path_name(), 'label': label})
print('POSES=' + json.dumps(out))
print('VERSION=' + json.dumps(unreal.SystemLibrary.get_engine_version()))
"#;

/// Retire les acteurs posés pour le scan ou l'essai.
pub const PY_RETIRER: &str = r#"import unreal, json
P = set(json.loads(ARGS))
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
n = 0
for a in sub.get_all_level_actors():
    if a.get_path_name() in P:
        sub.destroy_actor(a); n += 1
print('RETIRES=' + str(n))
"#;

/// Ligne `PREFIXE=…` (la dernière) d'une sortie Python, lue en JSON.
pub fn ligne(out: &str, prefixe: &str) -> Result<Value> {
    out.lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix(prefixe))
        .and_then(|l| serde_json::from_str(l).ok())
        .ok_or_else(|| anyhow!("réponse d'UEFN illisible : {}", out.trim()))
}

/// Pose de la vignette d'un prop posé à `x` sur la rangée, de bornes `min`/`max` autour de son pivot : vue de trois
/// quarts face au prop, cadrée sur sa taille (recul = plus grande taille × 0,9 + 80 cm ; caméra 15° au-dessus, visée sur le centre).
pub fn pose_vignette(item: &Value) -> (Value, Value) {
    let v = |k: &str, i: usize| item[k][i].as_f64().unwrap_or(0.0);
    let taille = (0..3)
        .map(|i| v("max", i) - v("min", i))
        .fold(0.0, f64::max);
    let recul = taille * 0.9 + 80.0;
    let x = item["x"].as_f64().unwrap_or(0.0);
    let cx = x + (v("min", 0) + v("max", 0)) / 2.0;
    let cy = RANG_Y + (v("min", 1) + v("max", 1)) / 2.0;
    let cz = (v("min", 2) + v("max", 2)) / 2.0;
    (
        json!([cx - recul * 0.7, cy - recul * 0.7, cz + recul * 0.27]),
        json!([-15.0, 45.0, 0.0]),
    )
}

/// Journal de l'éditeur UEFN, où la validation d'un envoi écrit ses refus.
pub fn journal_uefn() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| {
        std::path::PathBuf::from(d).join("UnrealEditorFortnite/Saved/Logs/UnrealEditorFortnite.log")
    })
}

/// Refus de validation dans un morceau du journal d'UEFN : (assets refusés, labels des acteurs qui les référencent).
/// Lignes réelles : « Disallowed reference to /Game/…, » et « UEFNValidation: Error: \t <acteur> (… ».
pub fn refus(journal: &str) -> (Vec<String>, Vec<String>) {
    let mut assets = vec![];
    let mut acteurs = vec![];
    for l in journal.lines() {
        if let Some(i) = l.find("Disallowed reference to ") {
            let reste = &l[i + "Disallowed reference to ".len()..];
            let a: String = reste
                .chars()
                .take_while(|c| *c != ',' && !c.is_whitespace())
                .collect();
            if !a.is_empty() && !assets.contains(&a) {
                assets.push(a);
            }
        }
        if let Some(i) = l.find("UEFNValidation: Error:") {
            let reste = l[i + "UEFNValidation: Error:".len()..].trim_start();
            if let Some((nom, _)) = reste.split_once(" (") {
                let nom = nom.trim().to_string();
                if !nom.is_empty() && !acteurs.contains(&nom) {
                    acteurs.push(nom);
                }
            }
        }
    }
    (assets, acteurs)
}

/// Ferme la fenêtre « Unable to Refresh » que laisse un envoi refusé : tant qu'elle est ouverte, plus aucun appel MCP ne
/// répond. Rend le nombre de fenêtres fermées.
#[cfg(windows)]
pub fn fermer_refus() -> usize {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, PostMessageW, WM_CLOSE,
    };
    unsafe extern "system" fn visite(hwnd: HWND, l: LPARAM) -> i32 {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), 256) };
        if n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == "Unable to Refresh" {
            unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
            let compte = l as *mut usize;
            unsafe { *compte += 1 };
        }
        1
    }
    let mut n: usize = 0;
    unsafe { EnumWindows(Some(visite), &mut n as *mut usize as LPARAM) };
    n
}

#[cfg(not(windows))]
pub fn fermer_refus() -> usize {
    0
}

/// Scan du catalogue (#815) : pose en rang les props trouvés, les mesure, prend une vignette de chacun (envoyée au
/// stockage par les liens signés `thumbs`, dans l'ordre), puis les retire, même en cas d'erreur.
pub async fn scan(m: &mut Mcp, a: &Value) -> Result<Value> {
    let args = json!({
        "queries": a["queries"], "folder": a["folder"].as_str().unwrap_or("/Game"),
        "limit": a["limit"].as_u64().unwrap_or(10), "skip": a["skip"],
        "x0": 0.0, "y": RANG_Y, "pas": PAS, "dossier": DOSSIER,
    });
    let out = m
        .python(&format!(
            "ARGS = {}\n{}",
            serde_json::to_string(&args.to_string())?,
            PY_SCAN
        ))
        .await?;
    let mut r = ligne(&out, "SCAN=")?;
    let poses: Vec<String> = r["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["path"].as_str().map(String::from))
        .collect();
    let urls: Vec<String> = a["thumbs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|u| u.as_str().map(String::from))
        .collect();
    let mut vignettes = vec![];
    let mut erreur = None;
    if let Some(items) = r["items"].as_array() {
        for (item, url) in items.iter().zip(&urls) {
            let (loc, rot) = pose_vignette(item);
            match vignette(m, &loc, &rot, url).await {
                Ok(()) => vignettes.push(true),
                Err(e) => {
                    erreur = Some(format!("{e:#}"));
                    break;
                }
            }
        }
    }
    retirer(m, &poses).await?;
    let n = r["items"].as_array().map(|v| v.len()).unwrap_or(0);
    vignettes.resize(n, false);
    if let Some(items) = r["items"].as_array_mut() {
        for (item, v) in items.iter_mut().zip(&vignettes) {
            item["thumb"] = json!(v);
            if let Some(o) = item.as_object_mut() {
                o.remove("path");
                o.remove("x");
            }
        }
    }
    if let Some(e) = erreur {
        r["thumb_error"] = json!(e);
    }
    Ok(r)
}

/// Une vignette 640 × 480 envoyée au stockage objet.
async fn vignette(m: &mut Mcp, loc: &Value, rot: &Value, url: &str) -> Result<()> {
    if !url.starts_with("https://") {
        bail!("lien d'envoi de la vignette invalide");
    }
    let png = m.capture(loc, rot, 640, 480).await?;
    let r = reqwest::Client::new()
        .put(url)
        .header("content-type", "image/png")
        .body(png)
        .send()
        .await?;
    if !r.status().is_success() {
        bail!("vignette refusée par le stockage ({})", r.status());
    }
    Ok(())
}

async fn retirer(m: &mut Mcp, paths: &[String]) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    m.python(&format!(
        "ARGS = {}\n{}",
        serde_json::to_string(&serde_json::to_string(paths)?)?,
        PY_RETIRER
    ))
    .await?;
    Ok(())
}

/// Validation du catalogue (#815) : pose les classes en rang, fait un envoi en session, lit dans le journal d'UEFN
/// les acteurs refusés (« Disallowed reference »), ferme la fenêtre « Unable to Refresh », puis retire le rang.
pub async fn validate(m: &mut Mcp, a: &Value) -> Result<Value> {
    let args =
        json!({ "classes": a["classes"], "x0": 0.0, "y": RANG_Y, "pas": PAS, "dossier": DOSSIER });
    let out = m
        .python(&format!(
            "ARGS = {}\n{}",
            serde_json::to_string(&args.to_string())?,
            PY_POSER_ESSAIS
        ))
        .await?;
    let poses = ligne(&out, "POSES=")?;
    let chemins: Vec<String> = poses
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["path"].as_str().map(String::from))
        .collect();
    let journal = journal_uefn();
    let debut = journal
        .as_ref()
        .and_then(|j| std::fs::metadata(j).ok())
        .map(|m| m.len())
        .unwrap_or(0);
    let envoi = m.push_session(false).await;
    // Le journal s'écrit juste après l'envoi ; la fenêtre de refus aussi.
    let mut fermees = 0;
    for _ in 0..5 {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        fermees += fermer_refus();
        if fermees > 0 {
            break;
        }
    }
    let lu = journal
        .as_ref()
        .and_then(|j| std::fs::read(j).ok())
        .map(|b| String::from_utf8_lossy(&b[(debut as usize).min(b.len())..]).into_owned())
        .unwrap_or_default();
    let (assets, acteurs) = refus(&lu);
    let retrait = retirer(m, &chemins).await;
    // Sans session de test, rien n'a été jugé : on le dit, sans rien marquer.
    if let Err(e) = &envoi {
        if acteurs.is_empty() {
            retrait?;
            // Juste après « Lancer la session », UEFN refuse l'envoi le temps que la session finisse de charger.
            if format!("{e:#}").contains("not currently available") {
                bail!("envoi en session impossible : la session de test n'est pas prête (elle se charge encore, ou un envoi est déjà en cours). Réessayez dans une minute.");
            }
            bail!("envoi en session impossible : {e:#}");
        }
    }
    retrait?;
    let resultats: Vec<Value> = poses
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let label = p["label"].as_str().unwrap_or("");
            let allowed = if label.is_empty() {
                Value::Null
            } else {
                json!(!acteurs.iter().any(|a| a == label))
            };
            json!({ "class": p["class"], "allowed": allowed, "placed": !label.is_empty() })
        })
        .collect();
    Ok(json!({
        "results": resultats,
        "refused_refs": assets,
        "push_ok": envoi.is_ok(),
        "dialog_closed": fermees,
        "log_read": journal.is_some() && !lu.is_empty(),
        "version": ligne(&out, "VERSION=").unwrap_or(Value::Null),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_les_refus_du_journal() {
        let j = "[2026.10.23-14.02.11:120][  0]UEFNValidation: Error: Disallowed reference to /Game/Environments/Asteria/Sets/X/Meshes/SM_A.SM_A, referenced by\n\
                 [2026.10.23-14.02.11:121][  0]UEFNValidation: Error: \t POP_Essai_3 (/Game/Maps/Level.Level:PersistentLevel.BP_A_C_1)\n\
                 [2026.10.23-14.02.11:122][  0]UEFNValidation: Error: Disallowed reference to /Game/Environments/Asteria/Sets/X/Meshes/SM_A.SM_A, referenced by\n\
                 LogTemp: autre ligne";
        let (a, b) = refus(j);
        assert_eq!(
            a,
            vec!["/Game/Environments/Asteria/Sets/X/Meshes/SM_A.SM_A"]
        );
        assert!(b.contains(&"POP_Essai_3".to_string()));
    }

    #[test]
    fn vignette_face_au_prop() {
        let item = json!({ "x": 1500.0, "min": [-100.0, -50.0, 0.0], "max": [100.0, 50.0, 200.0] });
        let (loc, rot) = pose_vignette(&item);
        // Taille 200 : recul 260 ; caméra au sud-ouest, au-dessus du centre.
        assert!((loc[0].as_f64().unwrap() - (1500.0 - 182.0)).abs() < 0.01);
        assert!((loc[2].as_f64().unwrap() - (100.0 + 70.2)).abs() < 0.01);
        assert_eq!(rot, json!([-15.0, 45.0, 0.0]));
    }
    /// Sur le vrai UEFN de ce PC (ignoré par défaut) : `cargo test vrai_uefn -- --ignored --nocapture`, avec
    /// `POP_ESSAI` = mots à chercher (« Bench,Lamp ») et `POP_VALIDER=1` pour faire aussi l'envoi en session.
    #[tokio::test]
    #[ignore]
    async fn vrai_uefn() {
        let url = crate::mcpdriver::find_url(None, std::path::Path::new("."));
        let mut m = Mcp::new(url, Default::default());
        m.connect_with(true).await.unwrap();
        let projet = m.python("import unreal
print('PROJET=' + unreal.Paths.get_project_file_path() + '|' + str(unreal.EditorLevelLibrary.get_editor_world().get_name()))").await.unwrap();
        println!("{}", projet.trim());
        let mots: Vec<String> = std::env::var("POP_ESSAI")
            .unwrap_or("Bench".into())
            .split(',')
            .map(String::from)
            .collect();
        let r = scan(&mut m, &json!({ "queries": mots, "limit": 3, "skip": [] }))
            .await
            .unwrap();
        println!("{}", serde_json::to_string_pretty(&r).unwrap());
        let items = r["items"].as_array().unwrap();
        assert!(!items.is_empty());
        for it in items {
            assert!(it["max"][2].as_f64().unwrap() > it["min"][2].as_f64().unwrap());
            assert!(it.get("path").is_none());
        }
        let reste = m.python("import unreal
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
print('RESTE=' + str(sum(1 for a in sub.get_all_level_actors() if a.get_actor_label().startswith('POP_Catalogue') or a.get_actor_label().startswith('POP_Essai'))))").await.unwrap();
        println!("{}", reste.trim());
        assert!(
            reste.contains("RESTE=0"),
            "acteurs d'essai restés dans le niveau"
        );
        if std::env::var("POP_VALIDER").as_deref() == Ok("1") {
            let mut classes: Vec<Value> = items.iter().map(|i| i["class"].clone()).collect();
            // `POP_REFUS` : une classe que l'envoi doit refuser (une des « refuse » de la graine d'Escape).
            let refus_attendu = std::env::var("POP_REFUS").ok();
            if let Some(c) = &refus_attendu {
                classes.push(json!(c));
            }
            let v = validate(&mut m, &json!({ "classes": classes })).await;
            println!("{v:#?}");
            let v = v.unwrap();
            assert!(v["version"].as_str().is_some());
            for r in v["results"].as_array().unwrap() {
                let refuse = refus_attendu.as_deref() == r["class"].as_str();
                assert_eq!(r["allowed"], json!(!refuse), "{}", r["class"]);
            }
            let reste = m.python("import unreal
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
print('RESTE=' + str(sum(1 for a in sub.get_all_level_actors() if a.get_actor_label().startswith('POP_Essai'))))").await.unwrap();
            assert!(reste.contains("RESTE=0"));
        }
    }
    /// Sonde en lecture seule (ignorée) : `POP_PY` = script Python lancé dans l'UEFN de ce PC.
    #[tokio::test]
    #[ignore]
    async fn sonde_registre() {
        let url = crate::mcpdriver::find_url(None, std::path::Path::new("."));
        let mut m = Mcp::new(url, Default::default());
        m.connect_with(true).await.unwrap();
        let code = std::env::var("POP_PY").unwrap();
        println!("{}", m.python(&code).await.unwrap());
    }
    /// Vignette sur le vrai UEFN (ignoré) : pose le premier prop trouvé pour `POP_ESSAI`, enregistre sa vignette dans
    /// le fichier `POP_VIGNETTE`, puis le retire.
    #[tokio::test]
    #[ignore]
    async fn vignette_vrai_uefn() {
        let url = crate::mcpdriver::find_url(None, std::path::Path::new("."));
        let mut m = Mcp::new(url, Default::default());
        m.connect_with(true).await.unwrap();
        let mot = std::env::var("POP_ESSAI").unwrap_or("Bench".into());
        let args = json!({ "queries": [mot], "folder": "/Game", "limit": 1, "skip": [], "x0": 0.0, "y": RANG_Y, "pas": PAS, "dossier": DOSSIER });
        let out = m
            .python(&format!(
                "ARGS = {}\n{}",
                serde_json::to_string(&args.to_string()).unwrap(),
                PY_SCAN
            ))
            .await
            .unwrap();
        let r = ligne(&out, "SCAN=").unwrap();
        let item = &r["items"][0];
        let (loc, rot) = pose_vignette(item);
        let png = m.capture(&loc, &rot, 640, 480).await;
        retirer(&mut m, &[item["path"].as_str().unwrap().to_string()])
            .await
            .unwrap();
        std::fs::write(std::env::var("POP_VIGNETTE").unwrap(), png.unwrap()).unwrap();
        println!("{}", item["class"]);
    }

    /// Validation sur le vrai UEFN (ignorée) : `POP_CLASSES` = classes séparées par des virgules ; il faut une session
    /// de test lancée. Les pièces sont posées loin de l'île, envoyées, puis retirées.
    #[tokio::test]
    #[ignore]
    async fn valider_vrai_uefn() {
        let url = crate::mcpdriver::find_url(None, std::path::Path::new("."));
        let mut m = Mcp::new(url, Default::default());
        m.connect_with(true).await.unwrap();
        let classes: Vec<String> = std::env::var("POP_CLASSES")
            .unwrap()
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        let v = validate(&mut m, &json!({ "classes": classes }))
            .await
            .unwrap();
        println!("{}", serde_json::to_string_pretty(&v).unwrap());
    }
}
