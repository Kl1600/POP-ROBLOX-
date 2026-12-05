//! Blockout d'après le plan validé (#816) : sols des zones colorés par usage, murs, chemins, repères, apparitions et
//! objectifs, en blocs de couleur (#667), posés d'un coup (`mesh_lot`) et annulables en bloc. Rien n'est inventé en
//! dehors du plan, et rien ne se construit tant que l'humain n'a pas validé la version du plan dans POP.
use crate::{error::AppError, AppState};
use serde_json::{json, Value};

/// Dossier du niveau où va le blockout du plan.
pub const DOSSIER: &str = "Blockout/Plan";

/// Rôle de couleur du blockout (palette de la compétence blockout) pour un usage de zone.
pub fn role_usage(u: &str) -> &'static str {
    match u {
        "jardin" => "vegetation",
        "rue" | "chemin" => "chemin",
        "base" => "equipe-a",
        "point-de-vue" | "escalier" => "plateforme",
        "repere" => "objectif",
        "eau" => "eau",
        "vide" => "danger",
        _ => "sol",
    }
}

fn refus(m: impl Into<String>) -> AppError {
    AppError::BadRequest(m.into())
}

/// Les blocs du plan : forme, position, rotation, échelle, couleur, nom, dossier (formes de base d'1 m de côté, pivot
/// au centre). Rend aussi les approximations faites (polygone posé selon son emprise).
pub fn blocs(plan: &Value) -> (Vec<Value>, Vec<String>) {
    let mut out = vec![];
    let mut notes = vec![];
    let etages = plan["floors"].as_array().cloned().unwrap_or_default();
    for o in plan["objects"].as_array().into_iter().flatten() {
        let Some(e) = etages.iter().find(|f| f["id"] == o["floor_id"]) else {
            continue;
        };
        let z = e["z_min"].as_f64().unwrap_or(0.0);
        let hauteur = (e["z_max"].as_f64().unwrap_or(400.0) - z).clamp(200.0, 2000.0);
        let f = |k: &str| o[k].as_f64().unwrap_or(0.0);
        let nom = o["name"].as_str().unwrap_or("").trim().to_string();
        let id = o["id"].as_i64().unwrap_or(0);
        let titre = |quoi: &str| {
            if nom.is_empty() {
                format!("Plan · {quoi} {id}")
            } else {
                format!("Plan · {nom}")
            }
        };
        let pts: Vec<(f64, f64)> = o["points"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
            .collect();
        let mut bloc =
            |shape: &str, loc: [f64; 3], yaw: f64, sc: [f64; 3], couleur: &str, n: String| {
                out.push(json!({
                    "shape": shape, "location": loc, "rotation": [0.0, yaw, 0.0], "scale": sc,
                    "color": couleur, "name": n, "folder": DOSSIER,
                }));
            };
        let usage = o["usage"].as_str().unwrap_or("");
        match o["kind"].as_str().unwrap_or("") {
            "zone" => {
                // Dalle de 20 cm sous le niveau de l'étage ; un escalier ou un point de vue monte d'un étage.
                let (w, h) = (f("w").max(50.0), f("h").max(50.0));
                let haut = matches!(usage, "escalier" | "point-de-vue");
                let ep = if haut { hauteur.min(384.0) } else { 20.0 };
                let zc = if haut { z + ep / 2.0 } else { z - 10.0 };
                bloc(
                    "cube",
                    [f("x"), f("y"), zc],
                    f("rotation"),
                    [w / 100.0, h / 100.0, ep / 100.0],
                    role_usage(usage),
                    titre("zone"),
                );
            }
            "cercle" => {
                let d = f("w").max(50.0);
                bloc(
                    "cylindre",
                    [f("x"), f("y"), z - 10.0],
                    0.0,
                    [d / 100.0, d / 100.0, 0.2],
                    role_usage(usage),
                    titre("cercle"),
                );
            }
            "polygone" if pts.len() >= 3 => {
                let (x0, x1) = (
                    pts.iter().map(|p| p.0).fold(f64::MAX, f64::min),
                    pts.iter().map(|p| p.0).fold(f64::MIN, f64::max),
                );
                let (y0, y1) = (
                    pts.iter().map(|p| p.1).fold(f64::MAX, f64::min),
                    pts.iter().map(|p| p.1).fold(f64::MIN, f64::max),
                );
                bloc(
                    "cube",
                    [(x0 + x1) / 2.0, (y0 + y1) / 2.0, z - 10.0],
                    0.0,
                    [(x1 - x0) / 100.0, (y1 - y0) / 100.0, 0.2],
                    role_usage(usage),
                    titre("polygone"),
                );
                notes.push(format!(
                    "« {} » : polygone posé selon son emprise (rectangle).",
                    if nom.is_empty() {
                        id.to_string()
                    } else {
                        nom.clone()
                    }
                ));
            }
            k @ ("chemin" | "mur") => {
                for (i, w) in pts.windows(2).enumerate() {
                    let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
                    let l = (dx * dx + dy * dy).sqrt();
                    if l < 1.0 {
                        continue;
                    }
                    let yaw = dy.atan2(dx).to_degrees();
                    let (cx, cy) = ((w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0);
                    if k == "mur" {
                        bloc(
                            "cube",
                            [cx, cy, z + hauteur.min(384.0) / 2.0],
                            yaw,
                            [l / 100.0, 0.4, hauteur.min(384.0) / 100.0],
                            "mur",
                            format!("{} {}", titre("mur"), i + 1),
                        );
                    } else {
                        bloc(
                            "cube",
                            [cx, cy, z + 1.0],
                            yaw,
                            [l / 100.0, 3.0, 0.04],
                            "chemin",
                            format!("{} {}", titre("chemin"), i + 1),
                        );
                    }
                }
            }
            "appareil" => {
                let d = o["device"].as_str().unwrap_or("");
                let (forme, sc, couleur, dz) = match d {
                    "apparition" => ("cylindre", [1.0, 1.0, 0.2], "equipe-a", 10.0),
                    "objectif" => ("cylindre", [1.5, 1.5, 2.0], "objectif", 100.0),
                    "porte" => continue,
                    _ => ("cube", [1.0, 1.0, 1.0], "interactif", 50.0),
                };
                bloc(
                    forme,
                    [f("x"), f("y"), z + dz],
                    0.0,
                    sc,
                    couleur,
                    titre(if d.is_empty() { "appareil" } else { d }),
                );
            }
            _ => {}
        }
        // Un repère se voit de loin : une colonne de 6 m au centre de sa zone.
        if (o["landmark"].as_bool() == Some(true) || o["landmark"].as_i64() == Some(1))
            && o["kind"] != "appareil"
        {
            let (cx, cy) = if pts.is_empty() {
                (f("x"), f("y"))
            } else {
                (
                    pts.iter().map(|p| p.0).sum::<f64>() / pts.len() as f64,
                    pts.iter().map(|p| p.1).sum::<f64>() / pts.len() as f64,
                )
            };
            out.push(json!({
                "shape": "cylindre", "location": [cx, cy, z + 300.0], "rotation": [0.0, 0.0, 0.0], "scale": [2.0, 2.0, 6.0],
                "color": "objectif", "name": format!("Plan · repère {}", if nom.is_empty() { id.to_string() } else { nom.clone() }), "folder": DOSSIER,
            }));
        }
    }
    (out, notes)
}

/// Refuse un plan que l'humain n'a pas validé dans sa version actuelle (blockout, terrain #854).
pub fn exiger_valide(plan: &Value) -> Result<(), AppError> {
    let v = &plan["validated"];
    if v.is_null() {
        return Err(refus("Plan pas encore validé : montrez-le à votre humain (render_plan) et corrigez-le avec lui (edit_plan). Il le valide dans POP Roblox (Plan 2D → « Valider le plan ») ; ensuite seulement, blockout_from_plan le construit. Dessiner coûte des minutes, reconstruire coûte des heures."));
    }
    if v["current"] != json!(true) {
        return Err(refus(format!(
            "Le plan a changé depuis sa validation (version validée {} par {}, version actuelle {}) : faites valider la nouvelle version par votre humain dans POP Roblox (Plan 2D → « Valider le plan »).",
            v["version"].as_str().unwrap_or("?"),
            v["by"].as_str().unwrap_or("?"),
            plan["version"].as_str().unwrap_or("?")
        )));
    }
    Ok(())
}

/// `blockout_from_plan` : refuse un plan que l'humain n'a pas validé dans sa version actuelle, sinon rend les blocs.
pub async fn preparer(st: &AppState, mid: i64) -> Result<(Vec<Value>, Vec<String>), AppError> {
    let plan = crate::plan2d::plan(st, mid).await?;
    exiger_valide(&plan)?;
    let (b, notes) = blocs(&plan);
    if b.is_empty() {
        return Err(refus(
            "Le plan validé ne contient rien à construire (zones, murs, chemins ou appareils).",
        ));
    }
    if b.len() > 600 {
        return Err(refus(format!(
            "{} blocs : c'est plus que les 600 posables en une fois ; découpez le plan par étage.",
            b.len()
        )));
    }
    Ok((b, notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_blocs_suivent_le_plan() {
        let mut p = crate::plan_image::tests::plan_d_essai();
        let (b, notes) = blocs(&p);
        assert!(notes.is_empty());
        let nom = |n: &str| b.iter().find(|x| x["name"] == n).cloned().unwrap();
        let place = nom("Plan · Place");
        assert_eq!(place["color"], "sol");
        assert_eq!(place["scale"], json!([20.48, 20.48, 0.2]));
        assert_eq!(nom("Plan · Escalier")["color"], "plateforme");
        assert_eq!(nom("Plan · Fontaine")["shape"], "cylindre");
        assert!(b.iter().any(|x| x["name"] == "Plan · repère Fontaine"));
        let mur = b.iter().find(|x| x["color"] == "mur").unwrap();
        // Mur de x = 0 à 2048 le long de y = 2048 : 20,48 m de long, au milieu.
        assert_eq!(mur["location"][0], json!(1024.0));
        assert_eq!(mur["scale"][0], json!(20.48));
        assert!(b.iter().any(|x| x["color"] == "equipe-a"));
        assert!(b
            .iter()
            .any(|x| x["color"] == "objectif" && x["shape"] == "cylindre"));
        // La mezzanine est à l'étage : son bloc part de z = 384.
        let mezz = nom("Plan · Mezzanine");
        assert!(mezz["location"][2].as_f64().unwrap() > 384.0);
        p["objects"][0]["kind"] = json!("polygone");
        p["objects"][0]["points"] = json!([[0, 0], [2048, 0], [1024, 2048]]);
        assert_eq!(blocs(&p).1.len(), 1);
    }

    /// Refus tant que l'humain n'a pas validé la version actuelle du plan ; accord après ; refus si le plan change.
    #[tokio::test]
    async fn seul_un_plan_valide_se_construit() {
        let st = crate::test_state().await;
        for q in [
            "INSERT INTO users (id, email, name, password_hash, email_verified_at) VALUES (1, 'a@a.fr', 'Ben', 'x', datetime('now'))",
            "INSERT INTO studios (id, name) VALUES (1, 'S')",
            "INSERT INTO memberships (studio_id, user_id, role) VALUES (1, 1, 'owner')",
            "INSERT INTO maps (id, studio_id, name) VALUES (7, 1, 'M')",
        ] {
            sqlx::query(q).execute(&st.db).await.unwrap();
        }
        crate::plan2d::plan(&st, 7).await.unwrap();
        sqlx::query("INSERT INTO plan_objects (map_id, floor_id, kind, name, x, y, w, h, usage) SELECT 7, id, 'zone', 'Place', 0, 0, 1024, 1024, 'place' FROM plan_floors WHERE map_id = 7")
            .execute(&st.db)
            .await
            .unwrap();
        let e = preparer(&st, 7).await.unwrap_err().to_string();
        assert!(
            e.contains("pas encore validé") && e.contains("Valider le plan"),
            "{e}"
        );
        let v = crate::plan2d::plan(&st, 7).await.unwrap()["version"]
            .as_str()
            .unwrap()
            .to_string();
        sqlx::query(
            "INSERT INTO plan_validations (map_id, version, validated_by) VALUES (7, ?, 1)",
        )
        .bind(&v)
        .execute(&st.db)
        .await
        .unwrap();
        let (b, _) = preparer(&st, 7).await.unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0]["color"], "sol");
        sqlx::query("UPDATE plan_objects SET w = 2048 WHERE map_id = 7")
            .execute(&st.db)
            .await
            .unwrap();
        let e = preparer(&st, 7).await.unwrap_err().to_string();
        assert!(
            e.contains("a changé depuis sa validation") && e.contains("Ben"),
            "{e}"
        );
    }

    /// Écrit dans `POP_BLOCS` les blocs du plan d'essai, décalés à 600 m au sud de l'île et sans couleur (pour le test
    /// du relais sur le vrai UEFN, sans créer de matériau dans le projet).
    #[test]
    #[ignore]
    fn blocs_du_plan_d_essai() {
        let (mut b, _) = blocs(&crate::plan_image::tests::plan_d_essai());
        for x in b.iter_mut() {
            x["location"][1] = json!(x["location"][1].as_f64().unwrap() - 60000.0);
            x["mesh"] = json!(if x["shape"] == "cube" {
                "/Engine/BasicShapes/Cube"
            } else {
                "/Engine/BasicShapes/Cylinder"
            });
            x["folder"] = json!("POP_Essai_Plan");
            if let Some(o) = x.as_object_mut() {
                o.remove("color");
                o.remove("shape");
            }
        }
        std::fs::write(std::env::var("POP_BLOCS").unwrap(), json!(b).to_string()).unwrap();
        println!("{} blocs", b.len());
    }
}
