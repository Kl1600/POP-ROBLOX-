//! Image du plan 2D vu de dessus, une par étage (#816) : zones colorées par usage, grille en cases de 5,12 m, noms sur
//! des étiquettes blanches, portes, escaliers, apparitions, puis les objectifs dessinés en dernier (méthode d'Escape :
//! sinon les chevauchements cachent justement ce qu'on veut juger). L'IA la regarde (`render_plan`, `voir`) et
//! l'humain la voit dans POP, avant toute construction.
use crate::{
    access::map_ctx,
    auth::AuthUser,
    error::{bad, AppError},
    AppState,
};
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use axum::{
    extract::{Path, State},
    http::header,
    response::IntoResponse,
};
use image::{Rgba, RgbaImage};
use serde_json::{json, Value};

const POLICE: &[u8] = include_bytes!("../assets/polices/Poppins-Bold.ttf");
/// Case de construction de Fortnite (cm).
const CASE: f64 = 512.0;
const MARGE: f64 = 70.0;
const LEGENDE: u32 = 300;
const MAX_L: f64 = 1300.0;
const MAX_H: f64 = 1000.0;

/// Couleur de chaque usage de zone (pas de violet : style de POP).
pub fn couleur_usage(u: &str) -> [u8; 3] {
    match u {
        "place" => [0xE9, 0xE4, 0xD6],
        "jardin" => [0xCF, 0xE3, 0xC4],
        "rue" => [0xD5, 0xD5, 0xD5],
        "interieur" | "bureau" | "securite" | "controle" | "reserve" | "labo" | "salon"
        | "couloir" | "banque" => [0xD9, 0xE6, 0xF2],
        "galerie" | "tresor" => [0xEC, 0xE3, 0xC8],
        "parc" | "serre" => [0xCF, 0xE3, 0xC4],
        "arene" => [0xF2, 0xD9, 0xC4],
        "base" => [0xC6, 0xD4, 0xF0],
        "chemin" => [0xE6, 0xD3, 0xA8],
        "point-de-vue" => [0xCD, 0xEB, 0xE6],
        "repere" => [0xF6, 0xE7, 0xA6],
        "escalier" => [0xBF, 0xD9, 0xCF],
        "eau" => [0xBD, 0xE3, 0xF2],
        "vide" => [0xFF, 0xFF, 0xFF],
        _ => [0xEE, 0xEE, 0xEE],
    }
}

/// Libellé français d'un usage, pour la légende.
fn libelle(u: &str) -> &str {
    match u {
        "interieur" => "intérieur",
        "arene" => "arène",
        "point-de-vue" => "point de vue",
        "repere" => "repère",
        "" => "sans usage",
        x => x,
    }
}

struct Vue {
    xmax: f64,
    ymin: f64,
    k: f64,
}

impl Vue {
    /// cm (X vers l'avant, Y vers la droite) → pixels : X vers le haut, Y vers la droite, comme la page Plan 2D.
    fn px(&self, x: f64, y: f64) -> (f64, f64) {
        (
            MARGE + (y - self.ymin) * self.k,
            MARGE + (self.xmax - x) * self.k,
        )
    }
}

fn melange(img: &mut RgbaImage, x: i64, y: i64, c: [u8; 3], a: f64) {
    if x < 0 || y < 0 || x >= img.width() as i64 || y >= img.height() as i64 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    for i in 0..3 {
        p[i] = (p[i] as f64 * (1.0 - a) + c[i] as f64 * a).round() as u8;
    }
}

/// Remplit un polygone (pixels), règle pair-impair, avec l'opacité `a`.
fn polygone(img: &mut RgbaImage, pts: &[(f64, f64)], c: [u8; 3], a: f64) {
    if pts.len() < 3 {
        return;
    }
    let y0 = pts
        .iter()
        .map(|p| p.1)
        .fold(f64::MAX, f64::min)
        .floor()
        .max(0.0) as i64;
    let y1 = pts
        .iter()
        .map(|p| p.1)
        .fold(f64::MIN, f64::max)
        .ceil()
        .min(img.height() as f64) as i64;
    for y in y0..y1 {
        let yc = y as f64 + 0.5;
        let mut xs = vec![];
        for i in 0..pts.len() {
            let (a1, b1) = (pts[i], pts[(i + 1) % pts.len()]);
            if (a1.1 <= yc) != (b1.1 <= yc) {
                xs.push(a1.0 + (yc - a1.1) / (b1.1 - a1.1) * (b1.0 - a1.0));
            }
        }
        xs.sort_by(|p, q| p.total_cmp(q));
        for paire in xs.chunks(2) {
            if let [g, d] = paire {
                for x in g.round() as i64..d.round() as i64 {
                    melange(img, x, y, c, a);
                }
            }
        }
    }
}

/// Trait épais de (x0, y0) à (x1, y1).
fn trait_(img: &mut RgbaImage, p: (f64, f64), q: (f64, f64), e: f64, c: [u8; 3]) {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let l = (dx * dx + dy * dy).sqrt().max(0.001);
    let (nx, ny) = (-dy / l * e / 2.0, dx / l * e / 2.0);
    polygone(
        img,
        &[
            (p.0 + nx, p.1 + ny),
            (q.0 + nx, q.1 + ny),
            (q.0 - nx, q.1 - ny),
            (p.0 - nx, p.1 - ny),
        ],
        c,
        1.0,
    );
}

fn contour(img: &mut RgbaImage, pts: &[(f64, f64)], e: f64, c: [u8; 3]) {
    for i in 0..pts.len() {
        trait_(img, pts[i], pts[(i + 1) % pts.len()], e, c);
    }
}

fn disque(img: &mut RgbaImage, c0: (f64, f64), r: f64, c: [u8; 3]) {
    let pts: Vec<(f64, f64)> = (0..32)
        .map(|i| {
            let t = i as f64 / 32.0 * std::f64::consts::TAU;
            (c0.0 + r * t.cos(), c0.1 + r * t.sin())
        })
        .collect();
    polygone(img, &pts, c, 1.0);
}

fn largeur(police: &FontRef, t: f32, s: &str) -> f32 {
    let f = police.as_scaled(PxScale::from(t));
    s.chars().map(|c| f.h_advance(f.glyph_id(c))).sum()
}

/// Texte à gauche en (x, ligne de base y).
fn texte(img: &mut RgbaImage, police: &FontRef, t: f32, s: &str, x: f32, y: f32, c: [u8; 3]) {
    let f = police.as_scaled(PxScale::from(t));
    let mut cx = x;
    for ch in s.chars() {
        let id = f.glyph_id(ch);
        let g = id.with_scale_and_position(PxScale::from(t), ab_glyph::point(cx, y));
        if let Some(o) = police.outline_glyph(g) {
            let b = o.px_bounds();
            o.draw(|gx, gy, v| {
                melange(
                    img,
                    b.min.x as i64 + gx as i64,
                    b.min.y as i64 + gy as i64,
                    c,
                    v as f64,
                );
            });
        }
        cx += f.h_advance(id);
    }
}

/// Étiquette blanche bordée, centrée sur (cx, cy).
fn etiquette(img: &mut RgbaImage, police: &FontRef, s: &str, cx: f64, cy: f64) {
    let t = 15.0;
    let l = largeur(police, t, s) as f64;
    let (x0, y0, x1, y1) = (cx - l / 2.0 - 6.0, cy - 11.0, cx + l / 2.0 + 6.0, cy + 11.0);
    let r = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    polygone(img, &r, [255, 255, 255], 0.95);
    contour(img, &r, 1.0, [0x55, 0x55, 0x55]);
    texte(
        img,
        police,
        t,
        s,
        (cx - l / 2.0) as f32,
        (cy + 5.5) as f32,
        [0x11, 0x11, 0x11],
    );
}

/// Contour d'un objet en pixels (zone tournée, cercle, polygone).
fn forme(o: &Value, v: &Vue) -> Vec<(f64, f64)> {
    let f = |k: &str| o[k].as_f64().unwrap_or(0.0);
    let pts: Vec<(f64, f64)> = o["points"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some(v.px(p[0].as_f64()?, p[1].as_f64()?)))
        .collect();
    if !pts.is_empty() {
        return pts;
    }
    let (cx, cy) = v.px(f("x"), f("y"));
    if o["kind"] == "cercle" {
        let r = f("w") / 2.0 * v.k;
        return (0..48)
            .map(|i| {
                let t = i as f64 / 48.0 * std::f64::consts::TAU;
                (cx + r * t.cos(), cy + r * t.sin())
            })
            .collect();
    }
    // w le long de X (vertical à l'écran), h le long de Y (horizontal) ; rotation en degrés, comme la page.
    let (lw, lh) = (f("h") * v.k / 2.0, f("w") * v.k / 2.0);
    let (s, c) = f("rotation").to_radians().sin_cos();
    [(-lw, -lh), (lw, -lh), (lw, lh), (-lw, lh)]
        .iter()
        .map(|(x, y)| (cx + x * c - y * s, cy + x * s + y * c))
        .collect()
}

fn centre(pts: &[(f64, f64)]) -> (f64, f64) {
    let n = pts.len().max(1) as f64;
    (
        pts.iter().map(|p| p.0).sum::<f64>() / n,
        pts.iter().map(|p| p.1).sum::<f64>() / n,
    )
}

/// L'image PNG d'un étage du plan.
pub fn rendre(plan: &Value, floor_id: i64) -> Result<Vec<u8>, AppError> {
    let etage = plan["floors"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| f["id"].as_i64() == Some(floor_id))
        .ok_or_else(|| bad("Étage introuvable sur cette map."))?;
    let objets: Vec<&Value> = plan["objects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| o["floor_id"].as_i64() == Some(floor_id))
        .collect();
    // Emprise en cm (au moins 4 cases), sur la grille.
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for o in &objets {
        let f = |k: &str| o[k].as_f64().unwrap_or(0.0);
        let r = f("w").max(f("h")) / 2.0;
        let mut pts: Vec<(f64, f64)> = o["points"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
            .collect();
        if pts.is_empty() {
            let r = if o["kind"] == "appareil" {
                100.0
            } else {
                r * 1.42
            };
            pts = vec![(f("x") - r, f("y") - r), (f("x") + r, f("y") + r)];
        }
        for (x, y) in pts {
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
    }
    if objets.is_empty() {
        (x0, x1, y0, y1) = (0.0, 4.0 * CASE, 0.0, 4.0 * CASE);
    }
    let (x0, y0) = (
        (x0 / CASE).floor() * CASE - CASE,
        (y0 / CASE).floor() * CASE - CASE,
    );
    let (x1, y1) = (
        (x1 / CASE).ceil() * CASE + CASE,
        (y1 / CASE).ceil() * CASE + CASE,
    );
    let k = (MAX_L / (y1 - y0)).min(MAX_H / (x1 - x0)).min(0.5);
    let v = Vue {
        xmax: x1,
        ymin: y0,
        k,
    };
    let (lp, hp) = (
        ((y1 - y0) * k + 2.0 * MARGE) as u32,
        ((x1 - x0) * k + 2.0 * MARGE) as u32,
    );
    let mut img = RgbaImage::from_pixel(lp + LEGENDE, hp.max(420), Rgba([255, 255, 255, 255]));
    let police = FontRef::try_from_slice(POLICE)
        .map_err(|_| AppError::Internal(anyhow::anyhow!("police du plan illisible")))?;

    // Grille : une case de 5,12 m.
    let mut x = x0;
    while x <= x1 + 1.0 {
        let (_, py) = v.px(x, y0);
        trait_(
            &mut img,
            (MARGE, py),
            (MARGE + (y1 - y0) * k, py),
            1.0,
            [0xE4, 0xE4, 0xE4],
        );
        x += CASE;
    }
    let mut y = y0;
    while y <= y1 + 1.0 {
        let (px, _) = v.px(x0, y);
        trait_(
            &mut img,
            (px, MARGE),
            (px, MARGE + (x1 - x0) * k),
            1.0,
            [0xE4, 0xE4, 0xE4],
        );
        y += CASE;
    }
    // Zones, par usage ; les escaliers hachurés, les repères bordés d'or.
    let mut usages: Vec<String> = vec![];
    for o in objets
        .iter()
        .filter(|o| matches!(o["kind"].as_str(), Some("zone" | "cercle" | "polygone")))
    {
        let u = o["usage"].as_str().unwrap_or("").to_string();
        let pts = forme(o, &v);
        polygone(&mut img, &pts, couleur_usage(&u), 0.92);
        if u == "escalier" {
            // Hachures diagonales, limitées à la zone.
            let (bx0, bx1) = (
                pts.iter().map(|p| p.0).fold(f64::MAX, f64::min),
                pts.iter().map(|p| p.0).fold(f64::MIN, f64::max),
            );
            let (by0, by1) = (
                pts.iter().map(|p| p.1).fold(f64::MAX, f64::min),
                pts.iter().map(|p| p.1).fold(f64::MIN, f64::max),
            );
            for py in by0 as i64..by1 as i64 {
                for px in bx0 as i64..bx1 as i64 {
                    if (px + py).rem_euclid(10) < 2
                        && dedans(&pts, (px as f64 + 0.5, py as f64 + 0.5))
                    {
                        melange(&mut img, px, py, [0x44, 0x66, 0x55], 0.8);
                    }
                }
            }
        }
        let landmark =
            o["landmark"].as_bool().unwrap_or(false) || o["landmark"].as_i64() == Some(1);
        contour(
            &mut img,
            &pts,
            if landmark { 4.0 } else { 2.0 },
            if landmark {
                [0xC8, 0x8A, 0x00]
            } else {
                [0x66, 0x66, 0x66]
            },
        );
        if !usages.contains(&u) {
            usages.push(u);
        }
    }
    // Chemins et murs.
    for o in &objets {
        let pts = forme(o, &v);
        match o["kind"].as_str() {
            Some("chemin") => {
                for w in pts.windows(2) {
                    trait_(
                        &mut img,
                        w[0],
                        w[1],
                        (300.0 * k).max(5.0),
                        [0xC2, 0xA8, 0x78],
                    );
                }
            }
            Some("mur") => {
                for w in pts.windows(2) {
                    trait_(
                        &mut img,
                        w[0],
                        w[1],
                        (40.0 * k).max(4.0),
                        [0x33, 0x37, 0x3D],
                    );
                }
            }
            _ => {}
        }
    }
    // Portes et autres appareils, puis apparitions, puis les objectifs en dernier.
    let appareils: Vec<&&Value> = objets.iter().filter(|o| o["kind"] == "appareil").collect();
    for o in &appareils {
        let p = v.px(
            o["x"].as_f64().unwrap_or(0.0),
            o["y"].as_f64().unwrap_or(0.0),
        );
        match o["device"].as_str().unwrap_or("") {
            "porte" => {
                let r = (CASE / 2.0 * k).max(8.0);
                let (s, c) = o["rotation"].as_f64().unwrap_or(0.0).to_radians().sin_cos();
                trait_(
                    &mut img,
                    (p.0 - r * c, p.1 - r * s),
                    (p.0 + r * c, p.1 + r * s),
                    (60.0 * k).max(6.0),
                    [0x8A, 0x5A, 0x33],
                );
            }
            "apparition" | "objectif" => {}
            _ => {
                let r = 7.0;
                polygone(
                    &mut img,
                    &[
                        (p.0 - r, p.1 - r),
                        (p.0 + r, p.1 - r),
                        (p.0 + r, p.1 + r),
                        (p.0 - r, p.1 + r),
                    ],
                    [0x55, 0x55, 0x55],
                    1.0,
                );
            }
        }
    }
    // Noms sur des étiquettes blanches.
    for o in &objets {
        let nom = o["name"].as_str().unwrap_or("").trim();
        if nom.is_empty() || o["kind"] == "appareil" {
            continue;
        }
        let pts = forme(o, &v);
        let (cx, mut cy) = centre(&pts);
        // Une zone garde son nom en haut : son centre est souvent pris par un repère (fontaine, statue…).
        if o["kind"] == "zone" {
            let haut = pts.iter().map(|p| p.1).fold(f64::MAX, f64::min);
            cy = cy.min(haut + 20.0);
        }
        etiquette(&mut img, &police, nom, cx, cy);
    }
    for o in appareils.iter().filter(|o| o["device"] == "apparition") {
        let p = v.px(
            o["x"].as_f64().unwrap_or(0.0),
            o["y"].as_f64().unwrap_or(0.0),
        );
        polygone(
            &mut img,
            &[
                (p.0, p.1 - 12.0),
                (p.0 + 11.0, p.1 + 9.0),
                (p.0 - 11.0, p.1 + 9.0),
            ],
            [0x24, 0x57, 0xC5],
            1.0,
        );
    }
    for (i, o) in appareils
        .iter()
        .filter(|o| o["device"] == "objectif")
        .enumerate()
    {
        let p = v.px(
            o["x"].as_f64().unwrap_or(0.0),
            o["y"].as_f64().unwrap_or(0.0),
        );
        disque(&mut img, p, 14.0, [0xFF, 0x8A, 0x00]);
        let lettre = o["name"]
            .as_str()
            .filter(|n| n.chars().count() == 1)
            .map(String::from)
            .unwrap_or_else(|| ((b'A' + (i % 26) as u8) as char).to_string());
        let l = largeur(&police, 16.0, &lettre) as f64;
        texte(
            &mut img,
            &police,
            16.0,
            &lettre,
            (p.0 - l / 2.0) as f32,
            (p.1 + 6.0) as f32,
            [255, 255, 255],
        );
    }

    // Titre, légende des usages, échelle.
    let gx = (lp + 10) as f32;
    let titre = etage["name"].as_str().unwrap_or("Étage");
    texte(
        &mut img,
        &police,
        22.0,
        titre,
        MARGE as f32,
        (MARGE / 2.0 + 8.0) as f32,
        [0x11, 0x11, 0x11],
    );
    let mut ly = MARGE as f32;
    texte(
        &mut img,
        &police,
        16.0,
        "Usages",
        gx,
        ly,
        [0x11, 0x11, 0x11],
    );
    for u in &usages {
        ly += 26.0;
        let c = couleur_usage(u);
        let r = [
            (gx as f64, ly as f64 - 14.0),
            (gx as f64 + 22.0, ly as f64 - 14.0),
            (gx as f64 + 22.0, ly as f64 + 4.0),
            (gx as f64, ly as f64 + 4.0),
        ];
        polygone(&mut img, &r, c, 1.0);
        contour(&mut img, &r, 1.0, [0x66, 0x66, 0x66]);
        texte(
            &mut img,
            &police,
            14.0,
            libelle(u),
            gx + 30.0,
            ly,
            [0x22, 0x22, 0x22],
        );
    }
    let symboles: [(&str, [u8; 3]); 4] = [
        ("porte", [0x8A, 0x5A, 0x33]),
        ("apparition", [0x24, 0x57, 0xC5]),
        ("objectif", [0xFF, 0x8A, 0x00]),
        ("repère (bord or)", [0xC8, 0x8A, 0x00]),
    ];
    ly += 20.0;
    for (s, c) in symboles {
        ly += 24.0;
        disque(&mut img, (gx as f64 + 11.0, ly as f64 - 5.0), 8.0, c);
        texte(
            &mut img,
            &police,
            14.0,
            s,
            gx + 30.0,
            ly,
            [0x22, 0x22, 0x22],
        );
    }
    ly += 40.0;
    let l = CASE * k;
    trait_(
        &mut img,
        (gx as f64, ly as f64),
        (gx as f64 + l, ly as f64),
        4.0,
        [0x11, 0x11, 0x11],
    );
    texte(
        &mut img,
        &police,
        14.0,
        "1 case = 5,12 m",
        gx,
        ly + 22.0,
        [0x22, 0x22, 0x22],
    );
    texte(
        &mut img,
        &police,
        12.0,
        "X vers le haut, Y vers la droite",
        gx,
        ly + 44.0,
        [0x66, 0x66, 0x66],
    );

    let mut png = std::io::Cursor::new(vec![]);
    img.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("image du plan : {e}")))?;
    Ok(png.into_inner())
}

fn dedans(pts: &[(f64, f64)], p: (f64, f64)) -> bool {
    let mut d = false;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            d = !d;
        }
    }
    d
}

/// `render_plan` : une image par étage (ou l'étage `floor`). Avec `voir`, les images repartent vers l'IA.
pub async fn outil(st: &AppState, mid: i64, a: &Value) -> Result<Value, AppError> {
    let plan = crate::plan2d::plan(st, mid).await?;
    let ids: Vec<(i64, String)> = plan["floors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| {
            a["floor"]
                .as_i64()
                .is_none_or(|x| f["id"].as_i64() == Some(x))
        })
        .map(|f| {
            (
                f["id"].as_i64().unwrap_or(0),
                f["name"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    if ids.is_empty() {
        return Err(bad("Étage introuvable sur cette map."));
    }
    let mut etages = vec![];
    let mut images = vec![];
    for (id, nom) in ids {
        let png = rendre(&plan, id)?;
        etages.push(json!({ "id": id, "name": nom, "bytes": png.len(), "url": format!("/api/maps/{mid}/plan2d/image/{id}") }));
        if a["voir"].as_bool().unwrap_or(true) {
            use base64::Engine;
            images.push(json!({ "type": "image", "data": base64::engine::general_purpose::STANDARD.encode(&png), "mimeType": "image/png" }));
        }
    }
    let mut r = json!({
        "floors": etages,
        "version": plan["version"],
        "validated": plan["validated"],
        "help": "Montrez ces images à votre humain et corrigez le plan (edit_plan) jusqu'à ce qu'il le valide dans POP Roblox (bouton « Valider le plan ») : blockout_from_plan ne construit qu'un plan validé.",
    });
    if !images.is_empty() {
        r["_images"] = json!(images);
    }
    Ok(r)
}

/// `GET /api/maps/{mid}/plan2d/image/{floor}` : l'image PNG d'un étage, pour la page Plan 2D.
pub async fn route_image(
    State(st): State<AppState>,
    u: AuthUser,
    Path((mid, floor)): Path<(i64, i64)>,
) -> Result<impl IntoResponse, AppError> {
    map_ctx(&st, &u, mid).await?;
    let plan = crate::plan2d::plan(&st, mid).await?;
    let png = rendre(&plan, floor)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        png,
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Plan de 3 zones avec usages, une porte, un escalier, une apparition et un objectif : une image lisible.
    pub fn plan_d_essai() -> Value {
        json!({
            "floors": [{ "id": 1, "name": "Rez-de-chaussée", "z_min": 0, "z_max": 400 }, { "id": 2, "name": "Étage", "z_min": 384, "z_max": 800 }],
            "objects": [
                { "id": 1, "floor_id": 1, "kind": "zone", "name": "Place", "usage": "place", "landmark": false, "x": 1024, "y": 1024, "w": 2048, "h": 2048, "rotation": 0, "points": [] },
                { "id": 2, "floor_id": 1, "kind": "zone", "name": "Galerie", "usage": "interieur", "landmark": false, "x": 1024, "y": 3072, "w": 2048, "h": 2048, "rotation": 0, "points": [] },
                { "id": 3, "floor_id": 1, "kind": "zone", "name": "Escalier", "usage": "escalier", "landmark": false, "x": 256, "y": 3840, "w": 512, "h": 512, "rotation": 0, "points": [] },
                { "id": 4, "floor_id": 1, "kind": "cercle", "name": "Fontaine", "usage": "repere", "landmark": true, "x": 1024, "y": 1024, "w": 600, "h": 600, "rotation": 0, "points": [] },
                { "id": 5, "floor_id": 1, "kind": "mur", "name": "", "usage": "", "landmark": false, "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "points": [[0, 2048], [2048, 2048]] },
                { "id": 6, "floor_id": 1, "kind": "appareil", "name": "", "device": "porte", "usage": "", "x": 1024, "y": 2048, "w": 0, "h": 0, "rotation": 90, "points": [] },
                { "id": 7, "floor_id": 1, "kind": "appareil", "name": "", "device": "apparition", "usage": "", "x": 200, "y": 300, "w": 0, "h": 0, "rotation": 0, "points": [] },
                { "id": 8, "floor_id": 1, "kind": "appareil", "name": "R", "device": "objectif", "usage": "", "x": 1500, "y": 3200, "w": 0, "h": 0, "rotation": 0, "points": [] },
                { "id": 9, "floor_id": 2, "kind": "zone", "name": "Mezzanine", "usage": "point-de-vue", "landmark": false, "x": 1024, "y": 3072, "w": 1024, "h": 2048, "rotation": 0, "points": [] }
            ]
        })
    }

    #[test]
    fn une_image_par_etage() {
        let p = plan_d_essai();
        for f in [1, 2] {
            let png = rendre(&p, f).unwrap();
            let img = image::load_from_memory(&png).unwrap().to_rgba8();
            assert!(img.width() > 600 && img.height() >= 420);
            if let Ok(d) = std::env::var("POP_PLAN_PNG") {
                std::fs::write(format!("{d}/plan_{f}.png"), &png).unwrap();
            }
        }
        // L'objectif est dessiné en dernier, par-dessus la zone : le pixel de son centre est orange.
        let img = image::load_from_memory(&rendre(&p, 1).unwrap())
            .unwrap()
            .to_rgba8();
        let orange = img
            .pixels()
            .filter(|p| p[0] == 0xFF && p[1] == 0x8A && p[2] == 0x00)
            .count();
        assert!(orange > 100, "{orange}");
        assert!(rendre(&p, 9).is_err());
    }
}
