//! Kits modulaires de Fortnite (#817) : remplacer les volumes d'un blockout par les pièces de construction d'un set
//! (murs, sols, plafonds, portes, fenêtres, escaliers, garde-corps, étages d'immeuble), posées à leur taille sur la
//! grille de 5,12 m. Le calcul est fait ici, sans UEFN ; le relais pose le lot d'un coup (`modular_build`) et masque
//! le blockout. Outil MCP seulement : les messages sont lus par les IA et restent en français (décision du 28/11).
//! Savoir d'Escape : commentaire de l'issue #817 et KB/UEFN.md.

use crate::{error::AppError, AppState};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Case de construction (cm).
pub const CASE: f64 = 512.0;
/// Montée d'une pièce d'escalier (cm) : un étage de pièces de construction.
pub const MONTEE: f64 = 384.0;
/// Course d'une pièce d'escalier (cm).
pub const COURSE: f64 = 512.0;
/// Étage d'un immeuble HLOD_City (cm).
pub const ETAGE: f64 = 385.0;
/// Largeur d'une façade d'immeuble (cm) : au-delà, les fenêtres s'étirent.
pub const FACADE: f64 = 1000.0;
/// Pièces posées en une fois, au plus.
pub const MAX_PIECES: usize = 1200;

/// Rôles d'un volume de blockout.
pub const ROLES: &[(&str, &str)] = &[
    ("mur", "mur ou cloison ; avec le kit HLOD_City, un immeuble"),
    (
        "porte",
        "ouverture d'une case dans un mur : une porte que les joueurs ouvrent",
    ),
    (
        "fenetre",
        "fenêtre dans un mur (la case du mur qui la contient)",
    ),
    (
        "sol",
        "sol ou dalle d'étage : le haut du volume est le niveau du sol",
    ),
    (
        "plafond",
        "plafond : le haut du volume est le haut du plafond",
    ),
    (
        "escalier",
        "volée d'escalier : montée multiple de 3,84 m, course de 5,12 m par pièce",
    ),
    ("garde-corps", "garde-corps le long du volume"),
    (
        "immeuble",
        "immeuble (kit HLOD_City) : étages de 3,85 m, façades d'environ 10 m",
    ),
];

fn refus(m: impl Into<String>) -> AppError {
    AppError::BadRequest(m.into())
}

/// Bornes d'une pièce autour de son pivot, mesurées par le catalogue (#815).
#[derive(Clone, Debug)]
pub struct Piece {
    pub class: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub status: String,
}

impl Piece {
    fn taille(&self, i: usize) -> f64 {
        self.max[i] - self.min[i]
    }
}

/// Un kit : ses pièces par rôle (et par style pour les immeubles), la première de chaque liste est la principale.
#[derive(Clone, Debug, Default)]
pub struct Kit {
    pub nom: String,
    pub pieces: BTreeMap<String, Vec<Piece>>,
}

impl Kit {
    fn piece(&self, role: &str) -> Result<&Piece, AppError> {
        self.pieces
            .get(role)
            .and_then(|v| v.first())
            .ok_or_else(|| refus(format!("Le kit {} n'a pas de pièce « {role} ».", self.nom)))
    }
    fn a(&self, role: &str) -> bool {
        self.pieces.get(role).is_some_and(|v| !v.is_empty())
    }
}

/// Un volume du blockout, aligné sur les axes (cm).
#[derive(Clone, Debug)]
pub struct Boite {
    pub nom: String,
    pub role: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// Escalier : sens de la montée (« +x », « -x », « +y », « -y ») ; deviné d'après le sol d'arrivée sinon.
    pub sens: Option<String>,
}

impl Boite {
    fn l(&self, i: usize) -> f64 {
        self.max[i] - self.min[i]
    }
    fn centre(&self, i: usize) -> f64 {
        (self.min[i] + self.max[i]) / 2.0
    }
    /// Le point (x, y) est dans l'emprise, agrandie de `marge`.
    fn contient(&self, x: f64, y: f64, marge: f64) -> bool {
        x >= self.min[0] - marge
            && x <= self.max[0] + marge
            && y >= self.min[1] - marge
            && y <= self.max[1] + marge
    }
}

/// Une pièce à poser : classe, position, rotation [tangage, lacet, roulis], échelle, nom et dossier.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub class: String,
    pub location: [f64; 3],
    pub yaw: f64,
    pub scale: [f64; 3],
    pub name: String,
}

impl Pose {
    pub fn json(&self, dossier: &str) -> Value {
        let r = |v: f64| (v * 10.0).round() / 10.0;
        let s = |v: f64| (v * 10000.0).round() / 10000.0;
        json!({
            "class": self.class,
            "location": self.location.map(r),
            "rotation": [0.0, self.yaw, 0.0],
            "scale": self.scale.map(s),
            "name": self.name,
            "folder": dossier,
        })
    }
}

/// Tourne (x, y) du lacet `yaw` (degrés), comme Unreal : +x vers +y pour 90.
fn tourner(x: f64, y: f64, yaw: f64) -> (f64, f64) {
    let (s, c) = yaw.to_radians().sin_cos();
    (x * c - y * s, x * s + y * c)
}

#[allow(clippy::too_many_arguments)]
/// Pose `p` pour que ses bornes remplissent un rectangle de centre (cx, cy), de largeur `w` (selon le x de la pièce)
/// et de profondeur `d` (selon son y), son bas à `zb`, avec l'échelle verticale `sz` (méthode `fitted` d'Escape).
fn ajuster(
    p: &Piece,
    cx: f64,
    cy: f64,
    zb: f64,
    w: f64,
    d: f64,
    sz: f64,
    yaw: f64,
    name: String,
) -> Pose {
    let sx = w / p.taille(0);
    let sy = d / p.taille(1);
    let (ox, oy) = tourner(
        (p.min[0] + p.max[0]) / 2.0 * sx,
        (p.min[1] + p.max[1]) / 2.0 * sy,
        yaw,
    );
    Pose {
        class: p.class.clone(),
        location: [cx - ox, cy - oy, zb - p.min[2] * sz],
        yaw,
        scale: [sx, sy, sz],
        name,
    }
}

/// Nombre de pièces pour couvrir `l` avec des pièces de `pas` au plus (2 % de tolérance).
fn nombre(l: f64, pas: f64) -> usize {
    ((l / pas) - 0.02).ceil().max(1.0) as usize
}

/// Sens d'un escalier → (vecteur unitaire, lacet). La pièce d'escalier monte vers -y à lacet 0 (mesuré sur Escape).
fn sens_escalier(s: &str) -> Option<((f64, f64), f64)> {
    match s {
        "+x" => Some(((1.0, 0.0), 90.0)),
        "-x" => Some(((-1.0, 0.0), -90.0)),
        "+y" => Some(((0.0, 1.0), 180.0)),
        "-y" => Some(((0.0, -1.0), 0.0)),
        _ => None,
    }
}

/// Un volume dont le haut sert de sol à `z` (à 15 cm près) et qui contient (x, y).
fn sol_a(boites: &[Boite], x: f64, y: f64, z: f64) -> bool {
    boites.iter().any(|b| {
        matches!(b.role.as_str(), "sol" | "plafond" | "mur" | "immeuble")
            && (b.max[2] - z).abs() <= 15.0
            && b.contient(x, y, 0.0)
    })
}

/// Le plan : les pièces à poser, ou le refus (en français) avant tout envoi.
pub fn planifier(
    kit: &Kit,
    boites: &[Boite],
    style: &str,
    garde_corps: bool,
) -> Result<Vec<Pose>, AppError> {
    let mut out = vec![];
    // Kit d'immeubles : ses étages sont rangés par style (« etage-bas:Brick »).
    let hlod = kit.pieces.keys().any(|k| k.starts_with("etage-bas"));
    let sol0 = boites.iter().map(|b| b.min[2]).fold(f64::MAX, f64::min);
    for b in boites {
        for i in 0..3 {
            if b.l(i).is_nan() || b.l(i) <= 1.0 {
                return Err(refus(format!(
                    "Volume « {} » : taille nulle ou négative.",
                    b.nom
                )));
            }
        }
        match (b.role.as_str(), hlod) {
            ("mur" | "immeuble", true) => immeuble(kit, b, style, &mut out)?,
            ("immeuble", false) => {
                return Err(refus(format!(
                    "Volume « {} » : les immeubles se font avec le kit HLOD_City.",
                    b.nom
                )))
            }
            ("mur", false) => mur(kit, b, boites, &mut out)?,
            ("sol" | "plafond", _) => dalle(kit, b, &mut out)?,
            ("escalier", _) => escalier(kit, b, boites, &mut out)?,
            ("garde-corps", _) => {
                let p = kit.piece("garde-corps")?;
                let (le_long, yaw) = if b.l(0) >= b.l(1) { (0, 0.0) } else { (1, 90.0) };
                let n = nombre(b.l(le_long), CASE);
                let pas = b.l(le_long) / n as f64;
                for k in 0..n {
                    let t = b.min[le_long] + pas * (k as f64 + 0.5);
                    let (cx, cy) = if le_long == 0 { (t, b.centre(1)) } else { (b.centre(0), t) };
                    out.push(ajuster(p, cx, cy, b.min[2], pas, p.taille(1), 1.0, yaw, format!("{} · garde-corps {}", b.nom, k + 1)));
                }
            }
            ("porte" | "fenetre", _) => {}
            (r, _) => {
                return Err(refus(format!(
                    "Volume « {} » : rôle inconnu « {r} » (mur, porte, fenetre, sol, plafond, escalier, garde-corps, immeuble).",
                    b.nom
                )))
            }
        }
    }
    if garde_corps && kit.a("garde-corps") {
        bords(kit, boites, sol0, &mut out)?;
    }
    if out.is_empty() {
        return Err(refus(
            "Rien à poser : aucun volume de mur, sol, plafond, escalier, garde-corps ou immeuble.",
        ));
    }
    if out.len() > MAX_PIECES {
        return Err(refus(format!(
            "{} pièces : c'est plus que les {MAX_PIECES} posables en une fois ; convertissez le blockout par parties.",
            out.len()
        )));
    }
    Ok(out)
}

/// Mur : des pièces de 5,12 m au plus le long du volume, des rangées de 3,84 m ; une case qui contient un volume
/// `porte` (rangée du bas) reçoit le mur-porte et la porte, une case qui contient un volume `fenetre` la fenêtre.
fn mur(kit: &Kit, b: &Boite, boites: &[Boite], out: &mut Vec<Pose>) -> Result<(), AppError> {
    let p = kit.piece("mur")?;
    let (le_long, yaw) = if b.l(0) >= b.l(1) {
        (0, 0.0)
    } else {
        (1, 90.0)
    };
    let n = nombre(b.l(le_long), CASE);
    let pas = b.l(le_long) / n as f64;
    let rangs = (b.l(2) / MONTEE).round().max(1.0) as usize;
    let sz = b.l(2) / (rangs as f64 * MONTEE);
    let h = MONTEE * sz;
    let ouvertures: Vec<&Boite> = boites
        .iter()
        .filter(|o| matches!(o.role.as_str(), "porte" | "fenetre"))
        .collect();
    for k in 0..n {
        let t = b.min[le_long] + pas * (k as f64 + 0.5);
        let (cx, cy) = if le_long == 0 {
            (t, b.centre(1))
        } else {
            (b.centre(0), t)
        };
        for r in 0..rangs {
            let zb = b.min[2] + h * r as f64;
            let zc = zb + h / 2.0;
            let ouv = ouvertures.iter().find(|o| {
                o.contient(cx, cy, 60.0) && zc >= o.min[2] - 10.0 && zc <= o.max[2] + 10.0
                    || (o.role == "porte"
                        && r == 0
                        && o.contient(cx, cy, 60.0)
                        && o.min[2] <= zb + 50.0)
            });
            let nom = format!("{} · mur {}.{}", b.nom, k + 1, r + 1);
            match ouv.map(|o| o.role.as_str()) {
                Some("porte") if r == 0 => {
                    let pm = kit.piece("mur-porte")?;
                    let pose = ajuster(
                        pm,
                        cx,
                        cy,
                        zb,
                        pas,
                        pm.taille(1),
                        sz,
                        yaw,
                        format!("{nom} (porte)"),
                    );
                    let pp = kit.piece("porte")?;
                    out.push(Pose {
                        class: pp.class.clone(),
                        name: format!("{} · porte {}", b.nom, k + 1),
                        scale: [pas / CASE, 1.0, sz],
                        ..pose.clone()
                    });
                    out.push(pose);
                }
                Some("fenetre") | Some("porte") => {
                    let pf = kit.piece("fenetre")?;
                    out.push(ajuster(
                        pf,
                        cx,
                        cy,
                        zb,
                        pas,
                        pf.taille(1),
                        sz,
                        yaw,
                        format!("{nom} (fenêtre)"),
                    ));
                }
                _ => out.push(ajuster(p, cx, cy, zb, pas, p.taille(1), sz, yaw, nom)),
            }
        }
    }
    Ok(())
}

/// Sol ou plafond : des dalles de 5,12 m au plus qui remplissent la surface, leur haut au haut du volume.
fn dalle(kit: &Kit, b: &Boite, out: &mut Vec<Pose>) -> Result<(), AppError> {
    let p = kit.piece(&b.role)?;
    let (nx, ny) = (nombre(b.l(0), CASE), nombre(b.l(1), CASE));
    let (w, d) = (b.l(0) / nx as f64, b.l(1) / ny as f64);
    for i in 0..nx {
        for j in 0..ny {
            let cx = b.min[0] + w * (i as f64 + 0.5);
            let cy = b.min[1] + d * (j as f64 + 0.5);
            out.push(ajuster(
                p,
                cx,
                cy,
                b.max[2] - p.taille(2),
                w,
                d,
                1.0,
                0.0,
                format!("{} · {} {}.{}", b.nom, b.role, i + 1, j + 1),
            ));
        }
    }
    Ok(())
}

/// Escalier : jamais étiré. Une pièce par 3,84 m de montée et 5,12 m de course, la dernière marche au bord du sol
/// d'arrivée ; refusé si la montée n'est pas un nombre entier de pièces ou si l'escalier débouche sur le vide.
fn escalier(kit: &Kit, b: &Boite, boites: &[Boite], out: &mut Vec<Pose>) -> Result<(), AppError> {
    let h = b.l(2);
    let n = (h / MONTEE).round();
    if n < 1.0 || (h - n * MONTEE).abs() > 2.0 {
        return Err(refus(format!(
            "Escalier « {} » : une montée de {:.0} cm n'est pas un nombre entier de pièces d'escalier (3,84 m chacune). Déplacez le sol, pas l'escalier : montée de {:.0} ou {:.0} cm.",
            b.nom,
            h,
            (n.max(1.0)) * MONTEE,
            (n.max(1.0) + if h > n * MONTEE { 1.0 } else { -1.0 }).max(1.0) * MONTEE
        )));
    }
    let n = n as usize;
    // Le sens : donné, sinon le bout du volume où se trouve un sol à la hauteur d'arrivée.
    let arrivee = |s: &str| {
        let ((dx, dy), _) = sens_escalier(s).unwrap();
        let (hx, hy) = (
            b.centre(0) + dx * (b.l(0) / 2.0 + 60.0),
            b.centre(1) + dy * (b.l(1) / 2.0 + 60.0),
        );
        sol_a(boites, hx, hy, b.max[2])
    };
    let sens = match &b.sens {
        Some(s) if sens_escalier(s).is_some() => s.clone(),
        Some(s) => {
            return Err(refus(format!(
                "Escalier « {} » : sens « {s} » inconnu (+x, -x, +y ou -y).",
                b.nom
            )))
        }
        None => {
            let long = if b.l(0) >= b.l(1) {
                ["+x", "-x"]
            } else {
                ["+y", "-y"]
            };
            long.into_iter()
                .find(|s| arrivee(s))
                .map(String::from)
                .ok_or_else(|| refus(format!("Escalier « {} » : il débouche sur le vide (aucun sol à {:.0} cm au bout du volume) ; ajoutez le sol d'arrivée ou donnez son sens.", b.nom, b.max[2])))?
        }
    };
    if !arrivee(&sens) {
        return Err(refus(format!(
            "Escalier « {} » : il débouche sur le vide (aucun sol à {:.0} cm en haut, côté {sens}) ; ajoutez le sol d'arrivée.",
            b.nom, b.max[2]
        )));
    }
    let ((dx, dy), yaw) = sens_escalier(&sens).unwrap();
    let axe = if dx != 0.0 { 0 } else { 1 };
    let course = n as f64 * COURSE;
    if b.l(axe) + 2.0 < course {
        return Err(refus(format!(
            "Escalier « {} » : {n} pièce(s) pour monter {:.0} cm demandent {:.0} cm de course ; le volume n'en a que {:.0}.",
            b.nom, h, course, b.l(axe)
        )));
    }
    let largeur = if dx != 0.0 { b.l(1) } else { b.l(0) };
    let p = if largeur >= 520.0 && kit.a("escalier-large") {
        kit.piece("escalier-large")?
    } else {
        kit.piece("escalier")?
    };
    // Bout haut de la volée : le bord du volume côté arrivée.
    let tete = if dx + dy > 0.0 {
        b.max[axe]
    } else {
        b.min[axe]
    };
    let signe = dx + dy;
    for i in 0..n {
        // Pièce i (0 = la plus basse) : sa course finit à (n - 1 - i) pièces de la tête.
        let fin = tete - signe * COURSE * (n - 1 - i) as f64;
        let milieu = fin - signe * COURSE / 2.0;
        let (cx, cy) = if axe == 0 {
            (milieu, b.centre(1))
        } else {
            (b.centre(0), milieu)
        };
        let mut pose = ajuster(
            p,
            cx,
            cy,
            0.0,
            p.taille(0),
            p.taille(1),
            1.0,
            yaw,
            format!("{} · escalier {}", b.nom, i + 1),
        );
        pose.location[2] = b.min[2] + MONTEE * i as f64;
        out.push(pose);
    }
    Ok(())
}

/// Immeuble (kit HLOD_City) : façades d'environ 10 m, un étage-bas, des étages du milieu et un toit, à 3,85 m l'étage.
fn immeuble(kit: &Kit, b: &Boite, style: &str, out: &mut Vec<Pose>) -> Result<(), AppError> {
    let cle = |r: &str| format!("{r}:{style}");
    let (bas, milieu, toit) = (
        kit.piece(&cle("etage-bas"))?,
        kit.piece(&cle("etage-milieu"))?,
        kit.piece(&cle("toit"))?,
    );
    let sz = ETAGE / bas.taille(2);
    let h_toit = toit.taille(2) * sz;
    let milieux = ((b.l(2) - ETAGE - h_toit) / ETAGE).round().max(0.0) as usize;
    // Un volume mince (un mur) garde au moins 5 m de profondeur : un immeuble aplati n'a plus de fenêtres lisibles.
    let facades = |l: f64| ((l / FACADE).round() as usize).max(1);
    let (nx, ny) = (facades(b.l(0)), facades(b.l(1)));
    let (w, d) = (b.l(0) / nx as f64, b.l(1) / ny as f64);
    let (w, d) = (w.max(500.0), d.max(500.0));
    for i in 0..nx {
        for j in 0..ny {
            let cx = b.min[0] + b.l(0) / nx as f64 * (i as f64 + 0.5);
            let cy = b.min[1] + b.l(1) / ny as f64 * (j as f64 + 0.5);
            let nom = |k: &str| format!("{} · {} {}.{}", b.nom, k, i + 1, j + 1);
            let mut z = b.min[2];
            out.push(ajuster(bas, cx, cy, z, w, d, sz, 0.0, nom("étage 1")));
            z += bas.taille(2) * sz;
            for m in 0..milieux {
                out.push(ajuster(
                    milieu,
                    cx,
                    cy,
                    z,
                    w,
                    d,
                    sz,
                    0.0,
                    nom(&format!("étage {}", m + 2)),
                ));
                z += milieu.taille(2) * sz;
            }
            out.push(ajuster(toit, cx, cy, z, w, d, sz, 0.0, nom("toit")));
        }
    }
    Ok(())
}

/// Garde-corps automatiques : le long de chaque bord d'un sol en hauteur, sauf là où un mur le borde, où un autre sol
/// le prolonge ou où arrive un escalier.
fn bords(kit: &Kit, boites: &[Boite], sol0: f64, out: &mut Vec<Pose>) -> Result<(), AppError> {
    let p = kit.piece("garde-corps")?;
    for b in boites
        .iter()
        .filter(|b| b.role == "sol" && b.max[2] > sol0 + 100.0)
    {
        let z = b.max[2];
        // (axe du bord, coordonnée fixe, normale vers l'extérieur)
        for (le_long, fixe, nx, ny) in [
            (0, b.min[1], 0.0, -1.0),
            (0, b.max[1], 0.0, 1.0),
            (1, b.min[0], -1.0, 0.0),
            (1, b.max[0], 1.0, 0.0),
        ] {
            let l = b.l(le_long);
            let n = nombre(l, CASE);
            let pas = l / n as f64;
            for k in 0..n {
                let t = b.min[le_long] + pas * (k as f64 + 0.5);
                let (ex, ey) = if le_long == 0 { (t, fixe) } else { (fixe, t) };
                let (ox, oy) = (ex + nx * 60.0, ey + ny * 60.0);
                let borde = boites.iter().any(|m| {
                    !std::ptr::eq(m, b)
                        && match m.role.as_str() {
                            "mur" | "immeuble" => {
                                m.contient(ex, ey, 40.0)
                                    && m.min[2] <= z + 10.0
                                    && m.max[2] >= z + 90.0
                            }
                            "sol" | "plafond" => {
                                m.contient(ox, oy, 0.0) && (m.max[2] - z).abs() <= 20.0
                            }
                            "escalier" | "garde-corps" => {
                                m.contient(ox, oy, 0.0) || m.contient(ex, ey, 30.0)
                            }
                            _ => false,
                        }
                });
                if borde {
                    continue;
                }
                let yaw = if le_long == 0 { 0.0 } else { 90.0 };
                // Posé 15 cm en retrait du bord, sur le sol.
                out.push(ajuster(
                    p,
                    ex - nx * 15.0,
                    ey - ny * 15.0,
                    z,
                    pas,
                    p.taille(1),
                    1.0,
                    yaw,
                    format!("{} · garde-corps {}", b.nom, out.len() + 1),
                ));
            }
        }
    }
    Ok(())
}

/// Le kit `nom` d'après le catalogue : ses pièces, leurs bornes mesurées et leur statut.
pub async fn kit(st: &AppState, nom: &str) -> Result<Kit, AppError> {
    let rows: Vec<(String, String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT k.role, k.style, k.class, a.status, a.bounds FROM fortnite_kit_pieces k LEFT JOIN fortnite_assets a ON a.class = k.class WHERE k.kit = ? ORDER BY k.rank, k.class",
    )
    .bind(nom)
    .fetch_all(&st.db)
    .await?;
    if rows.is_empty() {
        let noms: Vec<String> =
            sqlx::query_scalar("SELECT DISTINCT kit FROM fortnite_kit_pieces ORDER BY kit")
                .fetch_all(&st.db)
                .await?;
        return Err(refus(format!(
            "Kit inconnu « {nom} » ; kits : {}.",
            noms.join(", ")
        )));
    }
    let mut k = Kit {
        nom: nom.into(),
        ..Default::default()
    };
    for (role, style, class, status, bounds) in rows {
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
        let (Some(min), Some(max)) = (v("min"), v("max")) else {
            return Err(refus(format!(
                "Kit {nom} : la pièce « {class} » n'a pas encore été mesurée ; lancez catalog_scan sur son nom."
            )));
        };
        let cle = if style.is_empty() {
            role
        } else {
            format!("{role}:{style}")
        };
        k.pieces.entry(cle).or_default().push(Piece {
            class,
            min,
            max,
            status: status.unwrap_or_else(|| "inconnu".into()),
        });
    }
    Ok(k)
}

/// Les volumes de l'appel : `boxes` (rôle, min, max, sens), ou les acteurs du dossier `folder` du dernier état connu
/// (bornes vues par le relais, rôle d'après le nom ou la forme). Rend aussi les acteurs de blockout à masquer.
pub fn volumes(a: &Value, acteurs: &[Value]) -> Result<(Vec<Boite>, Vec<String>), AppError> {
    let trois = |v: &Value| -> Option<[f64; 3]> {
        let a = v.as_array().filter(|a| a.len() == 3)?;
        let f = |i: usize| {
            a[i].as_f64()
                .filter(|x| x.is_finite() && x.abs() <= 1_000_000.0)
        };
        Some([f(0)?, f(1)?, f(2)?])
    };
    let mut boites = vec![];
    let mut masquer = vec![];
    if let Some(liste) = a["boxes"].as_array() {
        for (i, x) in liste.iter().enumerate() {
            let (Some(min), Some(max)) = (trois(&x["min"]), trois(&x["max"])) else {
                return Err(refus(format!(
                    "boxes[{i}] : min et max attendus (trois nombres en cm chacun)."
                )));
            };
            boites.push(Boite {
                nom: x["name"]
                    .as_str()
                    .map(String::from)
                    .unwrap_or_else(|| format!("volume {}", i + 1)),
                role: x["role"].as_str().unwrap_or("").to_string(),
                min: [min[0].min(max[0]), min[1].min(max[1]), min[2].min(max[2])],
                max: [min[0].max(max[0]), min[1].max(max[1]), min[2].max(max[2])],
                sens: x["dir"].as_str().map(String::from),
            });
            if let Some(id) = x["id"].as_str() {
                masquer.push(id.to_string());
            }
        }
    } else if let Some(dossier) = a["folder"].as_str().filter(|d| !d.trim().is_empty()) {
        let dossier = dossier.trim().trim_matches('/');
        for x in acteurs {
            let f = x["folder"].as_str().unwrap_or("").trim_matches('/');
            if !(f == dossier || f.starts_with(&format!("{dossier}/")))
                || x["hidden"].as_bool() == Some(true)
            {
                continue;
            }
            let (Some(c), Some(e)) = (trois(&x["bounds"]["center"]), trois(&x["bounds"]["extent"]))
            else {
                continue;
            };
            let nom = x["name"].as_str().unwrap_or("").to_string();
            boites.push(Boite {
                role: role_du_nom(&nom)
                    .unwrap_or_else(|| role_de_forme(e))
                    .to_string(),
                nom,
                min: [c[0] - e[0], c[1] - e[1], c[2] - e[2]],
                max: [c[0] + e[0], c[1] + e[1], c[2] + e[2]],
                sens: None,
            });
            if let Some(id) = x["id"].as_str() {
                masquer.push(id.to_string());
            }
        }
        if boites.is_empty() {
            return Err(refus(format!(
                "Aucun volume visible dans le dossier « {dossier} » du niveau."
            )));
        }
    } else {
        return Err(refus("Donnez boxes (volumes : role, min, max) ou folder (dossier du blockout dans le niveau)."));
    }
    if boites.len() > 300 {
        return Err(refus("300 volumes au plus par appel."));
    }
    Ok((boites, masquer))
}

/// Rôle lu dans le nom d'un bloc (« Mur nord », « escalier_1 », « Sol étage »…).
fn role_du_nom(nom: &str) -> Option<&'static str> {
    let n = nom
        .to_lowercase()
        .replace(['é', 'è', 'ê'], "e")
        .replace(['_', '-'], " ");
    let mots = [
        ("garde corps", "garde-corps"),
        ("rambarde", "garde-corps"),
        ("escalier", "escalier"),
        ("stair", "escalier"),
        ("porte", "porte"),
        ("door", "porte"),
        ("fenetre", "fenetre"),
        ("window", "fenetre"),
        ("plafond", "plafond"),
        ("ceiling", "plafond"),
        ("immeuble", "immeuble"),
        ("building", "immeuble"),
        ("sol", "sol"),
        ("floor", "sol"),
        ("dalle", "sol"),
        ("mur", "mur"),
        ("wall", "mur"),
    ];
    mots.iter()
        .find(|(m, _)| n.split(' ').any(|w| w == *m) || (m.contains(' ') && n.contains(m)))
        .map(|(_, r)| *r)
}

/// Rôle deviné d'après la forme (demi-tailles) : plat → sol, mince et haut → mur, sinon immeuble.
fn role_de_forme(e: [f64; 3]) -> &'static str {
    if e[2] * 2.0 <= 60.0 {
        "sol"
    } else if e[0].min(e[1]) * 2.0 <= 120.0 {
        "mur"
    } else {
        "immeuble"
    }
}

/// Les pièces du plan qui ne sont pas `verifie` dans le catalogue : refus, avec la marche à suivre.
pub fn controler(kit: &Kit, poses: &[Pose]) -> Result<(), AppError> {
    let mut pas_verifiees: Vec<&str> = kit
        .pieces
        .values()
        .flatten()
        .filter(|p| p.status != "verifie" && poses.iter().any(|x| x.class == p.class))
        .map(|p| p.class.as_str())
        .collect();
    pas_verifiees.dedup();
    if pas_verifiees.is_empty() {
        return Ok(());
    }
    Err(refus(format!(
        "Kit {} : {} pièce(s) pas encore validée(s) par un envoi en session : {}. Lancez catalog_validate sur ces classes (avec l'accord de votre humain), ou choisissez un autre kit.",
        kit.nom,
        pas_verifiees.len(),
        pas_verifiees.join(", ")
    )))
}

/// Graine des kits (`server/data/kits_modulaires.json`) : ajoutée au démarrage, sans retirer ce qui existe.
pub async fn seed(db: &sqlx::SqlitePool) -> Result<(), sqlx::Error> {
    let items: Vec<Value> =
        serde_json::from_str(include_str!("../data/kits_modulaires.json")).unwrap_or_default();
    let mut tx = db.begin().await?;
    for (rank, e) in items.iter().enumerate() {
        sqlx::query("INSERT OR IGNORE INTO fortnite_kit_pieces (kit, role, style, class, rank) VALUES (?, ?, ?, ?, ?)")
            .bind(e["kit"].as_str().unwrap_or(""))
            .bind(e["role"].as_str().unwrap_or(""))
            .bind(e["style"].as_str().unwrap_or(""))
            .bind(e["class"].as_str().unwrap_or(""))
            .bind(rank as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

// Suggestions de kits selon le thème (#913) : chaque kit a des mots-clés (matières, époque, lieu, climat) ; le texte du
// brief (thème, expérience, ambiance) ou les mots-clés donnés par une IA sont rapprochés de ces mots, sans accents ni
// pluriel, avec quelques synonymes anglais et français. Algorithme local, sans IA externe.

/// Mots rapprochés d'un mot-clé des kits : (mot du texte, mot-clé).
const SYNONYMES: &[(&str, &str)] = &[
    ("sand", "sable"),
    ("dune", "désert"),
    ("arid", "désert"),
    ("aride", "désert"),
    ("desertic", "désert"),
    ("désertique", "désert"),
    ("sahara", "désert"),
    ("stone", "pierre"),
    ("rock", "pierre"),
    ("roche", "pierre"),
    ("rocher", "pierre"),
    ("wood", "bois"),
    ("wooden", "bois"),
    ("castle", "château"),
    ("medieval", "médiéval"),
    ("city", "ville"),
    ("urban", "urbain"),
    ("street", "rue"),
    ("industrial", "industriel"),
    ("factory", "usine"),
    ("warehouse", "entrepôt"),
    ("metal", "métal"),
    ("steel", "acier"),
    ("glass", "verre"),
    ("ruin", "ruines"),
    ("palace", "palais"),
    ("farm", "ferme"),
    ("beach", "plage"),
    ("island", "île"),
    ("harbor", "port"),
    ("harbour", "port"),
    ("fishing", "pêcheur"),
    ("pêche", "pêcheur"),
    ("dungeon", "donjon"),
    ("fortress", "forteresse"),
    ("quarry", "carrière"),
    ("bank", "banque"),
    ("heist", "braquage"),
    ("hotel", "hôtel"),
    ("luxury", "luxe"),
    ("house", "maison"),
    ("mansion", "manoir"),
    ("sunny", "ensoleillé"),
    ("sun", "ensoleillé"),
    ("soleil", "ensoleillé"),
    ("hot", "chaud"),
    ("chaleur", "chaud"),
    ("brick", "brique"),
    ("fairy", "conte"),
    ("princess", "princesse"),
    ("fantasy", "fantaisie"),
    ("military", "militaire"),
    ("vault", "coffre-fort"),
    ("lab", "laboratoire"),
    ("spy", "espion"),
    ("training", "entraînement"),
    ("arena", "arène"),
    ("ancient", "antique"),
    ("cabin", "cabane"),
    ("hut", "cabane"),
    ("scaffolding", "échafaudage"),
    ("cowboy", "western"),
    ("fence", "clôture"),
];

/// Forme comparable d'un mot : minuscules, sans accents, sans le « s » ou le « x » du pluriel.
fn racine(m: &str) -> String {
    let m = crate::miniature::sans_accents(m);
    match m.strip_suffix(['s', 'x']) {
        Some(r) if r.chars().count() >= 3 => r.to_string(),
        _ => m,
    }
}

fn mots(texte: &str) -> Vec<String> {
    crate::miniature::sans_accents(texte)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .map(racine)
        .collect()
}

/// Classe les aperçus des kits d'après `texte` : chacun reçoit `match` (score : nombre de mots-clés trouvés, reason :
/// ces mots-clés), les mieux classés d'abord, les autres dans leur ordre d'origine. Texte vide : ordre inchangé.
pub fn classer(apercus: Vec<Value>, texte: &str) -> Vec<Value> {
    let mut presents: std::collections::HashSet<String> = mots(texte).into_iter().collect();
    for (de, vers) in SYNONYMES {
        if presents.contains(&racine(de)) {
            presents.extend(mots(vers));
        }
    }
    let mut notes: Vec<(usize, Value)> = apercus
        .into_iter()
        .map(|mut a| {
            let trouves: Vec<String> = a["keywords"]
                .as_array()
                .map(|k| {
                    k.iter()
                        .filter_map(|m| m.as_str())
                        .filter(|m| {
                            let ms = mots(m);
                            !ms.is_empty() && ms.iter().all(|x| presents.contains(x))
                        })
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let score = trouves.len();
            a["match"] = json!({ "score": score, "reason": trouves.join(", ") });
            (score, a)
        })
        .collect();
    notes.sort_by(|a, b| b.0.cmp(&a.0));
    notes.into_iter().map(|(_, a)| a).collect()
}

/// Texte du brief de la map qui sert au classement : thème, expérience en entrant, ambiance.
async fn texte_du_brief(st: &AppState, mid: i64) -> Result<String, AppError> {
    let t: Option<(String, String, String)> =
        sqlx::query_as("SELECT theme, experience, ambiance FROM style_briefs WHERE map_id = ?")
            .bind(mid)
            .fetch_optional(&st.db)
            .await?;
    Ok(t.map(|(a, b, c)| format!("{a} {b} {c}"))
        .unwrap_or_default())
}

/// `list_kits` : les kits, leurs pièces par rôle avec taille et statut de validation, et les rôles des volumes. Les
/// kits sont classés (#913) d'après `keywords` s'il est donné, sinon d'après le brief de style de la map.
pub async fn lister(st: &AppState, mid: i64, args: &Value) -> Result<Value, AppError> {
    let rows: Vec<(String, String, String, String, Option<String>, Option<f64>, Option<f64>, Option<f64>)> = sqlx::query_as(
        "SELECT k.kit, k.role, k.style, k.class, a.status, a.size_x, a.size_y, a.size_z FROM fortnite_kit_pieces k LEFT JOIN fortnite_assets a ON a.class = k.class ORDER BY k.kit, k.rank",
    )
    .fetch_all(&st.db)
    .await?;
    let mut kits: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (kit, role, style, class, status, x, y, z) in rows {
        kits.entry(kit).or_default().push(json!({
            "role": role,
            "style": style,
            "class": class,
            "status": status.unwrap_or_else(|| "inconnu".into()),
            "size": [x, y, z],
        }));
    }
    // Aperçu de chaque kit (#893) : bâtiment témoin posé sur le vrai UEFN (2 captures), palette tirée des captures.
    let apercus: Vec<Value> =
        serde_json::from_str(include_str!("../data/kits_apercu.json")).unwrap_or_default();
    let site = crate::mail::public_url();
    let apercu = |k: &str| {
        apercus.iter().find(|a| a["kit"] == k).map(|a| {
            let mut a = a.clone();
            if let Some(im) = a["images"].as_array_mut() {
                for i in im.iter_mut() {
                    *i = json!(format!("{site}{}", i.as_str().unwrap_or("")));
                }
            }
            a.as_object_mut().map(|o| o.remove("kit"));
            a
        })
    };
    let texte = match args["keywords"]
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        Some(t) => t.to_string(),
        None => texte_du_brief(st, mid).await?,
    };
    let classes = classer(
        apercus
            .iter()
            .filter(|a| kits.contains_key(a["kit"].as_str().unwrap_or("")))
            .cloned()
            .collect(),
        &texte,
    );
    let mut ordre: Vec<(String, Value)> = classes
        .iter()
        .map(|a| {
            (
                a["kit"].as_str().unwrap_or("").to_string(),
                a["match"].clone(),
            )
        })
        .collect();
    for k in kits.keys() {
        if !ordre.iter().any(|(o, _)| o == k) {
            ordre.push((k.clone(), json!({ "score": 0, "reason": "" })));
        }
    }
    Ok(json!({
        "ranked_by": texte.trim(),
        "kits": ordre.into_iter().map(|(k, m)| {
            let p = kits.get(&k).cloned().unwrap_or_default();
            let mut pr = apercu(&k);
            if let Some(o) = pr.as_mut().and_then(|v| v.as_object_mut()) { o.remove("match"); }
            json!({ "kit": k, "match": m, "preview": pr, "pieces": p })
        }).collect::<Vec<_>>(),
        "roles": ROLES.iter().map(|(r, d)| json!({ "role": r, "description": d })).collect::<Vec<_>>(),
        "help": "Montrez à votre humain les aperçus (preview : titre, ambiance, palette, captures du bâtiment témoin) pour choisir le kit et la palette du brief. build_modular remplace des volumes de blockout par les pièces d'un kit : murs coupés en pièces de 5,12 m, sols en dalles, escaliers à leur taille (3,84 m de montée, 5,12 m de course par pièce), garde-corps au bord des sols en hauteur, immeubles en étages de 3,85 m (HLOD_City, style Brick, Deco ou Sand).",
    }))
}

/// `GET /api/kits` (#894) : les aperçus des kits pour la galerie du brief de style (titre, ambiance, palette, captures
/// du bâtiment témoin servies par le site), seulement ceux qui ont des pièces dans cette base ; classés (#913) d'après
/// `q`, le texte du brief en cours d'écriture.
pub async fn route_apercus(
    axum::extract::State(st): axum::extract::State<AppState>,
    _u: crate::auth::AuthUser,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> crate::error::ApiResult<Value> {
    let presents: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT kit FROM fortnite_kit_pieces ORDER BY kit")
            .fetch_all(&st.db)
            .await?;
    let apercus: Vec<Value> =
        serde_json::from_str(include_str!("../data/kits_apercu.json")).unwrap_or_default();
    let apercus = apercus
        .into_iter()
        .filter(|a| presents.iter().any(|k| a["kit"] == k.as_str()))
        .collect();
    Ok(axum::Json(json!({
        "kits": classer(apercus, q.get("q").map(String::as_str).unwrap_or(""))
    })))
}

/// `build_modular` : le plan (avec `dry_run`), ou l'action `modular_build` envoyée au relais.
pub async fn construire(st: &AppState, mid: i64, a: &Value) -> Result<(Value, String), AppError> {
    let nom = a["kit"].as_str().unwrap_or("").trim();
    if nom.is_empty() {
        return Err(refus(
            "kit manquant : voir list_kits (ArtDeco_Bank, HLOD_City…).",
        ));
    }
    let kit = kit(st, nom).await?;
    let snap = crate::uefn::snapshot(st, mid).await?;
    let (boites, masquer) = volumes(a, &snap.actors)?;
    let style = a["style"].as_str().unwrap_or("Brick");
    let poses = planifier(
        &kit,
        &boites,
        style,
        a["railings"].as_bool().unwrap_or(true),
    )?;
    controler(&kit, &poses)?;
    let dossier = a["out_folder"]
        .as_str()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .unwrap_or("Modulaire")
        .to_string();
    let mut compte: BTreeMap<String, usize> = BTreeMap::new();
    for p in &poses {
        *compte
            .entry(crate::catalogue_assets::short_name(&p.class))
            .or_default() += 1;
    }
    let args = json!({
        "kit": nom,
        "folder": dossier,
        "items": poses.iter().map(|p| p.json(&dossier)).collect::<Vec<_>>(),
        "hide": masquer,
        "count": compte,
    });
    Ok((args, dossier))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(class: &str, min: [f64; 3], max: [f64; 3]) -> Piece {
        Piece {
            class: class.into(),
            min,
            max,
            status: "verifie".into(),
        }
    }

    /// Le kit ArtDeco_Bank avec les bornes mesurées sur Escape.
    pub fn art_deco() -> Kit {
        let mut k = Kit {
            nom: "ArtDeco_Bank".into(),
            ..Default::default()
        };
        let mut met = |r: &str, p: Piece| k.pieces.entry(r.into()).or_default().push(p);
        met(
            "mur",
            piece("Wall", [-256.0, -12.0, 0.0], [256.0, 12.0, 384.0]),
        );
        met(
            "mur-porte",
            piece("DoorWall", [-256.0, -44.7, 0.0], [256.0, 44.7, 384.0]),
        );
        met(
            "porte",
            piece("Door", [-268.0, -29.2, -0.1], [268.0, 52.0, 418.1]),
        );
        met(
            "fenetre",
            piece("Window", [-256.0, -33.3, 0.0], [256.0, 35.2, 384.1]),
        );
        met(
            "sol",
            piece("Floor", [-256.0, 0.0, -8.0], [256.0, 512.0, 8.0]),
        );
        met(
            "plafond",
            piece("Ceiling", [-256.0, 0.0, -45.3], [256.0, 512.0, 8.0]),
        );
        met(
            "escalier",
            piece("Stair", [-259.2, 0.0, -8.0], [3.2, 512.0, 487.6]),
        );
        met(
            "escalier-large",
            piece("StairW", [-259.2, 0.0, -8.0], [259.2, 512.0, 487.6]),
        );
        met(
            "garde-corps",
            piece("Rail", [-255.9, -22.8, -25.6], [256.1, 13.8, 102.0]),
        );
        k
    }

    fn hlod() -> Kit {
        let mut k = art_deco();
        k.nom = "HLOD_City".into();
        k.pieces.insert(
            "etage-bas:Brick".into(),
            vec![piece("Base", [-497.9, -506.4, 0.0], [504.5, 506.4, 296.0])],
        );
        k.pieces.insert(
            "etage-milieu:Brick".into(),
            vec![piece("Mid", [-497.9, -506.4, 0.0], [504.5, 506.4, 296.0])],
        );
        k.pieces.insert(
            "toit:Brick".into(),
            vec![piece("Top", [-501.2, -506.4, 0.0], [504.5, 506.4, 405.1])],
        );
        k
    }

    fn boite(nom: &str, role: &str, min: [f64; 3], max: [f64; 3]) -> Boite {
        Boite {
            nom: nom.into(),
            role: role.into(),
            min,
            max,
            sens: None,
        }
    }

    /// Bornes monde d'une pose (rotation 0 ou ±90, 180).
    fn emprise(p: &Pose, pc: &Piece) -> ([f64; 3], [f64; 3]) {
        let mut xs = vec![];
        let mut ys = vec![];
        for x in [pc.min[0] * p.scale[0], pc.max[0] * p.scale[0]] {
            for y in [pc.min[1] * p.scale[1], pc.max[1] * p.scale[1]] {
                let (a, b) = tourner(x, y, p.yaw);
                xs.push(a + p.location[0]);
                ys.push(b + p.location[1]);
            }
        }
        let f = |v: &Vec<f64>, m: fn(f64, f64) -> f64, i: f64| v.iter().cloned().fold(i, m);
        (
            [
                f(&xs, f64::min, f64::MAX),
                f(&ys, f64::min, f64::MAX),
                p.location[2] + pc.min[2] * p.scale[2],
            ],
            [
                f(&xs, f64::max, f64::MIN),
                f(&ys, f64::max, f64::MIN),
                p.location[2] + pc.max[2] * p.scale[2],
            ],
        )
    }

    fn proche(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.5
    }

    #[test]
    fn un_mur_remplit_son_volume() {
        let k = art_deco();
        // 12 m de long selon y, 7,68 m de haut : 3 pièces de 4 m, 2 rangées.
        let b = boite("Mur", "mur", [0.0, 0.0, 0.0], [30.0, 1200.0, 768.0]);
        let p = planifier(&k, &[b], "", false).unwrap();
        assert_eq!(p.len(), 6);
        let (min, max) = emprise(&p[0], &k.pieces["mur"][0]);
        assert!(
            proche(min[1], 0.0) && proche(max[1], 400.0),
            "{min:?} {max:?}"
        );
        assert!(proche((min[0] + max[0]) / 2.0, 15.0));
        assert!(proche(min[2], 0.0) && proche(max[2], 384.0));
        let (min, max) = emprise(&p[5], &k.pieces["mur"][0]);
        assert!(
            proche(max[1], 1200.0) && proche(max[2], 768.0),
            "{min:?} {max:?}"
        );
    }

    #[test]
    fn une_porte_et_une_fenetre_prennent_leur_case() {
        let k = art_deco();
        let boites = [
            boite("Mur", "mur", [0.0, -15.0, 0.0], [1536.0, 15.0, 384.0]),
            boite("Porte", "porte", [512.0, -20.0, 0.0], [1024.0, 20.0, 300.0]),
            boite(
                "Fenêtre",
                "fenetre",
                [1100.0, -20.0, 100.0],
                [1400.0, 20.0, 300.0],
            ),
        ];
        let p = planifier(&k, &boites, "", false).unwrap();
        let classes: Vec<&str> = p.iter().map(|x| x.class.as_str()).collect();
        assert_eq!(classes, ["Wall", "Door", "DoorWall", "Window"]);
        assert_eq!(p[1].location, p[2].location);
    }

    #[test]
    fn les_sols_sont_des_dalles_de_5_m_au_plus() {
        let k = art_deco();
        let b = boite("Sol", "sol", [0.0, 0.0, 364.0], [1024.0, 1536.0, 384.0]);
        let p = planifier(&k, &[b], "", false).unwrap();
        assert_eq!(p.len(), 6);
        let (min, max) = emprise(&p[0], &k.pieces["sol"][0]);
        assert!(
            proche(min[0], 0.0)
                && proche(max[0], 512.0)
                && proche(min[1], 0.0)
                && proche(max[1], 512.0),
            "{min:?} {max:?}"
        );
        assert!(proche(max[2], 384.0));
    }

    #[test]
    fn un_escalier_a_sa_taille_monte_vers_son_sol() {
        let k = art_deco();
        // Rez-de-chaussée, étage à 3,84 m de x = 512 à 1536 ; escalier de x = 0 à 512, qui monte vers +x.
        let boites = [
            boite("Etage", "sol", [512.0, 0.0, 364.0], [1536.0, 1024.0, 384.0]),
            boite(
                "Escalier",
                "escalier",
                [0.0, 0.0, 0.0],
                [512.0, 262.0, 384.0],
            ),
        ];
        let p = planifier(&k, &boites, "", false).unwrap();
        let e: Vec<&Pose> = p.iter().filter(|x| x.class == "Stair").collect();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].yaw, 90.0);
        assert_eq!(e[0].scale, [1.0, 1.0, 1.0]);
        let (min, max) = emprise(e[0], &k.pieces["escalier"][0]);
        assert!(
            proche(min[0], 0.0) && proche(max[0], 512.0),
            "{min:?} {max:?}"
        );
        assert!(proche(e[0].location[2], 0.0));
    }

    #[test]
    fn deux_etages_d_escalier_s_empilent() {
        let k = art_deco();
        let mut b = boite(
            "Escalier",
            "escalier",
            [0.0, 0.0, 0.0],
            [600.0, 1100.0, 768.0],
        );
        b.sens = Some("-y".into());
        let sol = boite("Haut", "sol", [0.0, -1024.0, 748.0], [600.0, 0.0, 768.0]);
        let p = planifier(&k, &[b, sol], "", false).unwrap();
        let e: Vec<&Pose> = p.iter().filter(|x| x.class == "StairW").collect();
        assert_eq!(e.len(), 2);
        // La plus haute finit au bord du sol d'arrivée (y = 0), la plus basse 5,12 m plus loin.
        let (min, _) = emprise(e[1], &k.pieces["escalier-large"][0]);
        assert!(proche(min[1], 0.0), "{min:?}");
        assert!(proche(e[1].location[2], 384.0) && proche(e[0].location[2], 0.0));
    }

    #[test]
    fn une_montee_de_5_m_est_refusee() {
        let k = art_deco();
        let boites = [
            boite("Etage", "sol", [512.0, 0.0, 480.0], [1536.0, 1024.0, 500.0]),
            boite(
                "Escalier",
                "escalier",
                [0.0, 0.0, 0.0],
                [512.0, 262.0, 500.0],
            ),
        ];
        let e = planifier(&k, &boites, "", false).unwrap_err().to_string();
        assert!(
            e.contains("Déplacez le sol, pas l'escalier") && e.contains("384"),
            "{e}"
        );
    }

    #[test]
    fn un_escalier_qui_debouche_sur_le_vide_est_refuse() {
        let k = art_deco();
        let b = boite(
            "Escalier",
            "escalier",
            [0.0, 0.0, 0.0],
            [512.0, 262.0, 384.0],
        );
        let e = planifier(&k, &[b], "", false).unwrap_err().to_string();
        assert!(e.contains("débouche sur le vide"), "{e}");
    }

    #[test]
    fn un_mur_de_23_m_devient_un_immeuble_en_facades_de_10_m() {
        let k = hlod();
        let b = boite("Rue", "mur", [0.0, 0.0, 0.0], [2300.0, 60.0, 1540.0]);
        let p = planifier(&k, &[b], "Brick", false).unwrap();
        let bas: Vec<&Pose> = p.iter().filter(|x| x.class == "Base").collect();
        assert_eq!(bas.len(), 2, "deux façades");
        // Façades de 11,5 m : les fenêtres gardent presque leur largeur.
        assert!(
            bas[0].scale[0] > 1.0 && bas[0].scale[0] < 1.2,
            "{:?}",
            bas[0].scale
        );
        assert!(proche(bas[0].scale[2], 385.0 / 296.0));
        // 15,4 m : un bas, deux étages du milieu, un toit.
        assert_eq!(p.iter().filter(|x| x.class == "Mid").count(), 4);
        assert_eq!(p.iter().filter(|x| x.class == "Top").count(), 2);
    }

    #[test]
    fn un_sol_en_hauteur_recoit_des_garde_corps_sauf_contre_un_mur_ou_un_escalier() {
        let k = art_deco();
        let boites = [
            boite("Etage", "sol", [512.0, 0.0, 364.0], [1024.0, 512.0, 384.0]),
            boite("Mur", "mur", [1024.0, 0.0, 0.0], [1054.0, 512.0, 768.0]),
            boite(
                "Escalier",
                "escalier",
                [0.0, 0.0, 0.0],
                [512.0, 262.0, 384.0],
            ),
        ];
        let p = planifier(&k, &boites, "", true).unwrap();
        // 4 bords : le mur (est) et l'escalier (ouest) en bordent deux ; restent nord et sud.
        assert_eq!(p.iter().filter(|x| x.class == "Rail").count(), 2);
    }

    #[test]
    fn un_kit_pas_verifie_est_refuse() {
        let mut k = art_deco();
        k.pieces.get_mut("mur").unwrap()[0].status = "inconnu".into();
        let b = boite("Mur", "mur", [0.0, 0.0, 0.0], [512.0, 30.0, 384.0]);
        let p = planifier(&k, &[b], "", false).unwrap();
        let e = controler(&k, &p).unwrap_err().to_string();
        assert!(e.contains("catalog_validate") && e.contains("Wall"), "{e}");
    }

    #[test]
    fn roles_d_apres_le_nom_et_la_forme() {
        assert_eq!(role_du_nom("Escalier_1"), Some("escalier"));
        assert_eq!(role_du_nom("Garde-corps est"), Some("garde-corps"));
        assert_eq!(role_du_nom("Mur nord"), Some("mur"));
        assert_eq!(role_du_nom("Bloc 3"), None);
        assert_eq!(role_de_forme([500.0, 500.0, 10.0]), "sol");
        assert_eq!(role_de_forme([500.0, 15.0, 200.0]), "mur");
    }

    /// Les kits de la graine, avec les bornes et statuts de la graine du catalogue (sans base de données).
    fn kits_de_la_graine() -> BTreeMap<String, Kit> {
        let cat: Vec<Value> =
            serde_json::from_str(include_str!("../data/catalogue_escape.json")).unwrap();
        let kits: Vec<Value> =
            serde_json::from_str(include_str!("../data/kits_modulaires.json")).unwrap();
        let mut out: BTreeMap<String, Kit> = BTreeMap::new();
        for k in kits {
            let class = k["class"].as_str().unwrap();
            let e = cat
                .iter()
                .find(|e| e["class"] == class)
                .unwrap_or_else(|| panic!("{class} absent du catalogue"));
            let v = |c: &str| -> [f64; 3] {
                let a = e[c]
                    .as_array()
                    .unwrap_or_else(|| panic!("{class} n'est pas mesurée"));
                [
                    a[0].as_f64().unwrap(),
                    a[1].as_f64().unwrap(),
                    a[2].as_f64().unwrap(),
                ]
            };
            let nom = k["kit"].as_str().unwrap().to_string();
            let style = k["style"].as_str().unwrap();
            let role = k["role"].as_str().unwrap();
            let cle = if style.is_empty() {
                role.to_string()
            } else {
                format!("{role}:{style}")
            };
            let kit = out.entry(nom.clone()).or_insert_with(|| Kit {
                nom,
                ..Default::default()
            });
            kit.pieces.entry(cle).or_default().push(Piece {
                class: class.into(),
                min: v("min"),
                max: v("max"),
                status: e["status"].as_str().unwrap().into(),
            });
        }
        out
    }

    #[test]
    fn les_kits_de_la_graine_sont_mesures_et_verifies() {
        let kits = kits_de_la_graine();
        // Les deux kits d'origine (#817) et ceux trouvés en passant en revue la bibliothèque (#893).
        assert!(kits.contains_key("ArtDeco_Bank") && kits.contains_key("HLOD_City"));
        for k in kits.values() {
            for p in k.pieces.values().flatten() {
                assert_eq!(p.status, "verifie", "{}", p.class);
            }
        }
    }

    /// Scène d'essai du critère 1 (#817), à 600 m au sud de l'île : deux pièces, une cloison avec porte, une fenêtre,
    /// un plafond, une mezzanine à 3,84 m avec son escalier et ses garde-corps.
    fn scene(oy: f64) -> Vec<Boite> {
        let b = |n: &str, r: &str, min: [f64; 3], max: [f64; 3]| Boite {
            nom: n.into(),
            role: r.into(),
            min: [min[0], min[1] + oy, min[2]],
            max: [max[0], max[1] + oy, max[2]],
            sens: None,
        };
        vec![
            b("Sol", "sol", [0.0, 0.0, -20.0], [2048.0, 1024.0, 0.0]),
            b("Mur sud", "mur", [0.0, -15.0, 0.0], [2048.0, 15.0, 384.0]),
            b(
                "Fenêtre sud",
                "fenetre",
                [1100.0, -20.0, 100.0],
                [1400.0, 20.0, 300.0],
            ),
            b(
                "Mur nord",
                "mur",
                [0.0, 1009.0, 0.0],
                [2048.0, 1039.0, 768.0],
            ),
            b("Mur ouest", "mur", [-15.0, 0.0, 0.0], [15.0, 1024.0, 384.0]),
            b(
                "Mur est",
                "mur",
                [2033.0, 0.0, 0.0],
                [2063.0, 1024.0, 768.0],
            ),
            b(
                "Cloison",
                "mur",
                [1009.0, 0.0, 0.0],
                [1039.0, 1024.0, 384.0],
            ),
            b(
                "Porte",
                "porte",
                [1000.0, 512.0, 0.0],
                [1050.0, 1024.0, 300.0],
            ),
            b(
                "Plafond",
                "plafond",
                [0.0, 0.0, 344.0],
                [1009.0, 1024.0, 384.0],
            ),
            b(
                "Mezzanine",
                "sol",
                [1548.0, 0.0, 364.0],
                [2033.0, 1009.0, 384.0],
            ),
            b(
                "Escalier",
                "escalier",
                [1036.0, 0.0, 0.0],
                [1548.0, 262.0, 384.0],
            ),
        ]
    }

    #[test]
    fn la_scene_d_essai_a_tout_ce_qu_il_faut() {
        let kits = kits_de_la_graine();
        let k = &kits["ArtDeco_Bank"];
        let p = planifier(k, &scene(0.0), "", true).unwrap();
        let n = |r: &str| p.iter().filter(|x| x.class == k.pieces[r][0].class).count();
        assert_eq!(n("porte"), 1);
        assert_eq!(n("mur-porte"), 1);
        assert_eq!(n("fenetre"), 1);
        assert_eq!(n("escalier"), 1);
        assert!(n("garde-corps") >= 2, "{}", n("garde-corps"));
        assert!(n("sol") >= 8 && n("plafond") == 4 && n("mur") >= 15);
        controler(k, &p).unwrap();
    }

    /// Chaque kit de la graine (#893) a son aperçu (titre, ambiance, palette de 3 à 5 couleurs, 2 captures présentes
    /// dans `web/public/kits`), toutes ses pièces validées par un envoi en session, et le planificateur sait construire
    /// la scène d'essai avec lui.
    #[test]
    fn chaque_kit_a_son_apercu_et_des_pieces_validees() {
        let apercus: Vec<Value> =
            serde_json::from_str(include_str!("../data/kits_apercu.json")).unwrap();
        let cat: Vec<Value> =
            serde_json::from_str(include_str!("../data/catalogue_escape.json")).unwrap();
        let kits = kits_de_la_graine();
        assert!(kits.len() >= 10, "{} kits", kits.len());
        let racine = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/public");
        for (nom, k) in &kits {
            let a = apercus
                .iter()
                .find(|a| a["kit"] == nom.as_str())
                .unwrap_or_else(|| panic!("{nom} sans aperçu"));
            assert!(
                !a["title"].as_str().unwrap().is_empty() && !a["mood"].as_str().unwrap().is_empty()
            );
            let pal = a["palette"].as_array().unwrap();
            assert!(
                (3..=5).contains(&pal.len()),
                "{nom} : palette de {}",
                pal.len()
            );
            for im in a["images"].as_array().unwrap() {
                let f = racine.join(im.as_str().unwrap().trim_start_matches('/'));
                assert!(f.exists(), "{nom} : {} manquante", f.display());
            }
            for p in k.pieces.values().flatten() {
                let e = cat.iter().find(|e| e["class"] == p.class.as_str()).unwrap();
                assert_eq!(e["status"], "verifie", "{nom} : {} pas validée", p.class);
            }
            if nom != "HLOD_City" {
                let boites: Vec<Boite> = scene(0.0)
                    .into_iter()
                    .filter(|b| match b.role.as_str() {
                        "porte" => k.a("porte") && k.a("mur-porte"),
                        r @ ("fenetre" | "escalier" | "plafond") => k.a(r),
                        _ => true,
                    })
                    .collect();
                let p = planifier(k, &boites, "", true).unwrap();
                controler(k, &p).unwrap();
            }
        }
    }

    /// Bâtiments témoins des kits (#893) : pour chaque kit de la graine (sauf les immeubles HLOD), le plan de la scène
    /// d'essai sans ce que le kit n'a pas (porte, fenêtre, escalier, plafond), écrit dans `POP_PLANS/<kit>.json`.
    #[test]
    #[ignore]
    fn plans_des_temoins() {
        let dossier = std::path::PathBuf::from(std::env::var("POP_PLANS").unwrap());
        for (nom, k) in kits_de_la_graine() {
            if k.nom == "HLOD_City" {
                continue;
            }
            let boites: Vec<Boite> = scene(-60000.0)
                .into_iter()
                .filter(|b| match b.role.as_str() {
                    "porte" => k.a("porte") && k.a("mur-porte"),
                    r @ ("fenetre" | "escalier" | "plafond") => k.a(r),
                    _ => true,
                })
                .collect();
            match planifier(&k, &boites, "", true) {
                Ok(p) => {
                    let items: Vec<Value> = p.iter().map(|x| x.json("POP_Essai_Kit")).collect();
                    println!("{nom} : {} pièces", items.len());
                    std::fs::write(
                        dossier.join(format!("{nom}.json")),
                        json!({ "items": items, "hide": [] }).to_string(),
                    )
                    .unwrap();
                }
                Err(e) => println!("{nom} : REFUS {e}"),
            }
        }
    }

    /// Écrit le plan de la scène d'essai dans le fichier `POP_PLAN` (pour le test du relais sur le vrai UEFN).
    #[test]
    #[ignore]
    fn plan_de_la_scene_d_essai() {
        let kits = kits_de_la_graine();
        let k = &kits[std::env::var("POP_KIT_NOM")
            .as_deref()
            .unwrap_or("ArtDeco_Bank")];
        let boites = if k.nom == "HLOD_City" {
            vec![Boite {
                nom: "Rue".into(),
                role: "mur".into(),
                min: [0.0, -62000.0, 0.0],
                max: [2300.0, -61940.0, 1540.0],
                sens: None,
            }]
        } else {
            scene(-60000.0)
        };
        let p = planifier(k, &boites, "Brick", true).unwrap();
        let items: Vec<Value> = p.iter().map(|x| x.json("POP_Essai_Kit")).collect();
        println!("{} pièces", items.len());
        std::fs::write(
            std::env::var("POP_PLAN").unwrap(),
            json!({ "items": items, "hide": [] }).to_string(),
        )
        .unwrap();
    }

    fn apercus() -> Vec<Value> {
        serde_json::from_str(include_str!("../data/kits_apercu.json")).unwrap()
    }

    #[test]
    fn un_theme_desert_suggere_des_kits_de_desert_avec_leur_raison() {
        let k = classer(apercus(), "Une oasis dans le désert, avec quelques constructions humaines. Desertic, bright light, burning sun");
        let premiers: Vec<&str> = k
            .iter()
            .take(3)
            .map(|a| a["kit"].as_str().unwrap())
            .collect();
        assert_eq!(premiers[0], "SunGold", "{premiers:?}");
        assert!(
            premiers
                .iter()
                .any(|p| ["Quarry", "Estate", "Village"].contains(p)),
            "{premiers:?}"
        );
        assert!(k[0]["match"]["reason"].as_str().unwrap().contains("désert"));
        assert!(k[0]["match"]["reason"].as_str().unwrap().contains("oasis"));
    }

    #[test]
    fn sans_theme_l_ordre_ne_change_pas() {
        let avant: Vec<Value> = apercus().iter().map(|a| a["kit"].clone()).collect();
        let k = classer(apercus(), "  ");
        let apres: Vec<Value> = k.iter().map(|a| a["kit"].clone()).collect();
        assert_eq!(avant, apres);
        assert!(k.iter().all(|a| a["match"]["score"] == 0));
    }

    #[test]
    fn anglais_pluriels_et_mots_composes() {
        let k = classer(apercus(), "medieval castles");
        assert!(["LightCastle", "Brimstone"].contains(&k[0]["kit"].as_str().unwrap()));
        let k = classer(apercus(), "un hôtel des années 30, art déco");
        assert_eq!(k[0]["kit"], "ArtDeco_Bank");
        assert!(k[0]["match"]["reason"]
            .as_str()
            .unwrap()
            .contains("art déco"));
        // « art » seul ne suffit pas pour « art déco »
        let k = classer(apercus(), "art");
        assert!(k.iter().all(|a| a["match"]["score"] == 0));
    }

    #[test]
    fn chaque_kit_a_des_mots_cles() {
        for a in apercus() {
            assert!(
                a["keywords"]
                    .as_array()
                    .map(|k| k.len() >= 5)
                    .unwrap_or(false),
                "{}",
                a["kit"]
            );
        }
    }

    #[tokio::test]
    async fn list_kits_suit_le_brief_dans_le_meme_ordre_que_la_galerie() {
        let st = crate::test_state().await;
        seed(&st.db).await.unwrap();
        let sid: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES ('S') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        let mid: i64 =
            sqlx::query_scalar("INSERT INTO maps (studio_id, name) VALUES (?, 'M') RETURNING id")
                .bind(sid)
                .fetch_one(&st.db)
                .await
                .unwrap();
        let ordre = |v: &Value| -> Vec<String> {
            v["kits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| k["kit"].as_str().unwrap().to_string())
                .collect()
        };
        // Sans brief ni mots-clés : ordre alphabétique, aucun score.
        let r = lister(&st, mid, &json!({})).await.unwrap();
        assert!(r["kits"]
            .as_array()
            .unwrap()
            .iter()
            .all(|k| k["match"]["score"] == 0));
        sqlx::query(
            "INSERT INTO style_briefs (map_id, experience, theme, ambiance) VALUES (?, ?, ?, ?)",
        )
        .bind(mid)
        .bind("Une oasis dans le désert, avec quelques constructions humaines")
        .bind("Desertic")
        .bind("burning sun")
        .execute(&st.db)
        .await
        .unwrap();
        let r = lister(&st, mid, &json!({})).await.unwrap();
        let texte = texte_du_brief(&st, mid).await.unwrap();
        let galerie: Vec<String> = classer(
            apercus()
                .into_iter()
                .filter(|a| ordre(&r).iter().any(|k| a["kit"] == k.as_str()))
                .collect(),
            &texte,
        )
        .iter()
        .map(|a| a["kit"].as_str().unwrap().to_string())
        .collect();
        assert_eq!(ordre(&r), galerie);
        assert_eq!(r["kits"][0]["kit"], "SunGold");
        assert!(r["kits"][0]["match"]["reason"]
            .as_str()
            .unwrap()
            .contains("désert"));
        // Les mots-clés d'une IA passent avant le brief.
        let r = lister(&st, mid, &json!({ "keywords": "medieval castle" }))
            .await
            .unwrap();
        assert!(["LightCastle", "Brimstone", "PrincessCastle"]
            .contains(&r["kits"][0]["kit"].as_str().unwrap()));
    }
}
