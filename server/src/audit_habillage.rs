//! Audit d'habillage (#819) : un algorithme local (règle « IA de POP locale ») qui mesure le niveau sans le juger.
//! Pour chaque zone du plan qui a un usage : ce qu'elle contient par catégorie face à son kit (#818) et ce qui manque ;
//! puis des règles, chacune avec l'acteur fautif, sa position et la correction : rien ne flotte, décoration murale
//! près d'un mur, chaise près d'une table, rien qui a un devant ne regarde un mur, rien sur une porte, un chemin, une
//! apparition, un escalier ou dans un mur ou un bâtiment, escalier qui débouche sur un sol, aucun appareil Verse
//! visible, aucune classe refusée par Epic. Seuils d'Escape (dress_audit.py) : commentaire de l'issue #819.
use crate::{
    access::{map_ctx, notify},
    auth::AuthUser,
    error::{ApiResult, AppError},
    habillage::{exterieur, kit_de_l_usage, quantite, zone_du_plan, Zone, KITS},
    AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Distance maximale chaise → table, décoration murale → mur (cm).
pub const PORTEE: f64 = 160.0;
/// Un prop est posé si sa base est à moins de 20 cm d'un appui.
const APPUI: f64 = 20.0;
/// Rayon du devant : de 40 à 150 cm, à 50 cm de haut.
const DEVANT: (f64, f64) = (40.0, 150.0);

/// Ce que le catalogue sait d'une classe (par nom court, sans _C).
#[derive(Clone, Debug, Default)]
pub struct Fiche {
    pub categorie: String,
    pub flags: Vec<String>,
    pub status: String,
    /// Pièce d'escalier d'un kit (#817) : bornes autour du pivot.
    pub escalier: Option<([f64; 3], [f64; 3])>,
    /// Lumière posée par son pivot : taille de son corps [largeur, hauteur] (ses bornes sont la portée de sa lumière ;
    /// Escape : « on la contrôle avec la taille de son corps »).
    pub corps: Option<(f64, f64)>,
}

/// Un acteur du niveau, avec ce que le catalogue en dit.
#[derive(Clone, Debug)]
pub struct Acteur {
    pub id: String,
    pub nom: String,
    pub sorte: String,
    pub fiche: Option<Fiche>,
    /// Bornes monde : centre et demi-tailles.
    pub c: [f64; 3],
    pub e: [f64; 3],
    pub loc: [f64; 3],
    pub yaw: f64,
    pub echelle: f64,
}

impl Acteur {
    pub fn de_la_fiche(x: &Value, catalogue: &BTreeMap<String, Fiche>) -> Option<Acteur> {
        let t = |v: &Value| -> Option<[f64; 3]> {
            let a = v.as_array()?;
            Some([
                a.first()?.as_f64()?,
                a.get(1)?.as_f64()?,
                a.get(2)?.as_f64()?,
            ])
        };
        let classe = x["class"].as_str().unwrap_or("").to_lowercase();
        Some(Acteur {
            id: x["id"].as_str().unwrap_or("").to_string(),
            nom: x["name"].as_str().unwrap_or("").to_string(),
            sorte: x["type"].as_str().unwrap_or("").to_string(),
            fiche: catalogue
                .get(classe.strip_suffix("_c").unwrap_or(&classe))
                .cloned(),
            c: t(&x["bounds"]["center"])?,
            e: t(&x["bounds"]["extent"])?,
            loc: t(&x["transform"]["location"])?,
            yaw: x["transform"]["rotation"][1].as_f64().unwrap_or(0.0),
            echelle: x["transform"]["scale"][2].as_f64().unwrap_or(1.0),
        })
        .filter(|_| x["hidden"].as_bool() != Some(true))
    }
    fn cat(&self) -> &str {
        self.fiche
            .as_ref()
            .map(|f| f.categorie.as_str())
            .unwrap_or("")
    }
    fn a(&self, f: &str) -> bool {
        self.fiche
            .as_ref()
            .is_some_and(|x| x.flags.iter().any(|g| g == f))
    }
    fn corps(&self) -> Option<(f64, f64)> {
        self.fiche
            .as_ref()
            .and_then(|f| f.corps)
            .filter(|_| self.a("pivot"))
    }
    fn base(&self) -> f64 {
        match self.corps() {
            Some(_) => self.loc[2],
            None => self.c[2] - self.e[2],
        }
    }
    fn haut(&self) -> f64 {
        match self.corps() {
            Some((_, h)) => self.loc[2] + h,
            None => self.c[2] + self.e[2],
        }
    }
    fn boite(&self) -> [f64; 4] {
        match self.corps() {
            Some((l, _)) => [
                self.loc[0] - l / 2.0,
                self.loc[1] - l / 2.0,
                self.loc[0] + l / 2.0,
                self.loc[1] + l / 2.0,
            ],
            None => [
                self.c[0] - self.e[0],
                self.c[1] - self.e[1],
                self.c[0] + self.e[0],
                self.c[1] + self.e[1],
            ],
        }
    }
    /// Un prop d'habillage (catégorie du catalogue, hors structure et particules).
    fn habillage(&self) -> bool {
        !matches!(self.cat(), "" | "structure" | "particules")
    }
    /// Un mur : pièce de structure ou mesh mince et haut (blockout).
    fn mur(&self) -> bool {
        let mince = self.e[0].min(self.e[1]) <= 40.0
            && self.e[0].max(self.e[1]) >= 100.0
            && self.e[2] >= 100.0;
        (self.cat() == "structure" || self.sorte == "mesh") && mince
    }
    /// Accroché : décoration murale, lumière posée par son pivot, lustre, bannière.
    fn accroche(&self) -> bool {
        let n = self.nom.to_lowercase();
        self.cat() == "mural"
            || (self.cat() == "lumiere" && self.a("pivot"))
            || ["chandelier", "lustre", "banner", "hanging", "sconce"]
                .iter()
                .any(|m| n.contains(m))
    }
}

fn chevauche(a: [f64; 4], b: [f64; 4], jeu: f64) -> bool {
    a[0] < b[2] + jeu && b[0] < a[2] + jeu && a[1] < b[3] + jeu && b[1] < a[3] + jeu
}

fn dans(b: [f64; 4], x: f64, y: f64) -> bool {
    x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]
}

fn dist_segment(px: f64, py: f64, a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = (dx * dx + dy * dy).max(1e-6);
    let t = (((px - a.0) * dx + (py - a.1) * dy) / l2).clamp(0.0, 1.0);
    ((px - a.0 - t * dx).powi(2) + (py - a.1 - t * dy).powi(2)).sqrt()
}

/// Une zone du plan, prête pour l'audit.
#[derive(Clone, Debug)]
pub struct ZonePlan {
    pub id: i64,
    pub zone: Zone,
    pub etage: i64,
    pub interieur: bool,
}

/// Ce qui doit rester libre dans le plan, par étage.
#[derive(Clone, Debug, Default)]
pub struct Passages {
    /// (étage, x, y, rayon, quoi)
    pub points: Vec<(i64, f64, f64, f64, String)>,
    /// (étage, a, b, demi-largeur)
    pub chemins: Vec<(i64, (f64, f64), (f64, f64), f64)>,
}

/// Un constat : règle, acteur, position, message et correction.
fn constat(regle: &str, a: &Acteur, message: String, correction: Value) -> Value {
    json!({
        "rule": regle,
        "actor": a.nom,
        "id": a.id,
        "position": a.loc.map(|v| v.round()),
        "message": message,
        "fix": correction,
    })
}

/// L'audit : zones (avec leurs manques et leurs constats), constats hors zone, score.
pub fn auditer(
    zones: &[ZonePlan],
    etages: &[(i64, f64, f64)],
    passages: &Passages,
    acteurs: &[Acteur],
) -> Value {
    // Zone d'un point : la plus petite, au plus haut étage, dont l'étage est sous lui.
    let zone_de = |x: f64, y: f64, z: f64| -> Option<usize> {
        zones
            .iter()
            .enumerate()
            .filter(|(_, zp)| zp.zone.dedans(x, y, 0.0) && zp.zone.z <= z + 50.0)
            .max_by(|(_, a), (_, b)| {
                a.zone
                    .z
                    .total_cmp(&b.zone.z)
                    .then(b.zone.m2().total_cmp(&a.zone.m2()))
            })
            .map(|(i, _)| i)
    };
    let etage_de = |z: f64| {
        etages
            .iter()
            .filter(|e| e.1 <= z + 50.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .copied()
    };
    let murs: Vec<&Acteur> = acteurs.iter().filter(|a| a.mur()).collect();
    let tables: Vec<&Acteur> = acteurs
        .iter()
        .filter(|a| matches!(a.cat(), "surface" | "console"))
        .collect();
    let mut par_zone: Vec<Vec<Value>> = vec![vec![]; zones.len()];
    let mut comptes: Vec<BTreeMap<String, usize>> = vec![BTreeMap::new(); zones.len()];
    let mut hors: Vec<Value> = vec![];
    for a in acteurs {
        let (px, py) = if a.corps().is_some() {
            (a.loc[0], a.loc[1])
        } else {
            (a.c[0], a.c[1])
        };
        let iz = zone_de(px, py, a.base());
        let mut ici: Vec<Value> = vec![];
        let sol = iz
            .map(|i| zones[i].zone.z)
            .or_else(|| etage_de(a.base()).map(|e| e.1))
            .unwrap_or(0.0);
        // Classe refusée par Epic : elle bloque tout l'envoi en session.
        if a.fiche.as_ref().is_some_and(|f| f.status == "refuse") {
            ici.push(constat(
                "classe_refusee",
                a,
                format!(
                    "« {} » est refusé par Epic à l'envoi en session : il bloque tout l'envoi.",
                    a.nom
                ),
                json!({ "action": "remplacer", "help": "search_assets" }),
            ));
        }
        // Appareil Verse au-dessus du sol jouable : il affiche une console en jeu.
        if a.sorte == "verse_device" && a.haut() > sol - 10.0 {
            ici.push(constat(
                "verse_visible",
                a,
                format!(
                    "Appareil Verse « {} » au-dessus du sol : il se voit en jeu.",
                    a.nom
                ),
                json!({ "location": [a.loc[0], a.loc[1], sol - 300.0] }),
            ));
        }
        if a.habillage() {
            if let Some(i) = iz {
                *comptes[i].entry(a.cat().to_string()).or_default() += 1;
            }
            // Rien ne flotte : sa base est sur le sol de sa zone ou sur un autre acteur.
            if !a.accroche() {
                let pose_sol = (a.base() - sol).abs() <= APPUI;
                let pose_sur = acteurs.iter().any(|b| {
                    !std::ptr::eq(a, b)
                        && (a.base() - b.haut()).abs() <= APPUI
                        && chevauche(a.boite(), b.boite(), 0.0)
                });
                if !pose_sol && !pose_sur && a.base() > sol {
                    ici.push(constat(
                        "flotte",
                        a,
                        format!(
                            "« {} » flotte à {:.0} cm au-dessus du sol.",
                            a.nom,
                            a.base() - sol
                        ),
                        json!({ "location": [a.loc[0], a.loc[1], a.loc[2] - (a.base() - sol)] }),
                    ));
                }
            }
            // Décoration murale près d'un mur (mur du niveau, ou bord d'une zone intérieure).
            if a.cat() == "mural" {
                let mut d = murs
                    .iter()
                    .map(|m| {
                        let b = m.boite();
                        let dx = (b[0] - a.c[0]).max(a.c[0] - b[2]).max(0.0);
                        let dy = (b[1] - a.c[1]).max(a.c[1] - b[3]).max(0.0);
                        dx.hypot(dy)
                    })
                    .fold(f64::MAX, f64::min);
                if let Some(i) = iz.filter(|i| zones[*i].interieur) {
                    let (u, v) = zones[i].zone.local(a.c[0], a.c[1]);
                    d = d.min(
                        (zones[i].zone.du - u.abs())
                            .min(zones[i].zone.dv - v.abs())
                            .max(0.0),
                    );
                }
                if d > PORTEE {
                    ici.push(constat("mural_loin", a, format!("Décoration murale « {} » à {:.0} cm du mur le plus proche (1,6 m au plus).", a.nom, d), json!({ "help": "rapprochez-la d'un mur, à hauteur des yeux" })));
                }
            }
            // Chaise près d'une table, d'un bureau ou d'une console.
            if a.cat() == "chaise" {
                let plus_pres = tables
                    .iter()
                    .map(|t| (t, (t.c[0] - a.c[0]).hypot(t.c[1] - a.c[1])))
                    .min_by(|x, y| x.1.total_cmp(&y.1));
                match plus_pres {
                    Some((t, d)) if d > PORTEE => {
                        let k = (d - 90.0) / d;
                        ici.push(constat("chaise_loin", a, format!("Chaise « {} » à {:.0} cm de « {} » (1,6 m au plus).", a.nom, d, t.nom), json!({ "location": [a.loc[0] + (t.c[0] - a.c[0]) * k, a.loc[1] + (t.c[1] - a.c[1]) * k, a.loc[2]] })));
                    }
                    None => ici.push(constat(
                        "chaise_seule",
                        a,
                        format!("Chaise « {} » sans table ni bureau.", a.nom),
                        json!({ "help": "dress_zone pose une table avec sa chaise" }),
                    )),
                    _ => {}
                }
            }
            // Rien qui a un devant ne regarde un mur.
            if a.a("face_avant") {
                let ang = (a.yaw + 90.0).to_radians();
                let z = a.base() + 50.0;
                let mut touche = false;
                let mut r = DEVANT.0;
                while r <= DEVANT.1 && !touche {
                    let (x, y) = (a.c[0] + ang.cos() * r, a.c[1] + ang.sin() * r);
                    touche = murs.iter().any(|m| {
                        !std::ptr::eq(*m, a)
                            && dans(m.boite(), x, y)
                            && z >= m.base()
                            && z <= m.haut()
                    }) || iz
                        .is_some_and(|i| zones[i].interieur && !zones[i].zone.dedans(x, y, 0.0));
                    r += 10.0;
                }
                if touche {
                    let yaw = ((a.yaw + 180.0) % 360.0 + 360.0) % 360.0;
                    ici.push(constat(
                        "regarde_un_mur",
                        a,
                        format!(
                            "« {} » regarde un mur à moins de 1,5 m : retournez-le (lacet {:.0}).",
                            a.nom, yaw
                        ),
                        json!({ "rotation": [0.0, yaw, 0.0] }),
                    ));
                }
            }
            // Rien dans une porte, sur un chemin, une apparition, un escalier, dans un mur ou un bâtiment.
            let b = a.boite();
            let et = etage_de(a.base()).map(|e| e.0).unwrap_or(0);
            for (e, x, y, r, quoi) in &passages.points {
                if *e == et && chevauche(b, [x - r, y - r, x + r, y + r], 0.0) {
                    ici.push(constat(
                        "bloque",
                        a,
                        format!("« {} » est sur {quoi} du plan.", a.nom),
                        json!({ "help": "déplacez-le hors du passage" }),
                    ));
                }
            }
            for (e, p, q, l) in &passages.chemins {
                if *e == et
                    && dist_segment((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0, *p, *q)
                        < l + ((b[2] - b[0]).min(b[3] - b[1])) / 2.0
                {
                    ici.push(constat(
                        "bloque",
                        a,
                        format!("« {} » est sur un chemin du plan.", a.nom),
                        json!({ "help": "déplacez-le au bord du chemin" }),
                    ));
                }
            }
            for o in acteurs.iter().filter(|o| !std::ptr::eq(*o, a)) {
                let n = o.nom.to_lowercase();
                let escalier = o.fiche.as_ref().is_some_and(|f| f.escalier.is_some())
                    || n.contains("stair")
                    || n.contains("escalier");
                let batiment = n.contains("bgbuilding") || n.contains("immeuble");
                if escalier
                    && chevauche(b, o.boite(), -10.0)
                    && a.base() < o.haut()
                    && a.haut() > o.base()
                {
                    ici.push(constat(
                        "bloque",
                        a,
                        format!("« {} » est sur l'escalier « {} ».", a.nom, o.nom),
                        json!({ "help": "dégagez l'escalier" }),
                    ));
                } else if batiment && chevauche(b, o.boite(), -10.0) && a.base() < o.haut() - 20.0 {
                    ici.push(constat(
                        "bloque",
                        a,
                        format!("« {} » est dans le bâtiment « {} ».", a.nom, o.nom),
                        json!({ "help": "sur son toit, ça va ; dedans, non" }),
                    ));
                } else if o.mur()
                    && dans(o.boite(), a.c[0], a.c[1])
                    && a.base() < o.haut()
                    && a.haut() > o.base()
                {
                    ici.push(constat(
                        "bloque",
                        a,
                        format!("« {} » est dans le mur « {} ».", a.nom, o.nom),
                        json!({ "help": "sortez-le du mur" }),
                    ));
                }
            }
        }
        // Un escalier de kit débouche sur un sol : 60 cm au-delà de sa tête, à 25 cm près de sa hauteur.
        if let Some((min, max)) = a.fiche.as_ref().and_then(|f| f.escalier) {
            let (s, co) = a.yaw.to_radians().sin_cos();
            let (lx, ly) = ((min[0] + max[0]) / 2.0, min[1] - 60.0);
            let (hx, hy) = (a.loc[0] + lx * co - ly * s, a.loc[1] + lx * s + ly * co);
            let hz = a.loc[2] + crate::modulaire::MONTEE * a.echelle;
            let sol_la = acteurs.iter().any(|b| {
                !std::ptr::eq(b, a) && dans(b.boite(), hx, hy) && (b.haut() - hz).abs() <= 25.0
            }) || zones
                .iter()
                .any(|z| z.zone.dedans(hx, hy, 0.0) && (z.zone.z - hz).abs() <= 25.0);
            if !sol_la {
                ici.push(constat("escalier_vide", a, format!("L'escalier « {} » débouche sur le vide (aucun sol à {:.0} cm devant sa dernière marche).", a.nom, hz), json!({ "help": "ajoutez le sol d'arrivée ou déplacez le sol, pas l'escalier" })));
            }
        }
        match iz {
            Some(i) => par_zone[i].extend(ici),
            None => hors.extend(ici),
        }
    }
    let mut sorties = vec![];
    let mut conformes = 0;
    for (i, zp) in zones.iter().enumerate() {
        let kit = kit_de_l_usage(&zp.zone.kit);
        let mut manques = vec![];
        if let Some(k) = kit {
            let lignes = KITS.iter().find(|x| x.0 == k).map(|x| x.1).unwrap_or(&[]);
            for (cats, q) in lignes {
                let n = quantite(q, zp.zone.m2());
                let a: usize = cats
                    .split('+')
                    .map(|c| comptes[i].get(c).copied().unwrap_or(0))
                    .sum();
                if a < n {
                    manques.push(json!({ "category": cats, "have": a, "need": n }));
                }
            }
        }
        let ok = manques.is_empty() && par_zone[i].is_empty();
        if ok {
            conformes += 1;
        }
        sorties.push(json!({
            "id": zp.id,
            "name": zp.zone.nom,
            "kit": kit,
            "m2": (zp.zone.m2() * 10.0).round() / 10.0,
            "counts": comptes[i],
            "missing": manques,
            "issues": par_zone[i],
            "ok": ok,
        }));
    }
    json!({
        "zones": sorties,
        "outside": hors,
        "score": { "ok": conformes, "total": zones.len() },
        "ok": conformes == zones.len() && hors.is_empty(),
    })
}

/// Ce que le catalogue sait de chaque classe, par nom court en minuscules (sans _C).
pub async fn catalogue(st: &AppState) -> Result<BTreeMap<String, Fiche>, AppError> {
    let rows: Vec<(String, String, String, String, Option<String>, i64, Option<String>)> = sqlx::query_as(
        "SELECT a.name, a.category, a.flags, a.status, a.bounds,
                EXISTS (SELECT 1 FROM fortnite_kit_pieces k WHERE k.class = a.class AND k.role LIKE 'escalier%'), a.body
         FROM fortnite_assets a",
    )
    .fetch_all(&st.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(nom, cat, flags, status, bounds, escalier, body)| {
            let corps = body
                .and_then(|b| serde_json::from_str::<Value>(&b).ok())
                .and_then(|v| Some((v[0].as_f64()?, v[1].as_f64()?)));
            let b: Value = bounds
                .and_then(|b| serde_json::from_str(&b).ok())
                .unwrap_or_default();
            let t = |k: &str| -> Option<[f64; 3]> {
                let a = b[k].as_array()?;
                Some([
                    a.first()?.as_f64()?,
                    a.get(1)?.as_f64()?,
                    a.get(2)?.as_f64()?,
                ])
            };
            let esc = if escalier == 1 {
                t("min").zip(t("max"))
            } else {
                None
            };
            (
                nom.to_lowercase(),
                Fiche {
                    categorie: cat,
                    flags: flags
                        .split(',')
                        .filter(|f| !f.is_empty())
                        .map(String::from)
                        .collect(),
                    status,
                    escalier: esc,
                    corps,
                },
            )
        })
        .collect())
}

/// Les zones du plan qui ont un kit d'habillage, les étages (id, bas, haut) et les passages à garder libres.
pub fn depuis_plan(plan: &Value) -> (Vec<ZonePlan>, Vec<(i64, f64, f64)>, Passages) {
    let etages: Vec<Value> = plan["floors"].as_array().cloned().unwrap_or_default();
    let mut zones = vec![];
    let mut passages = Passages::default();
    let f = |o: &Value, k: &str| o[k].as_f64().unwrap_or(0.0);
    for o in plan["objects"].as_array().into_iter().flatten() {
        let etage = o["floor_id"].as_i64().unwrap_or(0);
        let e = etages
            .iter()
            .find(|e| e["id"] == o["floor_id"])
            .cloned()
            .unwrap_or_default();
        let pts: Vec<(f64, f64)> = o["points"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
            .collect();
        match o["kind"].as_str().unwrap_or("") {
            "chemin" => passages
                .chemins
                .extend(pts.windows(2).map(|w| (etage, w[0], w[1], 150.0))),
            "appareil" => {
                let (r, quoi) = match o["device"].as_str().unwrap_or("") {
                    "porte" => (150.0, "une porte"),
                    "apparition" => (100.0, "une apparition"),
                    "objectif" => (100.0, "un objectif"),
                    _ => continue,
                };
                passages
                    .points
                    .push((etage, f(o, "x"), f(o, "y"), r, quoi.to_string()));
            }
            _ => {
                if let Some(z) = zone_du_plan(o, &e).filter(|z| kit_de_l_usage(&z.kit).is_some()) {
                    zones.push(ZonePlan {
                        id: o["id"].as_i64().unwrap_or(0),
                        interieur: !exterieur(&z.kit),
                        zone: z,
                        etage,
                    });
                }
                if o["usage"] == "escalier" {
                    passages.points.push((
                        etage,
                        f(o, "x"),
                        f(o, "y"),
                        f(o, "w").max(f(o, "h")) / 2.0,
                        "un escalier".into(),
                    ));
                }
            }
        }
    }
    let et = etages
        .iter()
        .map(|e| (e["id"].as_i64().unwrap_or(0), f(e, "z_min"), f(e, "z_max")))
        .collect();
    (zones, et, passages)
}

/// `audit_level` : audite le dernier état connu du niveau, garde le résultat et le rend.
pub async fn lancer(st: &AppState, mid: i64, uid: i64) -> Result<Value, AppError> {
    let plan = crate::plan2d::plan(st, mid).await?;
    let (zones, etages, passages) = depuis_plan(&plan);
    let cat = catalogue(st).await?;
    let snap = crate::uefn::snapshot(st, mid).await?;
    let acteurs: Vec<Acteur> = snap
        .actors
        .iter()
        .filter_map(|x| Acteur::de_la_fiche(x, &cat))
        .collect();
    let mut r = auditer(&zones, &etages, &passages, &acteurs);
    sqlx::query("INSERT INTO level_audits (map_id, result, ok, score_ok, score_total, created_by) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(mid)
        .bind(r.to_string())
        .bind(r["ok"].as_bool().unwrap_or(false))
        .bind(r["score"]["ok"].as_i64().unwrap_or(0))
        .bind(r["score"]["total"].as_i64().unwrap_or(0))
        .bind(uid)
        .execute(&st.db)
        .await?;
    notify(st, mid, json!({ "t": "refresh", "what": "audit" }));
    if zones.is_empty() {
        r["help"] = json!("Aucune zone du plan n'a d'usage avec un kit : donnez un usage aux zones (edit_plan) pour compter ce qu'elles contiennent.");
    }
    r["actors"] = json!(acteurs.len());
    Ok(r)
}

/// Le dernier audit de la map.
pub async fn dernier(st: &AppState, mid: i64) -> Result<Value, AppError> {
    let r: Option<(String, String)> = sqlx::query_as(
        "SELECT result, created_at FROM level_audits WHERE map_id = ? ORDER BY id DESC LIMIT 1",
    )
    .bind(mid)
    .fetch_optional(&st.db)
    .await?;
    Ok(match r {
        Some((r, at)) => {
            let mut v: Value = serde_json::from_str(&r).unwrap_or_default();
            v["at"] = json!(at);
            json!({ "audit": v })
        }
        None => json!({ "audit": null }),
    })
}

pub async fn route_dernier(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?;
    Ok(Json(dernier(&st, mid).await?))
}

pub async fn route_lancer(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?;
    Ok(Json(lancer(&st, mid, u.id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le catalogue de la graine (sans base de données) : catégories, drapeaux, statuts, pièces d'escalier des kits.
    fn catalogue_graine() -> BTreeMap<String, Fiche> {
        let cat: Vec<Value> =
            serde_json::from_str(include_str!("../data/catalogue_escape.json")).unwrap();
        let kits: Vec<Value> =
            serde_json::from_str(include_str!("../data/kits_modulaires.json")).unwrap();
        cat.iter()
            .map(|e| {
                let t = |k: &str| -> Option<[f64; 3]> {
                    let a = e[k].as_array()?;
                    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
                };
                let escalier = kits.iter().any(|k| {
                    k["class"] == e["class"] && k["role"].as_str().unwrap().starts_with("escalier")
                });
                (
                    e["name"].as_str().unwrap().to_lowercase(),
                    Fiche {
                        categorie: e["category"].as_str().unwrap_or("").into(),
                        flags: e["flags"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|f| f.as_str().unwrap().to_string())
                            .collect(),
                        status: e["status"].as_str().unwrap().into(),
                        escalier: if escalier {
                            t("min").zip(t("max"))
                        } else {
                            None
                        },
                        corps: e["body"]
                            .as_array()
                            .and_then(|b| Some((b.first()?.as_f64()?, b.get(1)?.as_f64()?))),
                    },
                )
            })
            .collect()
    }

    fn bureau(cx: f64, cy: f64) -> ZonePlan {
        ZonePlan {
            id: 1,
            zone: Zone {
                nom: "Bureau".into(),
                kit: "bureau".into(),
                cx,
                cy,
                z: 0.0,
                du: 400.0,
                dv: 300.0,
                rot: 0.0,
            },
            etage: 1,
            interieur: true,
        }
    }

    fn regles(r: &Value) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = r["zones"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|z| z["issues"].as_array().unwrap().clone())
            .chain(r["outside"].as_array().unwrap().clone())
            .map(|c| {
                (
                    c["rule"].as_str().unwrap().to_string(),
                    c["actor"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        v.sort();
        v
    }

    /// Critère 1, sur des acteurs relevés dans le vrai UEFN (GrassCutter, 30/11, scène posée puis retirée) : chaise à
    /// 2,2 m de sa table, plante à 1,4 m du sol, armoire tournée vers un mur, fougère sur un escalier.
    #[test]
    fn scene_relevee_dans_uefn() {
        let fiches: Vec<Value> =
            serde_json::from_str(include_str!("../data/essais/audit_grasscutter.json")).unwrap();
        let cat = catalogue_graine();
        let acteurs: Vec<Acteur> = fiches
            .iter()
            .filter_map(|x| Acteur::de_la_fiche(x, &cat))
            .collect();
        assert_eq!(acteurs.len(), fiches.len());
        let r = auditer(
            &[bureau(400.0, -60000.0)],
            &[(1, 0.0, 400.0)],
            &Passages::default(),
            &acteurs,
        );
        let v = regles(&r);
        assert!(
            v.contains(&("chaise_loin".into(), "POP_Essai_Chaise".into())),
            "{v:?}"
        );
        assert!(
            v.contains(&("flotte".into(), "POP_Essai_Plante".into())),
            "{v:?}"
        );
        assert!(
            v.contains(&("regarde_un_mur".into(), "POP_Essai_Armoire".into())),
            "{v:?}"
        );
        assert!(
            v.contains(&("bloque".into(), "POP_Essai_Fougere".into())),
            "{v:?}"
        );
        // Les corrections : l'armoire retournée, la plante reposée au sol, la chaise rapprochée.
        let tous: Vec<Value> = r["zones"][0]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .chain(r["outside"].as_array().unwrap())
            .cloned()
            .collect();
        let fix = |regle: &str| tous.iter().find(|c| c["rule"] == regle).unwrap()["fix"].clone();
        assert_eq!(fix("regarde_un_mur")["rotation"][1], json!(180.0));
        let plante = fiches
            .iter()
            .find(|f| f["name"] == "POP_Essai_Plante")
            .unwrap();
        let z_fix = fix("flotte")["location"][2].as_f64().unwrap();
        assert!(
            (z_fix - (plante["transform"]["location"][2].as_f64().unwrap() - 140.0)).abs() < 2.0,
            "{z_fix}"
        );
        let c = fix("chaise_loin")["location"].clone();
        let table = fiches
            .iter()
            .find(|f| f["name"] == "POP_Essai_Table")
            .unwrap();
        let d = (c[0].as_f64().unwrap() - table["bounds"]["center"][0].as_f64().unwrap())
            .hypot(c[1].as_f64().unwrap() - table["bounds"]["center"][1].as_f64().unwrap());
        assert!(d < PORTEE, "{d}");
        // Ce qui est bien posé n'est pas signalé : la table, le mur, le sol.
        assert!(
            !v.iter().any(|(_, a)| a == "POP_Essai_Table"
                || a == "POP_Essai_Mur"
                || a.starts_with("POP_Essai_Sol")),
            "{v:?}"
        );
        assert_eq!(r["score"], json!({ "ok": 0, "total": 1 }));
    }

    /// Un acteur d'essai : nom de classe du catalogue, centre, demi-tailles, lacet.
    fn acteur(
        cat: &BTreeMap<String, Fiche>,
        classe: &str,
        nom: &str,
        c: [f64; 3],
        e: [f64; 3],
        yaw: f64,
    ) -> Acteur {
        Acteur::de_la_fiche(
            &json!({ "id": nom, "name": nom, "type": "prop", "class": format!("{classe}_C"), "bounds": { "center": c, "extent": e },
                     "transform": { "location": [c[0], c[1], c[2] - e[2]], "rotation": [0.0, yaw, 0.0], "scale": [1.0, 1.0, 1.0] } }),
            cat,
        )
        .unwrap()
    }

    /// Un bureau complet et bien posé (critère 3), à qui l'on retire la plante et le rangement (critère 2).
    fn bureau_complet(cat: &BTreeMap<String, Fiche>) -> Vec<Acteur> {
        // Zone de 8 × 6 m centrée en (400, 0) : x de 0 à 800, y de -300 à 300 ; mur au nord (y = 300).
        let mut v = vec![
            acteur(
                cat,
                "AD_Bank_Wall",
                "Mur",
                [400.0, 312.0, 192.0],
                [400.0, 12.0, 192.0],
                0.0,
            ),
            acteur(
                cat,
                "CP_ArtDeco_Table_01",
                "Table",
                [200.0, 200.0, 39.0],
                [75.0, 38.0, 39.0],
                0.0,
            ),
            // Chaise devant la table, tournée vers elle (devant +Y à lacet 0).
            acteur(
                cat,
                "CP_ArtDeco_Computer_Chair_01",
                "Chaise",
                [200.0, 100.0, 62.0],
                [48.0, 46.0, 62.0],
                0.0,
            ),
            acteur(
                cat,
                "BP_Furniture_OrnateBooks_A",
                "Livres",
                [180.0, 200.0, 88.0],
                [10.0, 10.0, 10.0],
                0.0,
            ),
            acteur(
                cat,
                "BP_Furniture_OrnateBooks_C",
                "Livres 2",
                [220.0, 200.0, 88.0],
                [10.0, 10.0, 10.0],
                0.0,
            ),
            acteur(
                cat,
                "CP_Prop_DeskComputer_01",
                "Ordinateur",
                [600.0, -200.0, 130.0],
                [128.0, 128.0, 130.0],
                0.0,
            ),
            acteur(
                cat,
                "BP_FineArt_OrnateFrame_E",
                "Cadre 1",
                [100.0, 290.0, 160.0],
                [100.0, 5.0, 70.0],
                0.0,
            ),
            acteur(
                cat,
                "BP_FineArt_OrnateFrame_G",
                "Cadre 2",
                [400.0, 290.0, 160.0],
                [48.0, 6.0, 35.0],
                0.0,
            ),
            acteur(
                cat,
                "BP_FineArt_OrnateFrame_H",
                "Cadre 3",
                [700.0, 290.0, 160.0],
                [60.0, 6.0, 41.0],
                0.0,
            ),
            acteur(
                cat,
                "BP_LightSource_OrnateSconceLight_Bank",
                "Applique",
                [780.0, 0.0, 220.0],
                [20.0, 20.0, 30.0],
                0.0,
            ),
            // Un objet posé sur l'ordinateur de bureau (dessus à 260 cm).
            acteur(
                cat,
                "BP_Furniture_OrnateBooks_A",
                "Livres 3",
                [600.0, -200.0, 270.0],
                [10.0, 10.0, 10.0],
                0.0,
            ),
            acteur(
                cat,
                "BP_GlacierHotel_OrientalRug_B_A",
                "Tapis",
                [400.0, -100.0, 1.5],
                [128.0, 256.0, 1.5],
                0.0,
            ),
        ];
        v.extend([
            acteur(
                cat,
                "BP_Outdoor_SmallPottedPlant_A",
                "Plante 1",
                [40.0, -260.0, 40.0],
                [28.0, 25.0, 40.0],
                0.0,
            ),
            acteur(
                cat,
                "BP_Outdoor_SmallPottedPlant_C",
                "Plante 2",
                [760.0, 260.0, 35.0],
                [18.0, 20.0, 35.0],
                0.0,
            ),
            acteur(
                cat,
                "CP_ArtDeco_Office_Cabinet_01",
                "Armoire",
                [60.0, 0.0, 34.0],
                [27.0, 27.0, 34.0],
                -90.0,
            ),
            acteur(
                cat,
                "CP_ArtDeco_SafetyDeposit_01",
                "Coffres",
                [300.0, -260.0, 60.0],
                [60.0, 30.0, 60.0],
                0.0,
            ),
        ]);
        v
    }

    #[test]
    fn un_bureau_sans_plante_ni_rangement_n_est_pas_conforme() {
        let cat = catalogue_graine();
        let acteurs: Vec<Acteur> = bureau_complet(&cat)
            .into_iter()
            .filter(|a| !a.nom.starts_with("Plante") && a.nom != "Armoire" && a.nom != "Coffres")
            .collect();
        let r = auditer(
            &[bureau(400.0, 0.0)],
            &[(1, 0.0, 400.0)],
            &Passages::default(),
            &acteurs,
        );
        let z = &r["zones"][0];
        assert_eq!(z["ok"], json!(false));
        let manques: Vec<&str> = z["missing"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["category"].as_str().unwrap())
            .collect();
        assert_eq!(manques, ["plante", "rangement"], "{z}");
        assert!(z["issues"].as_array().unwrap().is_empty(), "{z}");
    }

    #[test]
    fn un_bureau_corrige_est_conforme() {
        let cat = catalogue_graine();
        let r = auditer(
            &[bureau(400.0, 0.0)],
            &[(1, 0.0, 400.0)],
            &Passages::default(),
            &bureau_complet(&cat),
        );
        assert_eq!(r["zones"][0]["missing"], json!([]), "{}", r["zones"][0]);
        assert_eq!(r["zones"][0]["issues"], json!([]), "{}", r["zones"][0]);
        assert_eq!(r["score"], json!({ "ok": 1, "total": 1 }));
        assert_eq!(r["ok"], json!(true));
    }

    #[test]
    fn passages_verse_classe_refusee_et_cadre_loin_du_mur() {
        let cat = catalogue_graine();
        let mut a = vec![
            acteur(
                &cat,
                "BP_Outdoor_SmallPottedPlant_A",
                "Sur la porte",
                [400.0, 0.0, 40.0],
                [28.0, 25.0, 40.0],
                0.0,
            ),
            acteur(
                &cat,
                "BP_Outdoor_SmallPottedPlant_C",
                "Sur le chemin",
                [100.0, 150.0, 35.0],
                [18.0, 20.0, 35.0],
                0.0,
            ),
            acteur(
                &cat,
                "CP_ArtDeco_WallArt_08",
                "Refusé",
                [600.0, 290.0, 160.0],
                [64.0, 3.0, 96.0],
                0.0,
            ),
            acteur(
                &cat,
                "BP_FineArt_OrnateFrame_G",
                "Cadre au milieu",
                [400.0, -50.0, 160.0],
                [48.0, 6.0, 35.0],
                0.0,
            ),
        ];
        let mut verse = acteur(
            &cat,
            "X",
            "Jeu",
            [700.0, -200.0, 50.0],
            [50.0, 50.0, 50.0],
            0.0,
        );
        verse.sorte = "verse_device".into();
        a.push(verse);
        let passages = Passages {
            points: vec![(1, 400.0, 0.0, 150.0, "une porte".into())],
            chemins: vec![(1, (0.0, 150.0), (800.0, 150.0), 150.0)],
        };
        let r = auditer(&[bureau(400.0, 0.0)], &[(1, 0.0, 400.0)], &passages, &a);
        let v = regles(&r);
        for attendu in [
            ("bloque", "Sur la porte"),
            ("bloque", "Sur le chemin"),
            ("classe_refusee", "Refusé"),
            ("mural_loin", "Cadre au milieu"),
            ("verse_visible", "Jeu"),
        ] {
            assert!(
                v.contains(&(attendu.0.into(), attendu.1.into())),
                "{attendu:?} absent de {v:?}"
            );
        }
    }

    /// Banc d'essai (#820, ignoré) : audit des acteurs posés dans le vrai UEFN (`POP_FICHES`, relevés par le relais)
    /// d'après le plan du banc (`POP_PLAN_BANC`), avec le catalogue de la graine en base.
    #[tokio::test]
    #[ignore]
    async fn audit_du_banc() {
        let st = crate::test_state().await;
        crate::catalogue_assets::seed(&st.db).await.unwrap();
        crate::modulaire::seed(&st.db).await.unwrap();
        let plan: Value = serde_json::from_str(
            &std::fs::read_to_string(std::env::var("POP_PLAN_BANC").unwrap()).unwrap(),
        )
        .unwrap();
        let fiches: Vec<Value> = serde_json::from_str(
            &std::fs::read_to_string(std::env::var("POP_FICHES").unwrap()).unwrap(),
        )
        .unwrap();
        let cat = catalogue(&st).await.unwrap();
        let acteurs: Vec<Acteur> = fiches
            .iter()
            .filter_map(|x| Acteur::de_la_fiche(x, &cat))
            .collect();
        let (zones, etages, passages) = depuis_plan(&plan);
        let r = auditer(&zones, &etages, &passages, &acteurs);
        println!(
            "AUDIT={}",
            json!({ "score": r["score"], "ok": r["ok"], "missing": r["zones"][0]["missing"], "issues": r["zones"][0]["issues"].as_array().map(|v| v.iter().map(|c| format!("{} {}", c["rule"], c["actor"])).collect::<Vec<_>>()), "outside": r["outside"].as_array().map(|v| v.len()), "counts": r["zones"][0]["counts"] })
        );
    }
}
