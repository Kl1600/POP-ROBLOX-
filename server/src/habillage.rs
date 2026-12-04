//! Habillage par zones (#818) : au lieu d'une dispersion au hasard, chaque zone du plan reçoit ce que son usage
//! implique (kit par usage, repris d'Escape pour les pièces et créé pour l'extérieur), avec les props du catalogue
//! (#815), posés de façon déterministe : contre les bords en regardant la zone, les décorations murales à hauteur des
//! yeux, une table avec un objet dessus et une chaise en face, des groupes plutôt que des props isolés, une grille au
//! centre des grandes zones ; jamais sur un chemin, une porte, un escalier, une apparition ou un objectif. Une zone
//! déjà complète ne reçoit rien. Outil MCP seulement : les messages sont lus par les IA (décision du 28/11).
use crate::{error::AppError, AppState};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Kits par usage : catégories (« a+b » : l'une ou l'autre compte) → nombre fixe (« 3 ») ou un pour N m² (« /70 »).
/// Les pièces reprennent les kits d'Escape (dress_rooms.KITS) ; l'extérieur est nouveau.
pub const KITS: &[(&str, &[(&str, &str)])] = &[
    (
        "bureau",
        &[
            ("surface", "1"),
            ("chaise", "1"),
            ("sur_surface+console", "3"),
            ("mural", "3"),
            ("plante", "2"),
            ("rangement", "2"),
            ("lumiere", "1"),
            ("tapis", "1"),
        ],
    ),
    (
        "securite",
        &[
            ("surface+console", "3"),
            ("chaise", "1"),
            ("rangement", "2"),
            ("mural", "2"),
            ("lumiere", "1"),
            ("plante", "1"),
        ],
    ),
    (
        "controle",
        &[
            ("console+surface", "3"),
            ("chaise", "2"),
            ("mural", "2"),
            ("lumiere", "1"),
            ("plante", "1"),
        ],
    ),
    (
        "reserve",
        &[("rangement+valeur", "5"), ("sol", "2"), ("lumiere", "1")],
    ),
    (
        "labo",
        &[
            ("surface+console", "3"),
            ("sur_surface+exposition", "4"),
            ("chaise", "1"),
            ("rangement", "2"),
            ("plante", "1"),
            ("lumiere", "1"),
            ("mural", "1"),
        ],
    ),
    (
        "galerie",
        &[
            ("exposition", "/70"),
            ("siege+chaise", "/180"),
            ("mural", "/90"),
            ("plante", "/90"),
            ("sol", "/120"),
            ("lumiere", "/120"),
            ("tapis", "/220"),
        ],
    ),
    (
        "salon",
        &[
            ("siege+chaise", "4"),
            ("plante", "2"),
            ("tapis", "1"),
            ("lumiere", "1"),
        ],
    ),
    (
        "couloir",
        &[
            ("rangement+sol+plante", "3"),
            ("lumiere", "1"),
            ("mural", "1"),
        ],
    ),
    (
        "tresor",
        &[("valeur", "6"), ("exposition+sol", "2"), ("lumiere", "2")],
    ),
    ("serre", &[("plante", "/55"), ("sol+exposition", "/120")]),
    (
        "banque",
        &[
            ("surface", "2"),
            ("siege+chaise", "4"),
            ("plante", "2"),
            ("sol", "2"),
            ("mural", "3"),
            ("lumiere", "2"),
            ("tapis", "1"),
        ],
    ),
    (
        "interieur",
        &[
            ("siege+chaise", "/40"),
            ("surface", "/70"),
            ("plante", "/50"),
            ("mural", "/40"),
            ("lumiere", "/70"),
            ("tapis", "/150"),
            ("rangement", "/90"),
        ],
    ),
    (
        "place",
        &[
            ("repere+exposition", "1"),
            ("siege", "/120"),
            ("plante+vegetation_basse+vegetation_haute", "/110"),
            ("eclairage_exterieur+lumiere", "/150"),
            ("mobilier_urbain+sol", "/150"),
        ],
    ),
    (
        "jardin",
        &[
            ("vegetation_haute", "/80"),
            ("plante+vegetation_basse", "/40"),
            ("siege", "/150"),
            ("sol", "/120"),
            ("exposition+repere", "1"),
        ],
    ),
    (
        "parc",
        &[
            ("vegetation_haute", "/70"),
            ("plante+vegetation_basse", "/40"),
            ("siege", "/80"),
            ("eclairage_exterieur+lumiere", "/120"),
            ("mobilier_urbain+sol", "/150"),
        ],
    ),
    (
        "rue",
        &[
            ("eclairage_exterieur+lumiere", "/70"),
            ("mobilier_urbain+sol", "/60"),
            ("vehicule", "/250"),
            ("plante+vegetation_basse", "/150"),
            ("cloture", "/300"),
        ],
    ),
    (
        "arene",
        &[
            ("rangement+cloture", "/40"),
            ("eclairage_exterieur+lumiere", "/150"),
        ],
    ),
    (
        "base",
        &[
            ("rangement+valeur", "/30"),
            ("console+surface", "2"),
            ("eclairage_exterieur+lumiere", "/90"),
            ("mural", "1"),
        ],
    ),
    (
        "point-de-vue",
        &[
            ("siege", "/40"),
            ("eclairage_exterieur+lumiere", "/80"),
            ("plante+vegetation_basse", "/60"),
        ],
    ),
    (
        "chemin",
        &[
            ("eclairage_exterieur+lumiere", "/90"),
            ("vegetation_basse+plante", "/60"),
        ],
    ),
];

/// Usages du plan qui sont des extérieurs (pas de décoration murale, lumières au sol).
pub fn exterieur(kit: &str) -> bool {
    matches!(
        kit,
        "place" | "jardin" | "parc" | "rue" | "arene" | "base" | "point-de-vue" | "chemin"
    )
}

fn refus(m: impl Into<String>) -> AppError {
    AppError::BadRequest(m.into())
}

/// Un prop du catalogue.
#[derive(Clone, Debug)]
pub struct Prop {
    pub class: String,
    pub nom: String,
    pub set: String,
    pub categorie: String,
    pub flags: Vec<String>,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Prop {
    fn l(&self, i: usize) -> f64 {
        self.max[i] - self.min[i]
    }
    fn a(&self, f: &str) -> bool {
        self.flags.iter().any(|x| x == f)
    }
}

/// Objets qu'une table peut porter : un pour 70 cm de largeur, de un à trois.
fn place_sur(t: &Prop) -> f64 {
    (t.l(0) / 70.0).floor().clamp(1.0, 3.0)
}

/// Quantité demandée par une ligne de kit pour une surface en m².
pub fn quantite(q: &str, m2: f64) -> usize {
    match q.strip_prefix('/') {
        Some(n) => {
            let n: f64 = n.parse().unwrap_or(100.0);
            (m2 / n).round().max(if m2 >= n / 2.0 { 1.0 } else { 0.0 }) as usize
        }
        None => q.parse().unwrap_or(0),
    }
}

/// Une zone à habiller, dans son repère : centre, demi-tailles (u le long de X tourné, v le long de Y tourné), rotation.
#[derive(Clone, Debug)]
pub struct Zone {
    pub nom: String,
    pub kit: String,
    pub cx: f64,
    pub cy: f64,
    pub z: f64,
    pub du: f64,
    pub dv: f64,
    pub rot: f64,
}

impl Zone {
    /// Repère de la zone → monde.
    pub fn monde(&self, u: f64, v: f64) -> (f64, f64) {
        let (s, c) = self.rot.to_radians().sin_cos();
        (self.cx + u * c - v * s, self.cy + u * s + v * c)
    }
    /// Monde → repère de la zone.
    pub fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let (s, c) = self.rot.to_radians().sin_cos();
        let (dx, dy) = (x - self.cx, y - self.cy);
        (dx * c + dy * s, -dx * s + dy * c)
    }
    pub fn dedans(&self, x: f64, y: f64, marge: f64) -> bool {
        let (u, v) = self.local(x, y);
        u.abs() <= self.du + marge && v.abs() <= self.dv + marge
    }
    pub fn m2(&self) -> f64 {
        4.0 * self.du * self.dv / 10_000.0
    }
}

/// Ce qu'il faut garder libre : cercles (x, y, rayon) et segments (x0, y0, x1, y1, demi-largeur).
#[derive(Clone, Debug, Default)]
pub struct Libre {
    pub cercles: Vec<(f64, f64, f64)>,
    pub segments: Vec<(f64, f64, f64, f64, f64)>,
    /// Emprises déjà occupées (min x, min y, max x, max y).
    pub boites: Vec<[f64; 4]>,
}

fn dist_segment(px: f64, py: f64, s: &(f64, f64, f64, f64, f64)) -> f64 {
    let (dx, dy) = (s.2 - s.0, s.3 - s.1);
    let l2 = (dx * dx + dy * dy).max(1e-6);
    let t = (((px - s.0) * dx + (py - s.1) * dy) / l2).clamp(0.0, 1.0);
    ((px - s.0 - t * dx).powi(2) + (py - s.1 - t * dy).powi(2)).sqrt()
}

impl Libre {
    /// L'emprise (boîte alignée) touche-t-elle un passage gardé libre ou un prop déjà là ?
    fn bloque(&self, b: [f64; 4]) -> bool {
        let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let r = ((b[2] - b[0]).powi(2) + (b[3] - b[1]).powi(2)).sqrt() / 2.0;
        self.cercles
            .iter()
            .any(|c| ((cx - c.0).powi(2) + (cy - c.1).powi(2)).sqrt() < c.2 + r)
            || self
                .segments
                .iter()
                .any(|s| dist_segment(cx, cy, s) < s.4 + r)
            || self.boites.iter().any(|o| {
                b[0] < o[2] + 30.0 && o[0] < b[2] + 30.0 && b[1] < o[3] + 30.0 && o[1] < b[3] + 30.0
            })
    }
}

/// Une pose : classe, position, lacet, nom, catégorie (pour compter), sans collision (plantes).
#[derive(Clone, Debug)]
pub struct Pose {
    pub class: String,
    pub location: [f64; 3],
    pub yaw: f64,
    pub categorie: String,
    pub nom: String,
    pub collision: bool,
}

/// Pose un prop centré en (u, v) du repère de zone, son devant tourné vers `face` (degrés, dans le repère de zone ;
/// le devant d'un prop regarde +Y à lacet 0), son bas à `zb`. Rend la pose et son emprise monde.
fn poser(z: &Zone, p: &Prop, u: f64, v: f64, face: f64, zb: f64, nom: String) -> (Pose, [f64; 4]) {
    let yaw = face - 90.0 + z.rot;
    let (wx, wy) = z.monde(u, v);
    let (s, c) = yaw.to_radians().sin_cos();
    let (ox, oy) = ((p.min[0] + p.max[0]) / 2.0, (p.min[1] + p.max[1]) / 2.0);
    let (rx, ry) = (ox * c - oy * s, ox * s + oy * c);
    let base = if p.a("pose_par_origine") || p.a("pivot") {
        0.0
    } else {
        p.min[2]
    };
    let (hx, hy) = (
        (p.l(0) / 2.0 * c).abs() + (p.l(1) / 2.0 * s).abs(),
        (p.l(0) / 2.0 * s).abs() + (p.l(1) / 2.0 * c).abs(),
    );
    (
        Pose {
            class: p.class.clone(),
            location: [wx - rx, wy - ry, zb - base],
            yaw: ((yaw % 360.0) + 360.0) % 360.0,
            categorie: p.categorie.clone(),
            nom,
            collision: !p.a("sans_collision"),
        },
        [wx - hx, wy - hy, wx + hx, wy + hy],
    )
}

/// Le plan d'habillage d'une zone : ce que son kit demande encore (`deja` : compte par catégorie de ce qu'elle a),
/// avec les props `choix` (par catégorie, du thème d'abord), posé sans rien bloquer.
pub fn habiller(
    z: &Zone,
    deja: &BTreeMap<String, usize>,
    choix: &BTreeMap<String, Vec<Prop>>,
    libre: &mut Libre,
) -> Result<(Vec<Pose>, Vec<String>), AppError> {
    habiller_densite(z, deja, choix, libre, 1.0)
}

/// Comme `habiller`, avec les quantités « par m² » du kit multipliées par `densite` (banc de notation, #844).
pub fn habiller_densite(
    z: &Zone,
    deja: &BTreeMap<String, usize>,
    choix: &BTreeMap<String, Vec<Prop>>,
    libre: &mut Libre,
    densite: f64,
) -> Result<(Vec<Pose>, Vec<String>), AppError> {
    let kit = KITS
        .iter()
        .find(|(k, _)| *k == z.kit)
        .ok_or_else(|| {
            refus(format!(
                "Kit d'habillage inconnu « {} » : {}.",
                z.kit,
                KITS.iter().map(|k| k.0).collect::<Vec<_>>().join(", ")
            ))
        })?
        .1;
    let ext = exterieur(&z.kit);
    let mut demande: Vec<(String, usize)> = vec![];
    for (cats, q) in kit {
        let n = if q.starts_with('/') {
            (quantite(q, z.m2()) as f64 * densite).round() as usize
        } else {
            quantite(q, z.m2())
        };
        let a: usize = cats
            .split('+')
            .map(|c| deja.get(c).copied().unwrap_or(0))
            .sum();
        if n > a {
            demande.push((cats.to_string(), n - a));
        }
    }
    let mut poses: Vec<Pose> = vec![];
    let mut manques: Vec<String> = vec![];
    // Prop d'une ligne « a+b » : la première catégorie qui a des props, à tour de rôle (déterministe).
    let mut tour: BTreeMap<String, usize> = BTreeMap::new();
    let mut prendre = |cats: &str, max_l: f64, min_h: f64| -> Option<Prop> {
        // Un tapis peut être long : il suit le grand côté de la zone.
        let max_l = if cats.starts_with("tapis") {
            2.0 * z.du.max(z.dv) * 0.9
        } else {
            max_l
        };
        let k = tour.entry(cats.to_string()).or_insert(0);
        let liste: Vec<&Prop> = cats
            .split('+')
            .flat_map(|c| choix.get(c).into_iter().flatten())
            .filter(|p| p.l(0).max(p.l(1)) <= max_l && p.l(2) >= min_h)
            .collect();
        if liste.is_empty() {
            return None;
        }
        let p = liste[*k % liste.len()].clone();
        *k += 1;
        Some(p)
    };
    // Emplacements le long des bords (repère de zone) : (u, v, direction vers l'intérieur en degrés, longueur dispo).
    let pas = if ext { 300.0 } else { 200.0 };
    let mut bords: Vec<(f64, f64, f64)> = vec![];
    for (axe_u, fixe, face) in [
        (true, -z.dv, 90.0),
        (true, z.dv, 270.0),
        (false, -z.du, 0.0),
        (false, z.du, 180.0),
    ] {
        let l = if axe_u { z.du } else { z.dv };
        let n = ((2.0 * l - 2.0 * pas / 2.0) / pas).floor().max(0.0) as i64 + 1;
        for i in 0..n {
            let t = -l + pas / 2.0 + i as f64 * pas + (2.0 * l - pas * n as f64) / 2.0;
            if axe_u {
                bords.push((t, fixe, face));
            } else {
                bords.push((fixe, t, face));
            }
        }
    }
    // Dans une grande zone dehors, un second rang à 6 m des bords.
    if ext && z.du > 900.0 && z.dv > 900.0 {
        let interieurs: Vec<(f64, f64, f64)> = bords
            .iter()
            .map(|(u, v, f)| {
                let (cu, cv) = (
                    u + f.to_radians().cos() * 600.0,
                    v + f.to_radians().sin() * 600.0,
                );
                (cu, cv, *f)
            })
            .filter(|(u, v, _)| u.abs() <= z.du - 600.0 + 1.0 || v.abs() <= z.dv - 600.0 + 1.0)
            .filter(|(u, v, _)| u.abs() <= z.du - 599.0 && v.abs() <= z.dv - 599.0)
            .collect();
        bords.extend(interieurs);
    }
    // Dehors, des groupes de trois (un principal et ses voisins) séparés par un emplacement laissé vide.
    if ext {
        bords = bords
            .into_iter()
            .enumerate()
            .filter(|(i, _)| i % 4 != 3)
            .map(|(_, b)| b)
            .collect();
    }
    let mut libres_bord: Vec<bool> = vec![true; bords.len()];
    // Les décorations murales ont leurs propres emplacements, à hauteur des yeux, au-dessus des meubles.
    let mut libres_mur: Vec<bool> = vec![true; bords.len()];
    let max_l = (z.du.min(z.dv) * 2.0 * 0.6).max(100.0);
    let mut compteur = 0usize;
    let mut nom = |cat: &str| {
        compteur += 1;
        format!("Habillage · {} · {cat} {compteur}", z.nom)
    };
    // Pose contre un bord libre : recule de la moitié de la profondeur (et 40 cm de jeu pour un éventuel mur).
    let contre_bord = |p: &Prop,
                       libre: &mut Libre,
                       libres_bord: &mut Vec<bool>,
                       nom: String,
                       mural: bool|
     -> Option<(Pose, [f64; 4], f64, f64, f64)> {
        for (i, (u, v, face)) in bords.iter().enumerate() {
            if !libres_bord[i] {
                continue;
            }
            let recul = if mural {
                30.0 + p.l(1) / 2.0
            } else {
                40.0 + p.l(1) / 2.0
            };
            let (du, dv) = (
                face.to_radians().cos() * recul,
                face.to_radians().sin() * recul,
            );
            let (cu, cv) = (u + du, v + dv);
            // Un cadre sans « face avant » dont toute l'épaisseur est derrière le pivot (+Y) a sa face peinte au
            // pivot : son devant regarde -Y, on le retourne (vérifié dans UEFN ; un cadre symétrique ne bouge pas). Une décoration murale a son milieu à hauteur des yeux (1,60 m).
            let face_pose = if mural && !p.a("face_avant") && p.min[1] > -1.0 && p.max[1] > 1.0 {
                face + 180.0
            } else {
                *face
            };
            let (mut pose, b) = poser(z, p, cu, cv, face_pose, z.z, nom.clone());
            if mural {
                pose.location[2] = z.z + 160.0 - (p.min[2] + p.max[2]) / 2.0;
            }
            let coins_dedans = [(b[0], b[1]), (b[2], b[3])]
                .iter()
                .all(|(x, y)| z.dedans(*x, *y, 5.0));
            if coins_dedans && (mural || !libre.bloque(b)) {
                libres_bord[i] = false;
                return Some((pose, b, cu, cv, *face));
            }
        }
        None
    };
    // Grille au centre (grandes zones), du centre vers l'extérieur.
    let mut grille: Vec<(f64, f64)> = vec![(0.0, 0.0)];
    let g = if ext { 500.0 } else { 600.0 };
    let (nu, nv) = (
        ((z.du - 300.0) / g).floor().max(0.0) as i64,
        ((z.dv - 300.0) / g).floor().max(0.0) as i64,
    );
    for i in -nu..=nu {
        for j in -nv..=nv {
            if i != 0 || j != 0 {
                grille.push((i as f64 * g, j as f64 * g));
            }
        }
    }
    // Les centres des quarts de la zone : la place d'un repère quand le centre est pris (croisement de chemins).
    for (su, sv) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        grille.push((su * z.du / 2.0, sv * z.dv / 2.0));
    }
    grille.sort_by(|a, b| (a.0.hypot(a.1)).total_cmp(&b.0.hypot(b.1)));
    let au_centre = |p: &Prop,
                     libre: &mut Libre,
                     grille: &mut Vec<(f64, f64)>,
                     nom: String|
     -> Option<(Pose, [f64; 4])> {
        // Un prop long (tapis) suit le grand côté de la zone.
        let face = if (p.l(1) > p.l(0)) == (z.du > z.dv) {
            0.0
        } else {
            270.0
        };
        while let Some(pos) = (!grille.is_empty()).then(|| grille.remove(0)) {
            let (pose, b) = poser(z, p, pos.0, pos.1, face, z.z, nom.clone());
            if [(b[0], b[1]), (b[2], b[3])]
                .iter()
                .all(|(x, y)| z.dedans(*x, *y, 0.0))
                && !libre.bloque(b)
            {
                return Some((pose, b));
            }
        }
        None
    };
    // Tables d'abord (les chaises et les objets posés dessus en dépendent).
    demande.sort_by_key(|(c, _)| match c.split('+').next().unwrap_or("") {
        "surface" | "console" => 0,
        "repere" | "exposition" => 1,
        "chaise" => 2,
        "sur_surface" => 3,
        _ => 4,
    });
    // Dehors, les catégories posées contre les bords alternent (un banc, une plante, un réverbère…) : des groupes
    // mélangés plutôt qu'une rangée de bancs puis une rangée de plantes.
    let demande: Vec<(String, usize)> = if ext {
        let (centre, bord): (Vec<_>, Vec<_>) = demande.into_iter().partition(|(c, _)| {
            matches!(
                c.split('+').next().unwrap_or(""),
                "repere" | "exposition" | "tapis" | "vegetation_haute"
            )
        });
        let mut reste: Vec<(String, usize)> = bord;
        let mut alterne: Vec<(String, usize)> = vec![];
        while reste.iter().any(|r| r.1 > 0) {
            for r in reste.iter_mut().filter(|r| r.1 > 0) {
                alterne.push((r.0.clone(), 1));
                r.1 -= 1;
            }
        }
        centre.into_iter().chain(alterne).collect()
    } else {
        demande
    };
    let mut tables: Vec<(Pose, Prop, f64, f64, f64)> = vec![];
    for (cats, n) in demande {
        let premiere = cats.split('+').next().unwrap_or("").to_string();
        for _ in 0..n {
            // Tailles : une plante d'intérieur reste petite ; dehors, rien de plus de 6 m contre un bord.
            let max_cat = match premiere.as_str() {
                "plante" if !ext => max_l.min(150.0),
                "vegetation_haute" | "repere" | "exposition" | "tapis" => max_l,
                _ if ext => max_l.min(600.0),
                _ => max_l,
            };
            // Plus de place sur les tables : « sur_surface+console » devient une console contre un mur.
            let table_libre = tables.iter().any(|t| t.2 < place_sur(&t.1));
            let cats_ici = if premiere == "sur_surface" && !table_libre && cats.contains('+') {
                cats.split('+')
                    .filter(|c| *c != "sur_surface")
                    .collect::<Vec<_>>()
                    .join("+")
            } else {
                cats.clone()
            };
            // Repli au sol : seulement une console qui tient debout.
            let min_h = if cats_ici != cats && !ext { 80.0 } else { 0.0 };
            let Some(p) = prendre(&cats_ici, max_cat, min_h) else {
                manques.push(cats.clone());
                break;
            };
            let cat = p.categorie.clone();
            let posee = match premiere.as_str() {
                // Sur une table : autant d'objets que sa largeur le permet (un pour 70 cm, trois au plus), répartis.
                "sur_surface" if tables.iter().any(|t| t.2 < place_sur(&t.1)) => {
                    let t = tables.iter_mut().find(|t| t.2 < place_sur(&t.1)).unwrap();
                    // Centre du dessus : le pivot de la table plus le centre de ses bornes, tourné.
                    let (s, co) = t.0.yaw.to_radians().sin_cos();
                    let (ox, oy) = (
                        (t.1.min[0] + t.1.max[0]) / 2.0,
                        (t.1.min[1] + t.1.max[1]) / 2.0,
                    );
                    let (tu, tv) = z.local(
                        t.0.location[0] + ox * co - oy * s,
                        t.0.location[1] + ox * s + oy * co,
                    );
                    let n = place_sur(&t.1);
                    let decal = ((t.2 + 0.5) / n - 0.5) * t.1.l(0) * 0.8;
                    let face = t.4;
                    // Le long de la table (perpendiculaire à son devant).
                    let (du, dv) = (
                        (face + 90.0).to_radians().cos() * decal,
                        (face + 90.0).to_radians().sin() * decal,
                    );
                    let haut = t.0.location[2] + t.1.max[2];
                    t.2 += 1.0;
                    let (pose, _) = poser(z, &p, tu + du, tv + dv, face, haut, nom(&cat));
                    Some(pose)
                }
                // Un petit objet de table ne se pose jamais par terre (les lampes de table d'Escape en rangées).
                "sur_surface" if cat == "sur_surface" => None,
                // En face d'une table, tournée vers elle, à moins de 1,6 m.
                "chaise" if !tables.is_empty() => {
                    let t = tables.iter().find(|t| t.3.is_finite()).cloned();
                    match t {
                        Some((tp, tprop, _, _, face)) => {
                            let (u, v) = z.local(tp.location[0], tp.location[1]);
                            let recul = tprop.l(1) / 2.0 + 45.0 + p.l(1) / 2.0;
                            let (cu, cv) = (
                                u + face.to_radians().cos() * recul,
                                v + face.to_radians().sin() * recul,
                            );
                            let (pose, b) = poser(z, &p, cu, cv, face + 180.0, z.z, nom(&cat));
                            libre.boites.push(b);
                            if let Some(tt) = tables.iter_mut().find(|t| t.3.is_finite()) {
                                tt.3 = f64::NAN;
                            }
                            Some(pose)
                        }
                        None => contre_bord(&p, libre, &mut libres_bord, nom(&cat), false).map(
                            |(pose, b, ..)| {
                                libre.boites.push(b);
                                pose
                            },
                        ),
                    }
                }
                // À l'intérieur, une petite lumière (applique, brasero suspendu) s'accroche au mur (Escape).
                "lumiere" if !ext && cat == "lumiere" && p.l(0).max(p.l(1)) <= 90.0 => {
                    contre_bord(&p, libre, &mut libres_mur, nom(&cat), true).map(|mut x| {
                        x.0.location[2] += 60.0;
                        x.0
                    })
                }
                "mural" => {
                    if ext {
                        None
                    } else {
                        contre_bord(&p, libre, &mut libres_mur, nom(&cat), true).map(|x| x.0)
                    }
                }
                // Un tapis passe sous les meubles : seuls les passages gardés libres comptent.
                "tapis" => {
                    let mut passages = Libre {
                        cercles: libre.cercles.clone(),
                        segments: libre.segments.clone(),
                        boites: vec![],
                    };
                    au_centre(&p, &mut passages, &mut grille, nom(&cat)).map(|x| x.0)
                }
                "repere" | "exposition" | "vegetation_haute" => {
                    au_centre(&p, libre, &mut grille, nom(&cat)).map(|(pose, b)| {
                        if cat != "tapis" {
                            libre.boites.push(b);
                        }
                        pose
                    })
                }
                // Une console au sol doit tenir debout (borne, terminal) : pas une caisse enregistreuse par terre.
                "sur_surface" | "console" if cat == "console" && p.l(2) < 80.0 && !ext => None,
                _ => contre_bord(&p, libre, &mut libres_bord, nom(&cat), false)
                    .map(|(pose, b, cu, cv, face)| {
                        libre.boites.push(b);
                        if cat == "surface" || cat == "console" {
                            let _ = (cu, cv);
                            tables.push((pose.clone(), p.clone(), 0.0, 0.0, face));
                        }
                        pose
                    })
                    // Dehors, quand les bords sont pleins : sur la grille du centre (îlots d'une grande place).
                    .or_else(|| {
                        if !ext {
                            return None;
                        }
                        au_centre(&p, libre, &mut grille, nom(&cat)).map(|(pose, b)| {
                            libre.boites.push(b);
                            pose
                        })
                    }),
            };
            match posee {
                Some(x) => poses.push(x),
                None => {
                    manques.push(cats.clone());
                    break;
                }
            }
        }
    }
    manques.sort();
    manques.dedup();
    Ok((poses, manques))
}

/// Usage du plan (#816) → kit d'habillage.
pub fn kit_de_l_usage(u: &str) -> Option<&'static str> {
    KITS.iter().map(|k| k.0).find(|k| *k == u)
}

/// Les props vérifiés du catalogue, par catégorie ; ceux du thème (`themes` : sets ou mots du brief) d'abord, et
/// seuls s'il y en a dans la catégorie.
pub async fn props(
    st: &AppState,
    themes: &[String],
) -> Result<BTreeMap<String, Vec<Prop>>, AppError> {
    let rows: Vec<(String, String, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT class, name, set_name, category, flags, bounds FROM fortnite_assets WHERE status = 'verifie' AND category NOT IN ('', 'structure', 'particules', 'vehicule') AND bounds IS NOT NULL ORDER BY class",
    )
    .fetch_all(&st.db)
    .await?;
    let corps: BTreeMap<String, (f64, f64)> = sqlx::query_as::<_, (String, String)>(
        "SELECT class, body FROM fortnite_assets WHERE body IS NOT NULL",
    )
    .fetch_all(&st.db)
    .await?
    .into_iter()
    .filter_map(|(c, b)| {
        let v: Value = serde_json::from_str(&b).ok()?;
        Some((c, (v[0].as_f64()?, v[1].as_f64()?)))
    })
    .collect();
    let mut tous: BTreeMap<String, Vec<Prop>> = BTreeMap::new();
    for (class, nom, set, cat, flags, bounds) in rows {
        // Une lumière suspendue ne se pose pas au sol (son pivot est en haut : elle pendrait sous le sol).
        if nom.to_lowercase().contains("hanging") && cat != "mural" {
            continue;
        }
        let b: Value = bounds
            .and_then(|b| serde_json::from_str(&b).ok())
            .unwrap_or_default();
        let v = |k: &str| -> Option<[f64; 3]> {
            let a = b[k].as_array()?;
            Some([
                a.first()?.as_f64()?,
                a.get(1)?.as_f64()?,
                a.get(2)?.as_f64()?,
            ])
        };
        let (Some(mut min), Some(mut max)) = (v("min"), v("max")) else {
            continue;
        };
        // Lumière posée par son pivot (#815) : ses bornes sont la portée de sa lumière ; on garde la taille du corps.
        if flags.split(',').any(|f| f == "pivot") {
            if let Some(b) = corps.get(&class) {
                (min, max) = ([-b.0 / 2.0, -b.0 / 2.0, 0.0], [b.0 / 2.0, b.0 / 2.0, b.1]);
            }
        }
        tous.entry(cat.clone()).or_default().push(Prop {
            class,
            nom,
            set,
            categorie: cat,
            flags: flags
                .split(',')
                .filter(|f| !f.is_empty())
                .map(String::from)
                .collect(),
            min,
            max,
        });
    }
    let themes: Vec<String> = themes
        .iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| t.len() >= 3)
        .collect();
    for liste in tous.values_mut() {
        let du_theme: Vec<Prop> = liste
            .iter()
            .filter(|p| {
                themes
                    .iter()
                    .any(|t| p.set.to_lowercase().contains(t) || p.class.to_lowercase().contains(t))
            })
            .cloned()
            .collect();
        if !du_theme.is_empty() {
            *liste = du_theme;
        }
    }
    Ok(tous)
}

/// Une zone du plan (zone tournée, cercle dans son carré inscrit, polygone dans son emprise) et son étage `e`, avec
/// son nom et son usage ; `None` pour un objet qui n'est pas une zone.
pub fn zone_du_plan(o: &Value, e: &Value) -> Option<Zone> {
    let f = |o: &Value, k: &str| o[k].as_f64().unwrap_or(0.0);
    let pts: Vec<(f64, f64)> = o["points"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
        .collect();
    let z = match o["kind"].as_str().unwrap_or("") {
        "zone" => Zone {
            nom: String::new(),
            kit: String::new(),
            cx: f(o, "x"),
            cy: f(o, "y"),
            z: 0.0,
            du: f(o, "w") / 2.0,
            dv: f(o, "h") / 2.0,
            rot: f(o, "rotation"),
        },
        // Un cercle est habillé dans son carré inscrit.
        "cercle" => Zone {
            nom: String::new(),
            kit: String::new(),
            cx: f(o, "x"),
            cy: f(o, "y"),
            z: 0.0,
            du: f(o, "w") * 0.35,
            dv: f(o, "w") * 0.35,
            rot: 0.0,
        },
        "polygone" if pts.len() >= 3 => {
            let (x0, x1) = (
                pts.iter().map(|p| p.0).fold(f64::MAX, f64::min),
                pts.iter().map(|p| p.0).fold(f64::MIN, f64::max),
            );
            let (y0, y1) = (
                pts.iter().map(|p| p.1).fold(f64::MAX, f64::min),
                pts.iter().map(|p| p.1).fold(f64::MIN, f64::max),
            );
            Zone {
                nom: String::new(),
                kit: String::new(),
                cx: (x0 + x1) / 2.0,
                cy: (y0 + y1) / 2.0,
                z: 0.0,
                du: (x1 - x0) / 2.0,
                dv: (y1 - y0) / 2.0,
                rot: 0.0,
            }
        }
        _ => return None,
    };
    let nom = o["name"]
        .as_str()
        .filter(|n| !n.trim().is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("zone {}", o["id"]));
    Some(Zone {
        nom,
        kit: o["usage"].as_str().unwrap_or("").to_string(),
        z: e["z_min"].as_f64().unwrap_or(0.0),
        ..z
    })
}

/// `dress_zone` : la zone (objet du plan `zone_id`, ou `box` {min, max, name}), son kit (`kit`, sinon l'usage de la
/// zone), ce qu'elle a déjà et ce qui doit rester libre ; rend les arguments de l'action `dress_build`, ou `None` si la
/// zone est déjà complète, et un résumé.
pub async fn preparer(
    st: &AppState,
    mid: i64,
    a: &Value,
) -> Result<(Option<Value>, Value), AppError> {
    let plan = crate::plan2d::plan(st, mid).await?;
    let objets = plan["objects"].as_array().cloned().unwrap_or_default();
    let etages = plan["floors"].as_array().cloned().unwrap_or_default();
    let f = |o: &Value, k: &str| o[k].as_f64().unwrap_or(0.0);
    let (mut zone, etage) = if let Some(id) = a["zone_id"].as_i64() {
        let o = objets
            .iter()
            .find(|o| o["id"].as_i64() == Some(id))
            .ok_or_else(|| refus(format!("Zone {id} introuvable dans le plan (get_plan).")))?;
        let e = etages
            .iter()
            .find(|e| e["id"] == o["floor_id"])
            .cloned()
            .unwrap_or_default();
        let z = zone_du_plan(o, &e).ok_or_else(|| {
            refus(format!(
                "L'objet {id} du plan n'est pas une zone (zone, cercle ou polygone)."
            ))
        })?;
        (z, e)
    } else if let (Some(min), Some(max)) = (a["box"]["min"].as_array(), a["box"]["max"].as_array())
    {
        let g = |v: &Vec<Value>, i: usize| v.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0);
        let z = Zone {
            nom: a["box"]["name"].as_str().unwrap_or("zone").to_string(),
            kit: String::new(),
            cx: (g(min, 0) + g(max, 0)) / 2.0,
            cy: (g(min, 1) + g(max, 1)) / 2.0,
            z: g(min, 2),
            du: (g(max, 0) - g(min, 0)).abs() / 2.0,
            dv: (g(max, 1) - g(min, 1)).abs() / 2.0,
            rot: 0.0,
        };
        let e = etages
            .iter()
            .find(|e| f(e, "z_min") <= z.z + 1.0 && z.z < f(e, "z_max"))
            .cloned()
            .unwrap_or_default();
        (z, e)
    } else {
        return Err(refus(
            "Donnez zone_id (une zone du plan, voir get_plan) ou box {min, max, name} en cm.",
        ));
    };
    if let Some(k) = a["kit"].as_str().filter(|k| !k.trim().is_empty()) {
        zone.kit = k.trim().to_string();
    }
    if kit_de_l_usage(&zone.kit).is_none() {
        return Err(refus(format!(
            "Pas de kit d'habillage pour « {} » : donnez kit ({}) ou un usage à la zone (edit_plan).",
            if zone.kit.is_empty() { "zone sans usage" } else { &zone.kit },
            KITS.iter().map(|k| k.0).collect::<Vec<_>>().join(", ")
        )));
    }
    if zone.du < 150.0 || zone.dv < 150.0 {
        return Err(refus(
            "Zone trop petite pour être habillée (3 m × 3 m au moins).",
        ));
    }
    // Ce qui doit rester libre, sur le même étage : chemins, portes, apparitions, objectifs, escaliers.
    let mut libre = Libre::default();
    for o in objets.iter().filter(|o| o["floor_id"] == etage["id"]) {
        let pts: Vec<(f64, f64)> = o["points"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
            .collect();
        match o["kind"].as_str().unwrap_or("") {
            "chemin" => libre.segments.extend(
                pts.windows(2)
                    .map(|w| (w[0].0, w[0].1, w[1].0, w[1].1, 200.0)),
            ),
            "appareil" => libre.cercles.push((
                f(o, "x"),
                f(o, "y"),
                if o["device"] == "porte" { 300.0 } else { 200.0 },
            )),
            "zone" if matches!(o["usage"].as_str(), Some("escalier" | "chemin")) => {
                let (r, w, h) = (
                    f(o, "rotation").to_radians(),
                    f(o, "w") / 2.0,
                    f(o, "h") / 2.0,
                );
                let (hx, hy) = (
                    (w * r.cos()).abs() + (h * r.sin()).abs(),
                    (w * r.sin()).abs() + (h * r.cos()).abs(),
                );
                libre.boites.push([
                    f(o, "x") - hx,
                    f(o, "y") - hy,
                    f(o, "x") + hx,
                    f(o, "y") + hy,
                ]);
            }
            _ => {}
        }
    }
    // Ce que la zone contient déjà (dernier état connu du niveau) : compté par catégorie, et gardé libre.
    let noms: Vec<(String, String)> =
        sqlx::query_as("SELECT name, category FROM fortnite_assets WHERE category != ''")
            .fetch_all(&st.db)
            .await?;
    let categorie: BTreeMap<String, String> = noms
        .into_iter()
        .map(|(n, c)| (n.to_lowercase(), c))
        .collect();
    let snap = crate::uefn::snapshot(st, mid).await?;
    let mut deja: BTreeMap<String, usize> = BTreeMap::new();
    for x in &snap.actors {
        let (Some(c), Some(e)) = (
            x["bounds"]["center"].as_array(),
            x["bounds"]["extent"].as_array(),
        ) else {
            continue;
        };
        let g = |v: &Vec<Value>, i: usize| v.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0);
        if x["hidden"].as_bool() == Some(true)
            || !zone.dedans(g(c, 0), g(c, 1), 0.0)
            || g(c, 2) - g(e, 2) > zone.z + 250.0
            || g(c, 2) + g(e, 2) < zone.z + 10.0
        {
            continue;
        }
        let classe = x["class"].as_str().unwrap_or("").to_lowercase();
        if let Some(cat) = categorie.get(classe.strip_suffix("_c").unwrap_or(&classe)) {
            *deja.entry(cat.clone()).or_default() += 1;
        }
        // Les grands volumes (sols, murs) ne bloquent pas : seulement ce qui tient dans la zone.
        if g(e, 0) < zone.du * 0.8 && g(e, 1) < zone.dv * 0.8 {
            libre.boites.push([
                g(c, 0) - g(e, 0),
                g(c, 1) - g(e, 1),
                g(c, 0) + g(e, 0),
                g(c, 1) + g(e, 1),
            ]);
        }
    }
    let brief = crate::brief::lire(st, mid).await?;
    let mut themes: Vec<String> = a["theme"]
        .as_str()
        .map(|t| vec![t.to_string()])
        .unwrap_or_default();
    for k in ["kit_main", "kit_second"] {
        if let Some(t) = brief[k].as_str() {
            themes.push(t.to_string());
        }
    }
    let choix = props(st, &themes).await?;
    let (poses, manques) = habiller(&zone, &deja, &choix, &mut libre)?;
    let dossier = format!("Habillage/{}", zone.nom.replace('/', "-"));
    let resume = json!({
        "zone": zone.nom,
        "kit": zone.kit,
        "m2": (zone.m2() * 10.0).round() / 10.0,
        "already": deja,
        "placed": poses.len(),
        "missing": manques,
        "folder": dossier,
        "themes": themes,
    });
    if poses.is_empty() {
        return Ok((None, resume));
    }
    let items: Vec<Value> = poses
        .iter()
        .map(|p| {
            json!({
                "class": p.class,
                "location": p.location.map(|v| (v * 10.0).round() / 10.0),
                "rotation": [0.0, (p.yaw * 10.0).round() / 10.0, 0.0],
                "scale": [1.0, 1.0, 1.0],
                "name": p.nom,
                "folder": dossier,
                "collision": p.collision,
            })
        })
        .collect();
    Ok((
        Some(json!({ "zone": zone.nom, "folder": dossier, "items": items, "hide": [] })),
        resume,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prop(nom: &str, cat: &str, min: [f64; 3], max: [f64; 3], flags: &[&str]) -> Prop {
        Prop {
            class: format!("/Game/{nom}.{nom}_C"),
            nom: nom.into(),
            set: "Test".into(),
            categorie: cat.into(),
            flags: flags.iter().map(|s| s.to_string()).collect(),
            min,
            max,
        }
    }

    fn choix() -> BTreeMap<String, Vec<Prop>> {
        let mut c: BTreeMap<String, Vec<Prop>> = BTreeMap::new();
        for p in [
            prop(
                "Table",
                "surface",
                [-100.0, -50.0, 0.0],
                [100.0, 50.0, 80.0],
                &["face_avant"],
            ),
            prop(
                "Chaise",
                "chaise",
                [-40.0, -40.0, 0.0],
                [40.0, 40.0, 100.0],
                &["face_avant"],
            ),
            prop(
                "Livres",
                "sur_surface",
                [-15.0, -10.0, 0.0],
                [15.0, 10.0, 20.0],
                &[],
            ),
            prop(
                "Ecran",
                "console",
                [-30.0, -10.0, 0.0],
                [30.0, 10.0, 120.0],
                &["face_avant"],
            ),
            prop(
                "Tableau",
                "mural",
                [-60.0, -5.0, -40.0],
                [60.0, 5.0, 40.0],
                &[],
            ),
            prop(
                "Plante",
                "plante",
                [-30.0, -30.0, 0.0],
                [30.0, 30.0, 120.0],
                &["sans_collision"],
            ),
            prop(
                "Armoire",
                "rangement",
                [-60.0, -30.0, 0.0],
                [60.0, 30.0, 200.0],
                &["face_avant"],
            ),
            prop(
                "Lampe",
                "lumiere",
                [-20.0, -20.0, 0.0],
                [20.0, 20.0, 160.0],
                &[],
            ),
            prop(
                "Tapis",
                "tapis",
                [-150.0, -100.0, 0.0],
                [150.0, 100.0, 2.0],
                &[],
            ),
            prop(
                "Banc",
                "siege",
                [-120.0, -40.0, 0.0],
                [120.0, 40.0, 70.0],
                &[],
            ),
            prop(
                "Fontaine",
                "repere",
                [-350.0, -350.0, 0.0],
                [350.0, 350.0, 700.0],
                &[],
            ),
            prop(
                "Reverbere",
                "eclairage_exterieur",
                [-30.0, -30.0, 0.0],
                [30.0, 30.0, 500.0],
                &[],
            ),
            prop(
                "Borne",
                "mobilier_urbain",
                [-20.0, -20.0, 0.0],
                [20.0, 20.0, 100.0],
                &[],
            ),
            prop(
                "Arbre",
                "vegetation_haute",
                [-250.0, -250.0, 0.0],
                [250.0, 250.0, 900.0],
                &["sans_collision"],
            ),
        ] {
            c.entry(p.categorie.clone()).or_default().push(p);
        }
        c
    }

    #[test]
    fn un_bureau_a_sa_table_son_objet_sa_chaise_son_tableau() {
        let z = Zone {
            nom: "Bureau".into(),
            kit: "bureau".into(),
            cx: 1000.0,
            cy: 500.0,
            z: 0.0,
            du: 400.0,
            dv: 300.0,
            rot: 0.0,
        };
        let (p, manques) = habiller(&z, &BTreeMap::new(), &choix(), &mut Libre::default()).unwrap();
        assert!(manques.is_empty(), "{manques:?}");
        let n = |c: &str| p.iter().filter(|x| x.categorie == c).count();
        assert_eq!(n("surface"), 1);
        assert_eq!(n("chaise"), 1);
        assert_eq!(n("mural"), 3);
        assert_eq!(n("plante"), 2);
        assert_eq!(n("rangement"), 2);
        let table = p.iter().find(|x| x.categorie == "surface").unwrap();
        let chaise = p.iter().find(|x| x.categorie == "chaise").unwrap();
        let d =
            (table.location[0] - chaise.location[0]).hypot(table.location[1] - chaise.location[1]);
        assert!(d < 160.0, "chaise à {d} cm");
        // Deux objets posés sur la table, sur son dessus.
        let dessus: Vec<&Pose> = p
            .iter()
            .filter(|x| {
                (x.categorie == "sur_surface" || x.categorie == "console")
                    && (x.location[0] - table.location[0]).hypot(x.location[1] - table.location[1])
                        < 60.0
            })
            .collect();
        assert_eq!(dessus.len(), 2, "{p:?}");
        assert!(
            dessus.iter().all(|d| (d.location[2] - 80.0).abs() < 1.0),
            "{dessus:?}"
        );
        // Tableaux à hauteur des yeux.
        for m in p.iter().filter(|x| x.categorie == "mural") {
            assert!((m.location[2] - 160.0).abs() < 1.0, "{:?}", m.location);
        }
        // Les plantes se traversent.
        assert!(p
            .iter()
            .filter(|x| x.categorie == "plante")
            .all(|x| !x.collision));
        // Tout ce qui est contre un bord regarde vers l'intérieur : le devant (+Y tourné) pointe vers le centre.
        for x in p
            .iter()
            .filter(|x| ["rangement", "surface"].contains(&x.categorie.as_str()))
        {
            let (s, c) = x.yaw.to_radians().sin_cos();
            let devant = (-s, c);
            let vers_centre = (z.cx - x.location[0], z.cy - x.location[1]);
            assert!(
                devant.0 * vers_centre.0 + devant.1 * vers_centre.1 > 0.0,
                "{} yaw {}",
                x.nom,
                x.yaw
            );
        }
    }

    #[test]
    fn une_zone_complete_ne_recoit_rien() {
        let z = Zone {
            nom: "Bureau".into(),
            kit: "bureau".into(),
            cx: 0.0,
            cy: 0.0,
            z: 0.0,
            du: 400.0,
            dv: 300.0,
            rot: 0.0,
        };
        let (p, _) = habiller(&z, &BTreeMap::new(), &choix(), &mut Libre::default()).unwrap();
        let mut deja: BTreeMap<String, usize> = BTreeMap::new();
        for x in &p {
            *deja.entry(x.categorie.clone()).or_default() += 1;
        }
        let (p2, _) = habiller(&z, &deja, &choix(), &mut Libre::default()).unwrap();
        assert!(p2.is_empty(), "{p2:?}");
        // Déterministe : deux fois la même chose.
        let (p3, _) = habiller(&z, &BTreeMap::new(), &choix(), &mut Libre::default()).unwrap();
        assert_eq!(format!("{p:?}"), format!("{p3:?}"));
    }

    #[test]
    fn une_place_garde_ses_chemins_libres() {
        let z = Zone {
            nom: "Place".into(),
            kit: "place".into(),
            cx: 0.0,
            cy: 0.0,
            z: 0.0,
            du: 1500.0,
            dv: 1500.0,
            rot: 0.0,
        };
        // Deux chemins en croix, de 3 m de large.
        let mut libre = Libre {
            segments: vec![
                (-1500.0, 0.0, 1500.0, 0.0, 150.0),
                (0.0, -1500.0, 0.0, 1500.0, 150.0),
            ],
            ..Default::default()
        };
        let (p, _) = habiller(&z, &BTreeMap::new(), &choix(), &mut libre).unwrap();
        assert!(p.len() >= 20, "{}", p.len());
        for x in &p {
            assert!(
                x.location[0].abs() > 150.0 && x.location[1].abs() > 150.0,
                "{} sur un chemin : {:?}",
                x.nom,
                x.location
            );
        }
        assert!(p.iter().any(|x| x.categorie == "siege"));
    }

    /// Avec la vraie graine du catalogue : une place de 30 × 30 m traversée par deux chemins, et un bureau.
    /// `POP_HABILLAGE` : écrit les props posés (décalés à 600 m au sud de l'île) pour l'essai sur le vrai UEFN.
    #[tokio::test]
    async fn avec_le_catalogue_une_place_et_un_bureau() {
        let st = crate::test_state().await;
        crate::catalogue_assets::seed(&st.db).await.unwrap();
        for q in [
            "INSERT INTO users (id, email, name, password_hash, email_verified_at) VALUES (1, 'a@a.fr', 'Ben', 'x', datetime('now'))",
            "INSERT INTO studios (id, name) VALUES (1, 'S')",
            "INSERT INTO memberships (studio_id, user_id, role) VALUES (1, 1, 'owner')",
            "INSERT INTO maps (id, studio_id, name) VALUES (7, 1, 'M')",
        ] {
            sqlx::query(q).execute(&st.db).await.unwrap();
        }
        crate::plan2d::plan(&st, 7).await.unwrap();
        let oy = if std::env::var("POP_HABILLAGE").is_ok() {
            -60000.0
        } else {
            0.0
        };
        for (kind, nom, usage, x, y, w, h, pts) in [
            (
                "zone",
                "Place",
                "place",
                1500.0,
                1500.0,
                3000.0,
                3000.0,
                "[]".to_string(),
            ),
            (
                "chemin",
                "Allée",
                "",
                0.0,
                0.0,
                0.0,
                0.0,
                format!("[[0, {}], [3000, {}]]", 1500.0 + oy, 1500.0 + oy),
            ),
            (
                "chemin",
                "Allée 2",
                "",
                0.0,
                0.0,
                0.0,
                0.0,
                format!("[[1500, {oy}], [1500, {}]]", 3000.0 + oy),
            ),
            (
                "zone",
                "Bureau",
                "",
                1500.0,
                4500.0,
                800.0,
                600.0,
                "[]".to_string(),
            ),
        ] {
            sqlx::query("INSERT INTO plan_objects (map_id, floor_id, kind, name, usage, x, y, w, h, points) SELECT 7, id, ?, ?, ?, ?, ?, ?, ?, ? FROM plan_floors WHERE map_id = 7")
                .bind(kind).bind(nom).bind(usage).bind(x).bind(y + if kind == "zone" { oy } else { 0.0 }).bind(w).bind(h).bind(pts)
                .execute(&st.db).await.unwrap();
        }
        let ids: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM plan_objects WHERE kind = 'zone' ORDER BY id")
                .fetch_all(&st.db)
                .await
                .unwrap();
        let (place, resume) = preparer(&st, 7, &json!({ "zone_id": ids[0] }))
            .await
            .unwrap();
        let place = place.unwrap();
        let items = place["items"].as_array().unwrap();
        println!("place : {resume}");
        assert!(items.len() >= 15, "{}", items.len());
        for it in items {
            let (x, y) = (
                it["location"][0].as_f64().unwrap(),
                it["location"][1].as_f64().unwrap() - oy,
            );
            assert!(
                (x - 1500.0).abs() > 150.0 && (y - 1500.0).abs() > 150.0,
                "sur une allée : {it}"
            );
        }
        let (bureau, resume) = preparer(&st, 7, &json!({ "zone_id": ids[1], "kit": "bureau" }))
            .await
            .unwrap();
        println!("bureau : {resume}");
        let bureau = bureau.unwrap();
        for it in bureau["items"].as_array().unwrap() {
            println!(
                "  {} {} {}",
                it["name"],
                it["location"],
                it["class"].as_str().unwrap().rsplit('.').next().unwrap()
            );
        }
        assert!(resume["missing"].as_array().unwrap().is_empty(), "{resume}");
        if let Ok(f) = std::env::var("POP_HABILLAGE") {
            let mut tout = items.clone();
            tout.extend(bureau["items"].as_array().unwrap().iter().cloned());
            std::fs::write(f, json!({ "items": tout, "hide": [] }).to_string()).unwrap();
        }
    }

    /// Banc d'essai (#820, ignoré) : le même brief, une place de village de 40 × 40 m, construit « avant » (cubes de
    /// blockout et dispersion au hasard de props mélangés, comme scatter_props) et « après » (sol et façades en vraies
    /// pièces avec build_modular, habillage par dress_zone avec le thème du brief). Écrit avant.json et apres.json
    /// dans `POP_BANC` (à 600 m au sud de l'île) pour le test du relais `kit_vrai_uefn`.
    #[tokio::test]
    #[ignore]
    async fn banc_d_essai_place_de_village() {
        let dir = std::env::var("POP_BANC").unwrap();
        let st = crate::test_state().await;
        crate::catalogue_assets::seed(&st.db).await.unwrap();
        crate::modulaire::seed(&st.db).await.unwrap();
        for q in [
            "INSERT INTO users (id, email, name, password_hash, email_verified_at) VALUES (1, 'a@a.fr', 'Ben', 'x', datetime('now'))",
            "INSERT INTO studios (id, name) VALUES (1, 'S')",
            "INSERT INTO memberships (studio_id, user_id, role) VALUES (1, 1, 'owner')",
            "INSERT INTO maps (id, studio_id, name) VALUES (7, 1, 'Banc')",
            "INSERT INTO style_briefs (map_id, experience, theme, kit_main, kit_second, palette) VALUES (7, 'Une petite place de village ensoleillée, où l''on se retrouve autour d''une fontaine', 'Village méditerranéen', 'Sungold', 'HLOD_City', '[\"#F2E6D0\", \"#C8643C\", \"#5E9E4A\"]')",
        ] {
            sqlx::query(q).execute(&st.db).await.unwrap();
        }
        crate::plan2d::plan(&st, 7).await.unwrap();
        let (cx, cy, d) = (2048.0, -60000.0, 2048.0);
        for (kind, nom, usage, x, y, w, h, pts) in [
            (
                "zone",
                "Place du village",
                "place",
                cx,
                cy,
                2.0 * d,
                2.0 * d,
                "[]".to_string(),
            ),
            (
                "chemin",
                "Grand-rue",
                "",
                0.0,
                0.0,
                0.0,
                0.0,
                format!("[[{}, {cy}], [{}, {cy}]]", cx - d, cx + d),
            ),
            (
                "chemin",
                "Rue de l'église",
                "",
                0.0,
                0.0,
                0.0,
                0.0,
                format!("[[{cx}, {}], [{cx}, {}]]", cy - d, cy + d),
            ),
        ] {
            sqlx::query("INSERT INTO plan_objects (map_id, floor_id, kind, name, usage, x, y, w, h, points) SELECT 7, id, ?, ?, ?, ?, ?, ?, ?, ? FROM plan_floors WHERE map_id = 7")
                .bind(kind).bind(nom).bind(usage).bind(x).bind(y).bind(w).bind(h).bind(pts)
                .execute(&st.db).await.unwrap();
        }
        let zone_id: i64 = sqlx::query_scalar("SELECT id FROM plan_objects WHERE kind = 'zone'")
            .fetch_one(&st.db)
            .await
            .unwrap();
        // Après : sol en dalles du kit, façades d'immeubles au nord et à l'est, habillage de la place.
        let boite = |nom: &str, role: &str, min: [f64; 3], max: [f64; 3]| crate::modulaire::Boite {
            nom: nom.into(),
            role: role.into(),
            min,
            max,
            sens: None,
        };
        let sol = crate::modulaire::kit(&st, "ArtDeco_Bank").await.unwrap();
        let ville = crate::modulaire::kit(&st, "HLOD_City").await.unwrap();
        let mut apres: Vec<Value> = crate::modulaire::planifier(
            &sol,
            &[boite(
                "Place",
                "sol",
                [cx - d, cy - d, -20.0],
                [cx + d, cy + d, 0.0],
            )],
            "",
            false,
        )
        .unwrap()
        .iter()
        .map(|p| p.json("Banc/Sol"))
        .collect();
        apres.extend(
            crate::modulaire::planifier(
                &ville,
                &[
                    boite(
                        "Rangée nord",
                        "immeuble",
                        [cx - d, cy + d, 0.0],
                        [cx + d, cy + d + 1000.0, 1540.0],
                    ),
                    boite(
                        "Rangée est",
                        "immeuble",
                        [cx + d, cy - d, 0.0],
                        [cx + d + 1000.0, cy + d, 1155.0],
                    ),
                ],
                "Sand",
                false,
            )
            .unwrap()
            .iter()
            .map(|p| p.json("Banc/Immeubles")),
        );
        let (habillage, resume) = preparer(&st, 7, &json!({ "zone_id": zone_id }))
            .await
            .unwrap();
        println!("habillage : {resume}");
        apres.extend(
            habillage.unwrap()["items"]
                .as_array()
                .unwrap()
                .iter()
                .cloned(),
        );
        // Avant : cubes blancs, puis 30 props mélangés dispersés au hasard dans un cercle (graine fixe).
        let cube = |nom: &str, c: [f64; 3], s: [f64; 3]| json!({ "class": "/Engine/BasicShapes/Cube", "location": c, "rotation": [0.0, 0.0, 0.0], "scale": s, "name": nom, "folder": "Banc/Avant" });
        let mut avant = vec![
            cube(
                "Sol",
                [cx, cy, -10.0],
                [2.0 * d / 100.0, 2.0 * d / 100.0, 0.2],
            ),
            cube(
                "Bloc nord",
                [cx, cy + d + 500.0, 770.0],
                [2.0 * d / 100.0, 10.0, 15.4],
            ),
            cube(
                "Bloc est",
                [cx + d + 500.0, cy, 577.5],
                [10.0, 2.0 * d / 100.0, 11.55],
            ),
        ];
        let melange = [
            "/Game/Building/ActorBlueprints/Prop/Flamingos01a.Flamingos01a_C",
            "/Game/Environments/Asteria/Foliage/JunglePlants/BananaPalmPlants/Blueprints/BP_JunglePlants_BananaPalmPlant_A.BP_JunglePlants_BananaPalmPlant_A_C",
            "/Game/Building/ActorBlueprints/Prop/Recreation_ParkBench_01.Recreation_ParkBench_01_C",
            "/Game/Building/ActorBlueprints/Containers/Utility_Dumpster_01.Utility_Dumpster_01_C",
            "/Game/Environments/Helios/Props/Construction/Construction_Barricades_A/Blueprints/BP_Construction_Barricade_A.BP_Construction_Barricade_A_C",
            "/Game/Creative/Environments/ApolloTrees/CP_Apollo_BigBush.CP_Apollo_BigBush_C",
            "/Game/Environments/Helios/Props/Sungold/Sungold_LargePottery_A/Blueprints/BP_Sungold_LargePottery_A.BP_Sungold_LargePottery_A_C",
        ];
        let mut graine: u64 = 820;
        let mut alea = || {
            graine = graine
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (graine >> 33) as f64 / (1u64 << 31) as f64
        };
        for i in 0..30 {
            let (r, a) = (1800.0 * alea().sqrt(), alea() * std::f64::consts::TAU);
            let yaw = alea() * 360.0;
            avant.push(json!({ "class": melange[i % melange.len()], "location": [cx + r * a.cos(), cy + r * a.sin(), 0.0], "rotation": [0.0, yaw, 0.0], "scale": [1.0, 1.0, 1.0], "name": format!("Dispersion {}", i + 1), "folder": "Banc/Avant" }));
        }
        std::fs::write(
            format!("{dir}/avant.json"),
            json!({ "items": avant, "hide": [] }).to_string(),
        )
        .unwrap();
        std::fs::write(
            format!("{dir}/apres.json"),
            json!({ "items": apres, "hide": [] }).to_string(),
        )
        .unwrap();
        std::fs::write(
            format!("{dir}/plan.json"),
            crate::plan2d::plan(&st, 7).await.unwrap().to_string(),
        )
        .unwrap();
        println!(
            "avant : {} acteurs, après : {} acteurs",
            avant.len(),
            apres.len()
        );
    }

    /// Banc de notation (#844, ignoré) : la place de village en variantes, un réglage à la fois, pour que l'humain les
    /// note. Écrit `<POP_NOTATION>/<id>.json` (pièces et props à poser, à 720 m au sud de l'île), `variantes.json`
    /// (titre et réglage de chacune) et `plan.json` (pour l'audit).
    #[tokio::test]
    #[ignore]
    async fn variantes_a_noter() {
        let dir = std::env::var("POP_NOTATION").unwrap();
        let st = crate::test_state().await;
        crate::catalogue_assets::seed(&st.db).await.unwrap();
        crate::modulaire::seed(&st.db).await.unwrap();
        let (cx, cy, d) = (2048.0, -72000.0, 2048.0);
        let zone = Zone {
            nom: "Place du village".into(),
            kit: "place".into(),
            cx,
            cy,
            z: 0.0,
            du: d,
            dv: d,
            rot: 0.0,
        };
        let rues = vec![
            (cx - d, cy, cx + d, cy, 200.0),
            (cx, cy - d, cx, cy + d, 200.0),
        ];
        let boite = |nom: &str, role: &str, min: [f64; 3], max: [f64; 3]| crate::modulaire::Boite {
            nom: nom.into(),
            role: role.into(),
            min,
            max,
            sens: None,
        };
        // Sols : le kit ArtDeco, ou une dalle de trottoir du catalogue.
        let sol_kit = |classe: &str, min: [f64; 3], max: [f64; 3]| {
            let mut k = crate::modulaire::Kit {
                nom: "sol".into(),
                ..Default::default()
            };
            k.pieces.insert(
                "sol".into(),
                vec![crate::modulaire::Piece {
                    class: classe.into(),
                    min,
                    max,
                    status: "verifie".into(),
                }],
            );
            k
        };
        let art_deco = crate::modulaire::kit(&st, "ArtDeco_Bank").await.unwrap();
        // Dalle de trottoir : chemin et bornes lus dans le catalogue (jamais devinés).
        let (classe, bornes): (String, String) = sqlx::query_as(
            "SELECT class, bounds FROM fortnite_assets WHERE name = 'CP_NeoSidewalk_Full'",
        )
        .fetch_one(&st.db)
        .await
        .unwrap();
        let b: Value = serde_json::from_str(&bornes).unwrap();
        let t = |k: &str| [0, 1, 2].map(|i| b[k][i].as_f64().unwrap());
        let neo = sol_kit(&classe, t("min"), t("max"));
        let ville = crate::modulaire::kit(&st, "HLOD_City").await.unwrap();
        let tous = props(&st, &["Sungold".to_string()]).await.unwrap();
        // Thème strict : seulement des props Sungold (et la fontaine en repère).
        let strict: BTreeMap<String, Vec<Prop>> = tous
            .iter()
            .map(|(c, v)| {
                (
                    c.clone(),
                    v.iter()
                        .filter(|p| p.class.to_lowercase().contains("sungold") || c == "repere")
                        .cloned()
                        .collect::<Vec<_>>(),
                )
            })
            .filter(|(_, v)| !v.is_empty())
            .collect();
        struct V {
            id: &'static str,
            titre: &'static str,
            reglage: &'static str,
            strict: bool,
            densite: f64,
            sol: &'static str,
            style: &'static str,
            immeubles: bool,
            fontaine: bool,
        }
        let base = V {
            id: "",
            titre: "",
            reglage: "",
            strict: true,
            densite: 1.0,
            sol: "artdeco",
            style: "Sand",
            immeubles: true,
            fontaine: true,
        };
        let variantes = [
            V { id: "A", titre: "Référence", reglage: "Sungold strict, densité normale, dalles Art déco, façades Sand, fontaine", ..base },
            V { id: "B", titre: "Thème mélangé", reglage: "tous les props du catalogue quand Sungold n'a rien (comme dress_zone aujourd'hui)", strict: false, ..base },
            V { id: "C", titre: "Densité faible", reglage: "moitié moins de props", densite: 0.5, ..base },
            V { id: "D", titre: "Densité forte", reglage: "60 % de props en plus", densite: 1.6, ..base },
            V { id: "E", titre: "Sol trottoir", reglage: "dalles de trottoir de ville au lieu du marbre Art déco", sol: "trottoir", ..base },
            V { id: "F", titre: "Sans sol", reglage: "pas de dalles : seulement les props et les immeubles", sol: "aucun", ..base },
            V { id: "G", titre: "Façades briques", reglage: "immeubles HLOD_City en style Brick", style: "Brick", ..base },
            V { id: "H", titre: "Façades Deco", reglage: "immeubles HLOD_City en style Deco", style: "Deco", ..base },
            V { id: "I", titre: "Place ouverte", reglage: "sans immeubles autour", immeubles: false, ..base },
            V { id: "J", titre: "Statue au lieu de fontaine", reglage: "le repère est une statue Sungold", fontaine: false, ..base },
        ];
        let mut meta = vec![];
        for v in &variantes {
            let mut items: Vec<Value> = vec![];
            let sol_boite = [boite(
                "Place",
                "sol",
                [cx - d, cy - d, -20.0],
                [cx + d, cy + d, 0.0],
            )];
            match v.sol {
                "artdeco" => items.extend(
                    crate::modulaire::planifier(&art_deco, &sol_boite, "", false)
                        .unwrap()
                        .iter()
                        .map(|p| p.json("Notation/Sol")),
                ),
                "trottoir" => items.extend(
                    crate::modulaire::planifier(&neo, &sol_boite, "", false)
                        .unwrap()
                        .iter()
                        .map(|p| p.json("Notation/Sol")),
                ),
                _ => {}
            }
            if v.immeubles {
                items.extend(
                    crate::modulaire::planifier(
                        &ville,
                        &[
                            boite(
                                "Rangée nord",
                                "immeuble",
                                [cx - d, cy + d, 0.0],
                                [cx + d, cy + d + 1000.0, 1540.0],
                            ),
                            boite(
                                "Rangée est",
                                "immeuble",
                                [cx + d, cy - d, 0.0],
                                [cx + d + 1000.0, cy + d, 1155.0],
                            ),
                        ],
                        v.style,
                        false,
                    )
                    .unwrap()
                    .iter()
                    .map(|p| p.json("Notation/Immeubles")),
                );
            }
            let mut choix = if v.strict {
                strict.clone()
            } else {
                tous.clone()
            };
            if !v.fontaine {
                choix.remove("repere");
            }
            let mut libre = Libre {
                segments: rues.clone(),
                ..Default::default()
            };
            let (poses, manques) =
                habiller_densite(&zone, &BTreeMap::new(), &choix, &mut libre, v.densite).unwrap();
            items.extend(poses.iter().map(|p| {
                json!({ "class": p.class, "location": p.location, "rotation": [0.0, p.yaw, 0.0], "scale": [1.0, 1.0, 1.0], "name": p.nom, "folder": "Notation/Habillage", "collision": p.collision })
            }));
            std::fs::write(
                format!("{dir}/{}.json", v.id),
                json!({ "items": items, "hide": [] }).to_string(),
            )
            .unwrap();
            meta.push(json!({ "id": v.id, "title": v.titre, "setting": v.reglage, "actors": items.len(), "props": poses.len(), "missing": manques }));
            println!(
                "{} {} : {} acteurs, {} props, manques {:?}",
                v.id,
                v.titre,
                items.len(),
                poses.len(),
                manques
            );
        }
        std::fs::write(format!("{dir}/variantes.json"), json!(meta).to_string()).unwrap();
        let plan = json!({
            "floors": [{ "id": 1, "name": "Rez-de-chaussée", "z_min": 0.0, "z_max": 400.0 }],
            "objects": [
                { "id": 1, "floor_id": 1, "kind": "zone", "name": "Place du village", "usage": "place", "x": cx, "y": cy, "w": 2.0 * d, "h": 2.0 * d, "rotation": 0.0, "points": [], "landmark": false },
                { "id": 2, "floor_id": 1, "kind": "chemin", "name": "Grand-rue", "usage": "", "x": 0.0, "y": 0.0, "w": 0.0, "h": 0.0, "rotation": 0.0, "points": [[cx - d, cy], [cx + d, cy]] },
                { "id": 3, "floor_id": 1, "kind": "chemin", "name": "Rue de l'église", "usage": "", "x": 0.0, "y": 0.0, "w": 0.0, "h": 0.0, "rotation": 0.0, "points": [[cx, cy - d], [cx, cy + d]] },
            ],
        });
        std::fs::write(format!("{dir}/plan.json"), plan.to_string()).unwrap();
    }
}
