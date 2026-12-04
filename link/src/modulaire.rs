//! Kits modulaires (#817) : le serveur POP calcule les pièces (classe, position, rotation, échelle) ; le relais les pose
//! en un seul script Python, dans une transaction de l'éditeur, puis masque le blockout d'origine sans le supprimer
//! (caché en jeu et dans l'éditeur, sans collision). Tout ou rien : si une pièce échoue, celles déjà posées sont
//! retirées et le blockout reste tel quel. Poser une pièce par appel est bien trop lent (Escape, 28/10).

use crate::mcpdriver::{Mcp, PY_FICHE};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

/// Masque ou réaffiche un acteur du blockout ; `modify()` pour qu'il soit enregistré (#763).
const PY_MASQUER: &str = r#"
def masquer(a, oui):
    a.modify()
    try:
        rc = a.get_editor_property('root_component')
        if rc: rc.modify()
    except Exception: pass
    a.set_actor_hidden_in_game(oui)
    a.set_actor_enable_collision(not oui)
    a.set_is_temporarily_hidden_in_editor(oui)
"#;

/// Pose `ITEMS` et masque `MASQUER`. Les pièces de structure ne sont pas des `creative_prop` : le Verse ne peut pas
/// les verrouiller, on les rend donc indestructibles (sol de la rue cassé pendant un playtest d'Escape, 27/10).
const PY_POSER: &str = r#"
def indestructible(act):
    for k in ('can_be_damaged', 'bCanBeDamaged'):
        try:
            act.set_editor_property(k, False)
            if not act.get_editor_property(k): return True
        except Exception:
            pass
    return False

crees = []
cache = {}
abimables = 0
with unreal.ScopedEditorTransaction('POP kit modulaire'):
    for n, A in enumerate(ITEMS, 1):
        try:
            cls = A['class']
            if cls not in cache:
                cache[cls] = unreal.EditorAssetLibrary.load_asset(cls)
            if cache[cls] is None: raise Exception('pièce introuvable : ' + cls)
            r = A['rotation']
            rot = unreal.Rotator(roll=r[2], pitch=r[0], yaw=r[1])
            act = sub.spawn_actor_from_object(cache[cls], unreal.Vector(*A['location']), rot)
            if act is None: raise Exception('UEFN refuse de poser ' + cls)
            act.modify()
            act.set_actor_location(unreal.Vector(*A['location']), False, False)
            act.set_actor_rotation(rot, False)
            act.set_actor_scale3d(unreal.Vector(*A['scale']))
            act.set_actor_label(A['name'])
            act.set_folder_path(A['folder'])
            if not indestructible(act): abimables += 1
            # Plantes que balles et joueurs traversent (#818 ; plantes de la jungle d'Escape qui arrêtaient les tirs).
            if A.get('collision') is False: act.set_actor_enable_collision(False)
            crees.append(act)
        except Exception as e:
            for a in crees:
                try: sub.destroy_actor(a)
                except Exception: pass
            print('ECHEC=' + str(n) + '|' + str(e))
            crees = None
            break
    masques = []
    if crees is not None:
        par_id = {a.get_path_name(): a for a in sub.get_all_level_actors()}
        for i in MASQUER:
            a = par_id.get(i)
            if a is not None:
                masquer(a, True)
                masques.append(a)
if crees is not None:
    print('LOT=' + json.dumps({'ids': [a.get_path_name() for a in crees], 'hidden': [a.get_path_name() for a in masques], 'damageable': abimables, 'actors': [fiche(a) for a in crees + masques]}))
"#;

/// Annulation : retire les pièces posées et réaffiche le blockout, en une transaction.
const PY_DEFAIRE: &str = r#"
par_id = {a.get_path_name(): a for a in sub.get_all_level_actors()}
retires, montres = [], []
with unreal.ScopedEditorTransaction('POP kit modulaire (annulation)'):
    for i in IDS:
        a = par_id.get(i)
        if a is not None:
            sub.destroy_actor(a)
            retires.append(i)
    for i in MONTRER:
        a = par_id.get(i)
        if a is not None:
            masquer(a, False)
            montres.append(a)
print('DEFAIT=' + json.dumps({'removed': retires, 'actors': [fiche(a) for a in montres]}))
"#;

fn liste(v: &Value) -> Result<String> {
    Ok(serde_json::to_string(&serde_json::to_string(
        v.as_array().unwrap_or(&vec![]),
    )?)?)
}

fn ligne(out: &str, prefixe: &str) -> Option<Value> {
    out.lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix(prefixe))
        .and_then(|l| serde_json::from_str(l).ok())
}

/// `modular_build` : pose `items` et masque `hide` ; rend les acteurs créés et les fiches de tout ce qui a changé.
pub async fn poser(m: &mut Mcp, a: &Value) -> Result<Value> {
    let code = format!(
        "{PY_FICHE}\n{PY_MASQUER}\nITEMS = json.loads({})\nMASQUER = json.loads({})\n{PY_POSER}",
        liste(&a["items"])?,
        liste(&a["hide"])?
    );
    let out = m.python(&code).await?;
    if let Some(e) = out.lines().find_map(|l| l.trim().strip_prefix("ECHEC=")) {
        let (n, msg) = e.split_once('|').unwrap_or(("?", e));
        bail!("Kit modulaire arrêté à la pièce {n} : {msg} (rien n'est resté posé, le blockout est intact)");
    }
    let v = ligne(&out, "LOT=")
        .ok_or_else(|| anyhow!("UEFN n'a pas confirmé la pose : {}", out.trim()))?;
    Ok(json!({
        "created_ids": v["ids"],
        "hidden": v["hidden"],
        "damageable": v["damageable"],
        "changed": v["actors"],
        "removed": [],
    }))
}

/// `modular_undo` : retire les pièces `ids` et réaffiche les volumes `show`.
pub async fn defaire(m: &mut Mcp, a: &Value) -> Result<Value> {
    let code = format!(
        "{PY_FICHE}\n{PY_MASQUER}\nIDS = json.loads({})\nMONTRER = json.loads({})\n{PY_DEFAIRE}",
        liste(&a["ids"])?,
        liste(&a["show"])?
    );
    let out = m.python(&code).await?;
    let v = ligne(&out, "DEFAIT=")
        .ok_or_else(|| anyhow!("UEFN n'a pas confirmé l'annulation : {}", out.trim()))?;
    Ok(json!({ "removed": v["removed"], "changed": v["actors"] }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sur le vrai UEFN de ce PC (ignoré) : `POP_KIT` = fichier JSON {items} (le plan de `build_modular`). Pose deux
    /// cubes de blockout à masquer, pose le kit, prend une capture dans `POP_CAPTURE` (facultatif), fait un envoi en
    /// session si `POP_ENVOI=1`, puis annule : pièces retirées, cubes réaffichés, puis cubes supprimés.
    #[tokio::test]
    #[ignore]
    async fn kit_vrai_uefn() {
        let url = crate::mcpdriver::find_url(None, std::path::Path::new("."));
        let mut m = Mcp::new(url, Default::default());
        m.connect_with(true).await.unwrap();
        let mut plan: Value = serde_json::from_str(
            &std::fs::read_to_string(std::env::var("POP_KIT").unwrap()).unwrap(),
        )
        .unwrap();
        let blocs = m
            .python(
                "import unreal, json
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
cube = unreal.EditorAssetLibrary.load_asset('/Engine/BasicShapes/Cube')
ids = []
for i, x in enumerate((500, 1500)):
    a = sub.spawn_actor_from_object(cube, unreal.Vector(x, -59500, 200), unreal.Rotator(0, 0, 0))
    a.set_actor_scale3d(unreal.Vector(10, 10, 4)); a.set_actor_label('POP_Essai_Bloc_' + str(i)); a.set_folder_path('POP_Essai_Kit')
    ids.append(a.get_path_name())
print('BLOCS=' + json.dumps(ids))",
            )
            .await
            .unwrap();
        let blocs = ligne(&blocs, "BLOCS=").unwrap();
        plan["hide"] = blocs.clone();
        let t = std::time::Instant::now();
        let r = poser(&mut m, &plan).await.unwrap();
        println!(
            "posées : {} en {:?}, masqués : {}, abîmables : {}",
            r["created_ids"].as_array().unwrap().len(),
            t.elapsed(),
            r["hidden"].as_array().unwrap().len(),
            r["damageable"]
        );
        assert_eq!(r["hidden"], blocs);
        assert!(r["changed"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| blocs.as_array().unwrap().contains(&f["id"]))
            .all(|f| f["hidden"] == json!(true)));
        // `POP_VUE` = « x,y,z,tangage,lacet » ; par défaut, la scène d'essai d'ArtDeco vue de trois quarts.
        let v: Vec<f64> = std::env::var("POP_VUE")
            .unwrap_or("-900,-61400,1400,-22,44.8".into())
            .split(',')
            .map(|x| x.trim().parse().unwrap())
            .collect();
        let vue = json!({ "loc": [v[0], v[1], v[2]], "rot": [v[3], v[4], 0.0] });
        if let Ok(f) = std::env::var("POP_CAPTURE") {
            let png = m.capture(&vue["loc"], &vue["rot"], 1280, 720).await;
            match png {
                Ok(p) => std::fs::write(f, p).unwrap(),
                Err(e) => println!("capture impossible : {e:#}"),
            }
        }
        // Vue de l'intérieur, face à la cloison et à sa porte (scène d'essai du serveur).
        if let Ok(f) = std::env::var("POP_CAPTURE_INTERIEUR") {
            if let Ok(p) = m
                .capture(
                    &json!([150.0, -59232.0, 170.0]),
                    &json!([0.0, 0.0, 0.0]),
                    1280,
                    720,
                )
                .await
            {
                std::fs::write(f, p).unwrap();
            }
        }
        // Seconde vue (`POP_VUE2` = « x,y,z,tangage,lacet » → `POP_CAPTURE2`) et fiches des acteurs posés
        // (`POP_FICHES`, pour l'audit d'habillage, #820).
        if let (Ok(v2), Ok(f)) = (std::env::var("POP_VUE2"), std::env::var("POP_CAPTURE2")) {
            let v: Vec<f64> = v2.split(',').map(|x| x.trim().parse().unwrap()).collect();
            match m
                .capture(
                    &json!([v[0], v[1], v[2]]),
                    &json!([v[3], v[4], 0.0]),
                    1280,
                    720,
                )
                .await
            {
                Ok(p) => std::fs::write(f, p).unwrap(),
                Err(e) => println!("capture 2 impossible : {e:#}"),
            }
        }
        if let Ok(f) = std::env::var("POP_FICHES") {
            std::fs::write(f, r["changed"].to_string()).unwrap();
        }
        if std::env::var("POP_ENVOI").as_deref() == Ok("1") {
            let e = m.push_session(false).await;
            println!("envoi en session : {e:?}");
        }
        let d = defaire(
            &mut m,
            &json!({ "ids": r["created_ids"], "show": r["hidden"] }),
        )
        .await
        .unwrap();
        assert_eq!(
            d["removed"].as_array().unwrap().len(),
            r["created_ids"].as_array().unwrap().len()
        );
        assert!(d["changed"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["hidden"] == json!(false)));
        println!(
            "annulé : {} retirées, {} réaffichés",
            d["removed"].as_array().unwrap().len(),
            d["changed"].as_array().unwrap().len()
        );
        let reste = m
            .python(&format!(
                "import unreal, json
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
B = set(json.loads({}))
for a in sub.get_all_level_actors():
    if a.get_path_name() in B: sub.destroy_actor(a)
print('RESTE=' + str(sum(1 for a in sub.get_all_level_actors() if str(a.get_folder_path()).startswith('POP_Essai'))))",
                serde_json::to_string(&blocs.to_string()).unwrap()
            ))
            .await
            .unwrap();
        println!("{}", reste.trim());
        assert!(reste.contains("RESTE=0"));
    }
}
