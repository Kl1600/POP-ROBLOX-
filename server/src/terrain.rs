//! Terrain peint d'après le plan validé (#854) : chaque zone du plan reçoit la couche de terrain de son usage (gravier
//! pour une place, goudron pour une rue…), les chemins la leur, avec des bords adoucis. Le serveur calcule une image
//! par couche (RVB = 255 là où la couche est choisie, alpha = intensité) ; le relais la mélange avec le terrain actuel
//! et sauvegarde d'abord chaque couche : l'annulation remet le terrain à l'identique.

use crate::error::AppError;
use base64::Engine;
use serde_json::{json, Map, Value};

/// Couches par défaut, nommées comme celles du matériau de terrain d'UEFN (Apollo : Layer1 terre battue, Layer2 terre
/// brune, Layer3 sable clair, Layer4 goudron, Layer5 herbe mêlée de terre, Layer6 gravier ; sans peinture : herbe).
/// Jardin, parc et usages sans sol propre gardent l'herbe.
pub const COUCHE_PAR_USAGE: &[(&str, &str)] = &[
    ("place", "Layer6"),
    ("base", "Layer6"),
    ("rue", "Layer4"),
    ("chemin", "Layer1"),
    ("point-de-vue", "Layer1"),
    ("arene", "Layer2"),
];

/// Demi-largeur d'un chemin du plan (3 m de large, comme au blockout).
const DEMI_CHEMIN: f64 = 150.0;

fn refus(m: impl Into<String>) -> AppError {
    AppError::Conflict(m.into())
}

/// Une forme du plan à peindre : distance signée (cm, négative dedans) et couche.
enum Forme {
    /// Rectangle tourné : centre, demi-côtés, rotation (degrés).
    Rect(f64, f64, f64, f64, f64),
    Cercle(f64, f64, f64),
    Polygone(Vec<(f64, f64)>),
    /// Polyligne et demi-largeur.
    Trait(Vec<(f64, f64)>, f64),
}

fn dist_segment(px: f64, py: f64, a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = (dx * dx + dy * dy).max(1e-6);
    let t = (((px - a.0) * dx + (py - a.1) * dy) / l2).clamp(0.0, 1.0);
    ((px - a.0 - t * dx).powi(2) + (py - a.1 - t * dy).powi(2)).sqrt()
}

impl Forme {
    fn distance(&self, x: f64, y: f64) -> f64 {
        match self {
            Forme::Rect(cx, cy, du, dv, rot) => {
                let (s, c) = rot.to_radians().sin_cos();
                let (dx, dy) = (x - cx, y - cy);
                let (u, v) = (dx * c + dy * s, -dx * s + dy * c);
                let (qx, qy) = (u.abs() - du, v.abs() - dv);
                (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0)
            }
            Forme::Cercle(cx, cy, r) => ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r,
            Forme::Polygone(p) => {
                let mut d = f64::MAX;
                let mut dedans = false;
                for i in 0..p.len() {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    d = d.min(dist_segment(x, y, a, b));
                    if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1) {
                        dedans = !dedans;
                    }
                }
                if dedans {
                    -d
                } else {
                    d
                }
            }
            Forme::Trait(p, demi) => {
                p.windows(2)
                    .map(|w| dist_segment(x, y, w[0], w[1]))
                    .fold(f64::MAX, f64::min)
                    - demi
            }
        }
    }

    /// Emprise (min x, min y, max x, max y), marge comprise.
    fn emprise(&self, marge: f64) -> [f64; 4] {
        let pts: Vec<(f64, f64)> = match self {
            Forme::Rect(cx, cy, du, dv, rot) => {
                let (s, c) = rot.to_radians().sin_cos();
                let (hx, hy) = (du * c.abs() + dv * s.abs(), du * s.abs() + dv * c.abs());
                vec![(cx - hx, cy - hy), (cx + hx, cy + hy)]
            }
            Forme::Cercle(cx, cy, r) => vec![(cx - r, cy - r), (cx + r, cy + r)],
            Forme::Polygone(p) => p.clone(),
            Forme::Trait(p, demi) => p
                .iter()
                .flat_map(|q| [(q.0 - demi, q.1 - demi), (q.0 + demi, q.1 + demi)])
                .collect(),
        };
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for (x, y) in pts {
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
        [b[0] - marge, b[1] - marge, b[2] + marge, b[3] + marge]
    }
}

/// Ce qu'on peint : une forme, sa couche, son nom (pour le résumé) et sa priorité (les chemins passent devant).
struct APeindre {
    forme: Forme,
    couche: String,
    nom: String,
    chemin: bool,
}

/// Le terrain décrit par le relais (`terrain_info`).
pub struct Terrain {
    pub ox: f64,
    pub oy: f64,
    pub pas: f64,
    pub n: usize,
    pub couches: Vec<String>,
}

impl Terrain {
    pub fn depuis(v: &Value) -> Result<Terrain, AppError> {
        let n = v["n"].as_u64().unwrap_or(0) as usize;
        let pas = v["step"].as_f64().unwrap_or(0.0);
        if !(2..=8192).contains(&n) || pas <= 0.0 {
            return Err(refus("Terrain illisible : UEFN n'a pas donné sa taille."));
        }
        Ok(Terrain {
            ox: v["origin"][0].as_f64().unwrap_or(0.0),
            oy: v["origin"][1].as_f64().unwrap_or(0.0),
            pas,
            n,
            couches: v["layers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str().map(String::from))
                .collect(),
        })
    }
}

/// Résultat du calcul : une image PNG (base64) par couche du terrain, la surface peinte par couche (m²) et des notes.
pub struct Peinture {
    pub images: Map<String, Value>,
    pub surfaces: Map<String, Value>,
    pub zones: Vec<String>,
    pub notes: Vec<String>,
}

/// Formes du plan (rez-de-chaussée seulement : le terrain est au sol) et leur couche.
fn formes(plan: &Value, a: &Value, t: &Terrain) -> Result<(Vec<APeindre>, Vec<String>), AppError> {
    let mut table: Vec<(String, String)> = COUCHE_PAR_USAGE
        .iter()
        .map(|(u, c)| (u.to_string(), c.to_string()))
        .collect();
    for (u, c) in a["layers"].as_object().into_iter().flatten() {
        let c = c.as_str().unwrap_or("").trim().to_string();
        table.retain(|x| x.0 != *u);
        if !c.is_empty() {
            table.push((u.clone(), c));
        }
    }
    let couche_de = |usage: &str| table.iter().find(|x| x.0 == usage).map(|x| x.1.clone());
    let sol = plan["floors"]
        .as_array()
        .into_iter()
        .flatten()
        .min_by(|a, b| {
            a["z_min"]
                .as_f64()
                .unwrap_or(0.0)
                .total_cmp(&b["z_min"].as_f64().unwrap_or(0.0))
        })
        .map(|e| e["id"].clone())
        .unwrap_or(Value::Null);
    let voulues: Option<Vec<i64>> = a["zone_ids"]
        .as_array()
        .map(|v| v.iter().filter_map(|x| x.as_i64()).collect());
    let objets = plan["objects"].as_array().cloned().unwrap_or_default();
    if let Some(v) = &voulues {
        for id in v {
            if !objets.iter().any(|o| o["id"].as_i64() == Some(*id)) {
                return Err(refus(format!(
                    "Zone {id} introuvable dans le plan (get_plan)."
                )));
            }
        }
    }
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let f = |o: &Value, k: &str| o[k].as_f64().unwrap_or(0.0);
    for o in &objets {
        let id = o["id"].as_i64().unwrap_or(0);
        if let Some(v) = &voulues {
            if !v.contains(&id) {
                continue;
            }
        }
        let nom = o["name"]
            .as_str()
            .filter(|n| !n.trim().is_empty())
            .map(String::from)
            .unwrap_or_else(|| format!("{} {id}", o["kind"].as_str().unwrap_or("objet")));
        if !o["floor_id"].is_null() && o["floor_id"] != sol {
            if voulues.is_some() {
                notes.push(format!(
                    "« {nom} » n'est pas au rez-de-chaussée : le terrain ne la concerne pas."
                ));
            }
            continue;
        }
        let pts: Vec<(f64, f64)> = o["points"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
            .collect();
        let kind = o["kind"].as_str().unwrap_or("");
        let usage = if kind == "chemin" {
            "chemin"
        } else {
            o["usage"].as_str().unwrap_or("")
        };
        let forme = match kind {
            "zone" => Forme::Rect(
                f(o, "x"),
                f(o, "y"),
                f(o, "w") / 2.0,
                f(o, "h") / 2.0,
                f(o, "rotation"),
            ),
            "cercle" => Forme::Cercle(f(o, "x"), f(o, "y"), f(o, "w") / 2.0),
            "polygone" if pts.len() >= 3 => Forme::Polygone(pts),
            "chemin" if pts.len() >= 2 => Forme::Trait(pts, DEMI_CHEMIN),
            _ => {
                if voulues.is_some() {
                    notes.push(format!(
                        "« {nom} » n'est pas une zone ni un chemin : ignorée."
                    ));
                }
                continue;
            }
        };
        let Some(couche) = couche_de(usage) else {
            if voulues.is_some() {
                notes.push(format!(
                    "« {nom} » ({}) garde le sol du terrain : pas de couche pour cet usage (donnez layers {{\"{}\": \"LayerN\"}}).",
                    if usage.is_empty() { "sans usage" } else { usage },
                    if usage.is_empty() { "usage" } else { usage }
                ));
            }
            continue;
        };
        if !t.couches.contains(&couche) {
            return Err(refus(format!(
                "La couche « {couche} » (pour « {usage} ») n'existe pas sur ce terrain. Couches peignables : {}. Donnez layers {{\"{usage}\": \"…\"}}, ou demandez à votre humain de créer la fiche de la couche dans UEFN (mode Landscape → Paint → « + » sur la couche, puis Save All).",
                if t.couches.is_empty() {
                    "aucune".to_string()
                } else {
                    t.couches.join(", ")
                }
            )));
        }
        out.push(APeindre {
            forme,
            couche,
            nom,
            chemin: kind == "chemin" || matches!(usage, "rue" | "chemin"),
        });
    }
    Ok((out, notes))
}

/// Calcule les images des couches. `soft` : largeur du fondu des bords, en cm.
fn rasteriser(formes: &[APeindre], t: &Terrain, soft: f64) -> Result<Peinture, AppError> {
    let n = t.n;
    // Par point : (intensité, index de la forme retenue).
    let mut alpha = vec![0f32; n * n];
    let mut choix = vec![usize::MAX; n * n];
    let mut prio = vec![false; n * n];
    let mut notes = Vec::new();
    let mut zones = Vec::new();
    for (k, z) in formes.iter().enumerate() {
        let b = z.forme.emprise(soft / 2.0 + t.pas);
        let i0 = ((b[0] - t.ox) / t.pas).floor().max(0.0) as usize;
        let j0 = ((b[1] - t.oy) / t.pas).floor().max(0.0) as usize;
        let i1 = (((b[2] - t.ox) / t.pas).ceil().max(-1.0) as i64).min(n as i64 - 1);
        let j1 = (((b[3] - t.oy) / t.pas).ceil().max(-1.0) as i64).min(n as i64 - 1);
        if i1 < i0 as i64 || j1 < j0 as i64 {
            notes.push(format!(
                "« {} » est hors du terrain : rien à peindre.",
                z.nom
            ));
            continue;
        }
        zones.push(z.nom.clone());
        for j in j0..=j1 as usize {
            for i in i0..=i1 as usize {
                let (x, y) = (t.ox + i as f64 * t.pas, t.oy + j as f64 * t.pas);
                let d = z.forme.distance(x, y);
                let a = if soft <= 0.0 {
                    if d <= 0.0 {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    (0.5 - d / soft).clamp(0.0, 1.0)
                } as f32;
                if a <= 0.0 {
                    continue;
                }
                let p = j * n + i;
                // Un chemin passe devant une zone ; entre égaux, la plus forte intensité l'emporte.
                if choix[p] == usize::MAX
                    || (z.chemin && !prio[p])
                    || (z.chemin == prio[p] && a >= alpha[p])
                {
                    choix[p] = k;
                    prio[p] = z.chemin;
                }
                alpha[p] = alpha[p].max(a);
            }
        }
    }
    if zones.is_empty() {
        return Err(refus(
            "Rien à peindre : aucune zone du plan validé n'a de couche de terrain (place, rue, chemin, base, arène, point de vue), ou elles sont hors du terrain. Donnez zone_ids et layers {usage: couche}.",
        ));
    }
    let mut images = Map::new();
    let mut surfaces = Map::new();
    let m2 = t.pas * t.pas / 10_000.0;
    for c in &t.couches {
        let mut img = image::RgbaImage::new(n as u32, n as u32);
        let mut total = 0.0;
        for p in 0..n * n {
            let a = (alpha[p] * 255.0).round() as u8;
            if a == 0 {
                continue;
            }
            let v = if formes.get(choix[p]).is_some_and(|z| &z.couche == c) {
                total += alpha[p] as f64 * m2;
                255
            } else {
                0
            };
            img.put_pixel((p % n) as u32, (p / n) as u32, image::Rgba([v, v, v, a]));
        }
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| refus(format!("Image du terrain : {e}")))?;
        images.insert(
            c.clone(),
            json!(base64::engine::general_purpose::STANDARD.encode(png)),
        );
        if total > 0.0 {
            surfaces.insert(c.clone(), json!(total.round()));
        }
    }
    Ok(Peinture {
        images,
        surfaces,
        zones,
        notes,
    })
}

/// Le terrain du niveau pour `uefn_status` (#855) : taille, couches peignables et matériau ; `present: false` (avec
/// l'aide à suivre) s'il n'y en a pas ; `present: null` si le relais n'a pas pu le lire (relais ancien, UEFN occupé).
pub async fn du_niveau(st: &crate::AppState, mid: i64, uid: i64) -> Value {
    match crate::uefn::relay_call(st, mid, uid, "terrain_info", &json!({}), 20).await {
        Ok(v) => {
            let e = |i: usize| v["extent"][i].as_f64().unwrap_or(0.0);
            json!({
                "present": true,
                "size_m": [((e(2) - e(0)) / 100.0).round(), ((e(3) - e(1)) / 100.0).round()],
                "center": [(e(0) + e(2)) / 2.0, (e(1) + e(3)) / 2.0, v["z"]],
                "layers": v["layers"],
                "material": v["material"],
                "note": if v["layers"].as_array().is_some_and(|l| l.is_empty()) {
                    "Terrain sans couche peignable : votre humain crée les fiches des couches (forge_help « terrain », étape des couches)."
                } else {
                    "paint_terrain peint ce terrain d'après le plan validé."
                },
            })
        }
        Err(e) if e.to_string().contains("Aucun terrain") => json!({
            "present": false,
            "note": "Pas de terrain (Landscape) : il ne se crée pas par script. Si le brief demande de l'herbe, de la terre ou des chemins naturels, demandez à votre humain d'en créer un (ask_user) en lui donnant l'aide forge_help « terrain ».",
        }),
        Err(e) => json!({ "present": null, "note": format!("Terrain non lu : {e}") }),
    }
}

/// `paint_terrain` : vérifie le plan validé, calcule les images d'après le terrain décrit par le relais (`info`).
pub async fn preparer(
    st: &crate::AppState,
    mid: i64,
    info: &Value,
    a: &Value,
) -> Result<Peinture, AppError> {
    let plan = crate::plan2d::plan(st, mid).await?;
    crate::plan_blockout::exiger_valide(&plan)?;
    let t = Terrain::depuis(info)?;
    let soft = a["soft"].as_f64().unwrap_or(200.0).clamp(0.0, 2000.0);
    let (f, mut notes) = formes(&plan, a, &t)?;
    let mut p = rasteriser(&f, &t, soft)?;
    notes.append(&mut p.notes);
    p.notes = notes;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terrain() -> Terrain {
        // 101 points de 1 m : de -5 000 à 5 000 cm.
        Terrain {
            ox: -5000.0,
            oy: -5000.0,
            pas: 100.0,
            n: 101,
            couches: (1..=6).map(|i| format!("Layer{i}")).collect(),
        }
    }

    fn pixel(p: &Peinture, couche: &str, x: u32, y: u32) -> [u8; 4] {
        let png = base64::engine::general_purpose::STANDARD
            .decode(p.images[couche].as_str().unwrap())
            .unwrap();
        image::load_from_memory(&png)
            .unwrap()
            .to_rgba8()
            .get_pixel(x, y)
            .0
    }

    /// Une place en gravier, traversée par un chemin en terre battue : le chemin passe devant, les autres couches sont
    /// effacées au même endroit (mélange exclusif), et rien n'est touché hors des formes.
    #[test]
    fn place_et_chemin() {
        let plan = json!({ "floors": [{ "id": 1, "z_min": 0 }], "objects": [
            { "id": 10, "floor_id": 1, "kind": "zone", "usage": "place", "name": "Place", "x": 0, "y": 0, "w": 2000, "h": 2000, "rotation": 0 },
            { "id": 11, "floor_id": 1, "kind": "chemin", "points": [[-4000, 0], [4000, 0]] },
            { "id": 12, "floor_id": 1, "kind": "zone", "usage": "jardin", "x": 3000, "y": 3000, "w": 1000, "h": 1000 },
        ]});
        let t = terrain();
        let (f, _) = formes(&plan, &json!({}), &t).unwrap();
        assert_eq!(f.len(), 2, "le jardin garde l'herbe");
        let p = rasteriser(&f, &t, 0.0).unwrap();
        // Centre de la place, hors du chemin : (0, -500) cm → point (50, 45).
        assert_eq!(pixel(&p, "Layer6", 50, 45), [255, 255, 255, 255]);
        assert_eq!(pixel(&p, "Layer1", 50, 45), [0, 0, 0, 255]);
        // Sur le chemin, dans la place : le chemin l'emporte.
        assert_eq!(pixel(&p, "Layer1", 50, 50), [255, 255, 255, 255]);
        assert_eq!(pixel(&p, "Layer6", 50, 50), [0, 0, 0, 255]);
        // Le jardin et le reste : intacts (transparents).
        assert_eq!(pixel(&p, "Layer6", 80, 80)[3], 0);
        assert_eq!(pixel(&p, "Layer3", 10, 90)[3], 0);
        // Surface : 20 m × 20 m de place moins le chemin, à peu près.
        let s = p.surfaces["Layer6"].as_f64().unwrap();
        assert!((300.0..=441.0).contains(&s), "{s}");
    }

    /// Les bords adoucis montent de 0 à 255 sur la largeur `soft`.
    #[test]
    fn bords_adoucis() {
        let plan = json!({ "floors": [], "objects": [
            { "id": 1, "kind": "cercle", "usage": "arene", "x": 0, "y": 0, "w": 4000 },
        ]});
        let t = terrain();
        let (f, _) = formes(&plan, &json!({}), &t).unwrap();
        let p = rasteriser(&f, &t, 400.0).unwrap();
        // Rayon 20 m : bord à x = 2 000 cm (point 70) ; fondu de 18 m à 22 m.
        assert_eq!(pixel(&p, "Layer2", 67, 50)[3], 255);
        let bord = pixel(&p, "Layer2", 70, 50)[3];
        assert!((100..=155).contains(&bord), "{bord}");
        assert_eq!(pixel(&p, "Layer2", 73, 50)[3], 0);
    }

    /// Couche absente du terrain : refus clair qui dit comment la créer ; `layers` change la couche d'un usage.
    #[test]
    fn couches_absentes_et_choisies() {
        let plan = json!({ "floors": [], "objects": [
            { "id": 1, "kind": "zone", "usage": "place", "x": 0, "y": 0, "w": 1000, "h": 1000 },
        ]});
        let mut t = terrain();
        t.couches = vec!["Herbe".into(), "Pave".into()];
        let e = formes(&plan, &json!({}), &t).err().unwrap().to_string();
        assert!(
            e.contains("Layer6") && e.contains("Herbe, Pave") && e.contains("Save All"),
            "{e}"
        );
        let (f, _) = formes(&plan, &json!({ "layers": { "place": "Pave" } }), &t).unwrap();
        assert_eq!(f[0].couche, "Pave");
    }

    /// zone_ids : seulement ces zones, avec une note pour celles qui n'ont pas de couche ; une zone inconnue est refusée.
    #[test]
    fn zones_choisies() {
        let plan = json!({ "floors": [], "objects": [
            { "id": 1, "kind": "zone", "usage": "place", "x": 0, "y": 0, "w": 1000, "h": 1000 },
            { "id": 2, "kind": "zone", "usage": "rue", "x": 3000, "y": 0, "w": 1000, "h": 400 },
            { "id": 3, "kind": "zone", "usage": "parc", "name": "Parc", "x": -3000, "y": 0, "w": 1000, "h": 1000 },
        ]});
        let t = terrain();
        let (f, notes) = formes(&plan, &json!({ "zone_ids": [2, 3] }), &t).unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].couche, "Layer4");
        assert!(notes.iter().any(|n| n.contains("Parc")), "{notes:?}");
        assert!(formes(&plan, &json!({ "zone_ids": [9] }), &t).is_err());
    }
}

/// Essai sur le vrai terrain de GrassCutter (ignoré) : calcule les couches d'une place de village de test dans le coin
/// libre (vers 19 300, 19 300 cm) et les écrit dans `POP_TERRAIN`, pour le test `peinture_vrai_uefn` du relais.
#[cfg(test)]
mod essai {
    use super::*;

    #[test]
    #[ignore]
    fn place_de_village_grasscutter() {
        let (cx, cy) = (19300.0, 19300.0);
        let plan = json!({ "floors": [{ "id": 1, "z_min": 0 }], "objects": [
            { "id": 1, "floor_id": 1, "kind": "zone", "usage": "place", "name": "Place", "x": cx, "y": cy, "w": 3000, "h": 2400, "rotation": 15 },
            { "id": 2, "floor_id": 1, "kind": "chemin", "points": [[cx - 4500.0, cy - 500.0], [cx - 1200.0, cy]] },
            { "id": 3, "floor_id": 1, "kind": "chemin", "points": [[cx + 1300.0, cy + 600.0], [cx + 2600.0, cy + 2600.0], [cx + 4000.0, cy + 3200.0]] },
            { "id": 4, "floor_id": 1, "kind": "zone", "usage": "jardin", "name": "Jardin", "x": cx + 2600.0, "y": cy - 2600.0, "w": 1600, "h": 1600 },
            { "id": 5, "floor_id": 1, "kind": "cercle", "usage": "arene", "name": "Arène", "x": cx - 2500.0, "y": cy + 2800.0, "w": 1800 },
        ]});
        let t = Terrain {
            ox: -25200.0,
            oy: -25200.0,
            pas: 100.0,
            n: 505,
            couches: (1..=6).map(|i| format!("Layer{i}")).collect(),
        };
        let (f, notes) = formes(&plan, &json!({}), &t).unwrap();
        let p = rasteriser(&f, &t, 200.0).unwrap();
        println!(
            "zones {:?} surfaces {:?} notes {notes:?}",
            p.zones, p.surfaces
        );
        std::fs::write(
            std::env::var("POP_TERRAIN").unwrap(),
            json!({ "layers": p.images }).to_string(),
        )
        .unwrap();
    }
}
