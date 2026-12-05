//! Catalogue des assets de Fortnite (#815) : les props et pièces de construction de la galerie Fortnite qu'une IA peut
//! poser, avec leur taille, leur catégorie d'habillage, leurs drapeaux et ce qu'un envoi en session en a dit. Commun à
//! tous les studios. Graine : les props essayés sur la map Escape (octobre 2026) ; ensuite, les relais l'enrichissent
//! (`catalog_scan`) et le valident (`catalog_validate`). Les IA le lisent par `search_assets`.
use crate::{
    error::{bad, AppError},
    AppState,
};
use serde_json::{json, Value};
use sqlx::SqlitePool;

/// Catégories d'habillage (liste fermée) : celles d'Escape pour les intérieurs, puis celles de l'extérieur.
pub const CATEGORIES: &[(&str, &str)] = &[
    (
        "chaise",
        "chaise de bureau ou de table (va avec une surface)",
    ),
    ("siege", "canapé, banc, fauteuil : s'assoit sans table"),
    ("surface", "table, bureau, comptoir"),
    ("console", "ordinateur, terminal, serveur, caisse"),
    ("sur_surface", "petit objet posé sur une table"),
    (
        "mural",
        "tableau, cadre, horloge, applique : accroché au mur",
    ),
    ("lumiere", "lampe, brasero, lanterne"),
    ("tapis", "tapis, moquette"),
    ("plante", "plante en pot, fougère, buisson d'intérieur"),
    (
        "sol",
        "objet posé au sol : vase, poubelle, panier, réverbère",
    ),
    (
        "exposition",
        "statue, vitrine, squelette, objet d'exposition",
    ),
    ("rangement", "étagère, armoire, caisse, coffre"),
    ("valeur", "pile d'or, palette de billets"),
    (
        "structure",
        "mur, sol, plafond, fenêtre, porte, escalier : pas de l'habillage",
    ),
    ("vegetation_haute", "arbre, haie, grand buisson"),
    ("vegetation_basse", "herbe, fleurs, petit buisson"),
    ("rocher", "rocher, falaise, pierre"),
    ("cloture", "clôture, barrière, muret"),
    (
        "mobilier_urbain",
        "banc public, poubelle de rue, panneau, borne",
    ),
    ("eclairage_exterieur", "réverbère, projecteur"),
    (
        "repere",
        "élément visible de loin : tour, statue géante, monument",
    ),
    ("vehicule", "voiture, camion, bateau"),
    (
        "particules",
        "oiseaux, papillons, feuilles, fumée : visibles en jeu seulement",
    ),
];

pub const FLAGS: &[(&str, &str)] = &[
    ("face_avant", "a un devant, qui regarde +Y à yaw 0 : ne jamais le tourner vers un mur"),
    ("pivot", "ses bornes sont la portée de sa lumière : posez-le par son pivot, sa taille réelle est `body`"),
    ("pose_par_origine", "se pose par son origine, pas par le centre de ses bornes (sinon il se décolle du mur ou du socle)"),
    ("sans_collision", "plante que balles et joueurs traversent (bNoCollision)"),
    ("modulaire", "pièce de construction d'un kit (mur, sol, étage…)"),
];

const STATUTS: &[&str] = &["verifie", "refuse", "inconnu"];

/// Set ou thème d'une classe, lu dans son chemin (même règle que la graine d'Escape).
pub fn set_name(class: &str) -> String {
    let p: Vec<&str> = class.split('/').collect();
    let at = |i: usize| p.get(i).copied().unwrap_or("").to_string();
    if class.contains("/Creative/Sets/") {
        return at(4);
    }
    if let Some(i) = p.iter().position(|s| *s == "Environments") {
        let s = at(i + 1);
        return if s == "Sets" || s == "Props" {
            at(i + 2)
        } else {
            s
        };
    }
    if let Some(i) = p.iter().position(|s| *s == "ActorBlueprints") {
        return at(i + 1);
    }
    p.len().checked_sub(2).map(at).unwrap_or_default()
}

/// Nom court d'une classe : la fin du chemin, sans `_C`.
pub fn short_name(class: &str) -> String {
    let n = class.rsplit('.').next().unwrap_or(class);
    n.strip_suffix("_C").unwrap_or(n).to_string()
}

/// Graine d'Escape (`server/data/catalogue_escape.json`) : ajoutée au démarrage si elle manque, sans écraser ce que
/// les relais ont appris depuis.
pub async fn seed(db: &SqlitePool) -> Result<(), sqlx::Error> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM fortnite_assets WHERE source = 'escape'")
        .fetch_one(db)
        .await?;
    let items: Vec<Value> =
        serde_json::from_str(include_str!("../data/catalogue_escape.json")).unwrap_or_default();
    let mut tx = db.begin().await?;
    // Une pièce validée depuis (par exemple les kits modulaires, #817) passe « verifie » dans une base déjà remplie ;
    // un statut donné par un scan ou une validation de ce serveur n'est pas écrasé, sauf par un refus d'Epic constaté
    // depuis (#818 : un tableau d'Escape refusé à l'envoi).
    for e in items.iter().filter(|e| e["status"] != "inconnu") {
        sqlx::query("UPDATE fortnite_assets SET status = ?, checked_at = ?, updated_at = datetime('now') WHERE class = ? AND source = 'escape' AND status != ? AND (status = 'inconnu' OR ? = 'refuse')")
            .bind(e["status"].as_str().unwrap_or("inconnu"))
            .bind(e["checked_at"].as_str().unwrap_or("2026-10-28"))
            .bind(e["class"].as_str().unwrap_or(""))
            .bind(e["status"].as_str().unwrap_or("inconnu"))
            .bind(e["status"].as_str().unwrap_or("inconnu"))
            .execute(&mut *tx)
            .await?;
    }
    // Catégorie d'habillage (#818, props d'extérieur classés depuis) : celle de la graine pour ses propres lignes,
    // et pour une ligne venue d'un scan qui n'en a pas encore (une catégorie vide de la graine ne s'y applique pas).
    for e in &items {
        let cat = e["category"].as_str().unwrap_or("");
        sqlx::query("UPDATE fortnite_assets SET category = ?, updated_at = datetime('now') WHERE class = ? AND category != ? AND (source = 'escape' OR (category = '' AND ? != ''))")
            .bind(cat)
            .bind(e["class"].as_str().unwrap_or(""))
            .bind(cat)
            .bind(cat)
            .execute(&mut *tx)
            .await?;
    }
    if n as usize >= items.len() {
        return tx.commit().await;
    }
    for e in &items {
        let size = |i: usize| e["size"][i].as_f64();
        let bounds = e["min"]
            .is_array()
            .then(|| json!({ "min": e["min"], "max": e["max"] }).to_string());
        let flags: Vec<&str> = e["flags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f.as_str())
            .collect();
        sqlx::query("INSERT OR IGNORE INTO fortnite_assets (class, name, set_name, category, flags, size_x, size_y, size_z, bounds, body, status, source, checked_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'escape', CASE WHEN ? = 'inconnu' THEN NULL ELSE ? END)")
            .bind(e["class"].as_str().unwrap_or(""))
            .bind(e["name"].as_str().unwrap_or(""))
            .bind(e["set"].as_str().unwrap_or(""))
            .bind(e["category"].as_str().unwrap_or(""))
            .bind(flags.join(","))
            .bind(size(0))
            .bind(size(1))
            .bind(size(2))
            .bind(bounds)
            .bind(e["body"].is_array().then(|| e["body"].to_string()))
            .bind(e["status"].as_str().unwrap_or("inconnu"))
            .bind(e["status"].as_str().unwrap_or("inconnu"))
            .bind(e["checked_at"].as_str().unwrap_or("2026-10-28"))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

type Ligne = (
    String,
    String,
    String,
    String,
    String,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
);

const COLONNES: &str = "class, name, set_name, category, flags, size_x, size_y, size_z, bounds, body, status, checked_at, thumb_key";

fn fiche(l: Ligne, s3: Option<&crate::s3::S3>) -> Value {
    let (class, name, set, category, flags, x, y, z, bounds, body, status, checked, thumb) = l;
    let flags: Vec<&str> = flags.split(',').filter(|f| !f.is_empty()).collect();
    let mut v = json!({
        "class": class, "name": name, "set": set, "category": category, "flags": flags,
        "size": [x, y, z], "status": status,
    });
    if let Some(b) = bounds.and_then(|b| serde_json::from_str::<Value>(&b).ok()) {
        v["bounds"] = b;
    }
    if let Some(b) = body.and_then(|b| serde_json::from_str::<Value>(&b).ok()) {
        v["body"] = b;
    }
    if let Some(c) = checked {
        v["checked_at"] = json!(c);
    }
    if let (Some(k), Some(s3)) = (thumb, s3) {
        v["thumb_url"] = json!(s3.presign("GET", &k, 3600, chrono::Utc::now()));
    }
    v
}

/// `search_assets` : query (mots du nom, du chemin ou du set, tous présents), category, set, max_size (cm, plus grande
/// dimension, ou [x, y, z]), flag, verified_only (oui par défaut), limit (50 par défaut, 200 au plus).
pub async fn search(st: &AppState, a: &Value) -> Result<Value, AppError> {
    let mut sql = format!("SELECT {COLONNES} FROM fortnite_assets WHERE 1 = 1");
    let mut binds: Vec<String> = vec![];
    for mot in a["query"].as_str().unwrap_or("").split_whitespace().take(6) {
        sql += " AND (class LIKE ? ESCAPE '\\' OR set_name LIKE ? ESCAPE '\\')";
        let m = format!(
            "%{}%",
            mot.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        binds.push(m.clone());
        binds.push(m);
    }
    if let Some(c) = a["category"].as_str().filter(|c| !c.is_empty()) {
        if !CATEGORIES.iter().any(|(k, _)| *k == c) {
            return Err(bad(format!(
                "Catégorie inconnue : « {c} ». Catégories : {}.",
                CATEGORIES
                    .iter()
                    .map(|(k, _)| *k)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        sql += " AND category = ?";
        binds.push(c.to_string());
    }
    // Set : le set rangé (`set_name`), ou un dossier du chemin de la classe (#840 : les props Sungold sont rangés sous
    // « Helios », d'après /Game/Environments/Helios/Props/Sungold/…).
    if let Some(s) = a["set"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        // Le nom est échappé : « % » ou « _ » ne servent pas de jokers.
        let e = s
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        sql += " AND (set_name LIKE ? ESCAPE '\\' OR class LIKE ? ESCAPE '\\')";
        binds.push(e.clone());
        binds.push(format!("%/{e}%"));
    }
    if let Some(f) = a["flag"].as_str().filter(|f| !f.is_empty()) {
        if !FLAGS.iter().any(|(k, _)| *k == f) {
            return Err(bad(format!(
                "Drapeau inconnu : « {f} ». Drapeaux : {}.",
                FLAGS.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ")
            )));
        }
        sql += " AND (',' || flags || ',') LIKE ?";
        binds.push(format!("%,{f},%"));
    }
    if a["verified_only"].as_bool() != Some(false) {
        sql += " AND status = 'verifie'";
    }
    let max: Option<[f64; 3]> = match &a["max_size"] {
        Value::Number(n) => n.as_f64().map(|m| [m, m, m]),
        Value::Array(v) if v.len() == 3 => Some([
            v[0].as_f64().unwrap_or(f64::MAX),
            v[1].as_f64().unwrap_or(f64::MAX),
            v[2].as_f64().unwrap_or(f64::MAX),
        ]),
        Value::Null => None,
        _ => return Err(bad("max_size : un nombre en cm, ou [x, y, z].")),
    };
    if max.is_some() {
        // Sans tenir compte de la rotation au sol : x et y peuvent s'échanger.
        sql +=
            " AND size_z <= ? AND ((size_x <= ? AND size_y <= ?) OR (size_x <= ? AND size_y <= ?))";
    }
    let limit = a["limit"].as_i64().unwrap_or(50).clamp(1, 200);
    sql += " ORDER BY status = 'verifie' DESC, category = '' ASC, name LIMIT ?";
    // Requête faite de morceaux fixes : toutes les valeurs passent en paramètres.
    let mut q = sqlx::query_as::<_, Ligne>(sqlx::AssertSqlSafe(sql));
    for b in &binds {
        q = q.bind(b);
    }
    if let Some([x, y, z]) = max {
        q = q.bind(z).bind(x).bind(y).bind(y).bind(x);
    }
    q = q.bind(limit);
    let rows = q.fetch_all(&st.db).await?;
    let s3 = crate::s3::S3::from_env();
    let assets: Vec<Value> = rows.into_iter().map(|l| fiche(l, s3.as_ref())).collect();
    let total: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM fortnite_assets WHERE status = 'verifie'")
            .fetch_one(&st.db)
            .await?;
    let mut out = json!({
        "count": assets.len(),
        "assets": assets,
        "verified_in_catalog": total,
        "help": "class : à passer tel quel à place_device (asset) ou scatter_props (props). size en cm (x, y, z) sans rotation, échelle 1 ; bounds : min et max autour du pivot. Seuls les props « verifie » sont passés à un envoi en session : un prop refusé bloque tout l'envoi.",
    });
    if out["count"] == 0 {
        out["message"] = json!("Aucun asset ne correspond. Essayez un mot plus court ou en anglais (bench, crate, lamp, tree), sans catégorie, ou verified_only: false. Pour enrichir le catalogue : catalog_scan.");
    }
    if a["with_lists"].as_bool() == Some(true) || out["count"] == 0 {
        out["categories"] = json!(CATEGORIES
            .iter()
            .map(|(k, d)| json!({ "id": k, "description": d }))
            .collect::<Vec<_>>());
        out["flags"] = json!(FLAGS
            .iter()
            .map(|(k, d)| json!({ "id": k, "description": d }))
            .collect::<Vec<_>>());
    }
    Ok(out)
}

/// Contrôle des chemins d'assets donnés à un outil qui pose : une classe refusée bloquerait tout l'envoi en session,
/// c'est une erreur ; un mesh brut de `/Game` (sans `_C`) est presque toujours refusé, c'est un avertissement.
pub async fn controler(st: &AppState, paths: &[String]) -> Result<Vec<String>, AppError> {
    let mut avert = vec![];
    for p in paths {
        let p = p.trim();
        let status: Option<String> = sqlx::query_scalar(
            "SELECT status FROM fortnite_assets WHERE class = ? OR class = ? || '_C'",
        )
        .bind(p)
        .bind(p)
        .fetch_optional(&st.db)
        .await?;
        if status.as_deref() == Some("refuse") {
            return Err(bad(format!(
                "« {p} » est refusé par Epic à l'envoi en session (catalogue de POP) : il bloquerait tout l'envoi. Cherchez un autre prop avec search_assets."
            )));
        }
        if p.starts_with("/Game/") && !p.ends_with("_C") && status.is_none() {
            avert.push(format!(
                "« {p} » ressemble à un mesh brut de Fortnite (pas une classe …_C) : Epic les refuse presque tous à l'envoi en session (« Disallowed reference »), ce qui bloque tout l'envoi. Utilisez une classe de prop vérifiée : search_assets."
            ));
        }
    }
    Ok(avert)
}

/// Note une action du catalogue dans le journal UEFN de la map (rien ne reste dans le niveau : pas d'annulation).
async fn journaliser(
    st: &AppState,
    mid: i64,
    uid: i64,
    agent: Option<i64>,
    action: &str,
    args: &Value,
    summary: &str,
    r: &Result<Value, AppError>,
) -> Result<(), AppError> {
    let (status, error) = match r {
        Ok(_) => ("done", None),
        Err(e) => ("failed", Some(format!("{e}"))),
    };
    sqlx::query("INSERT INTO uefn_actions (map_id, user_id, source, action, args, summary, status, error, agent_id) VALUES (?, ?, 'mcp', ?, ?, ?, ?, ?, ?)")
        .bind(mid)
        .bind(uid)
        .bind(action)
        .bind(args.to_string())
        .bind(summary)
        .bind(status)
        .bind(error)
        .bind(agent)
        .execute(&st.db)
        .await?;
    crate::access::notify(st, mid, json!({ "t": "uefn", "what": "journal" }));
    Ok(())
}

fn relais_requis(st: &AppState, mid: i64, uid: i64) -> Result<(), AppError> {
    if st.relays.status(mid, uid) != "connected" {
        return Err(bad("UEFN n’est pas connecté sur votre PC : ouvrez POP Roblox et le projet dans UEFN avec son serveur MCP, puis réessayez. POP n’envoie jamais vos actions sur le PC d’un autre membre."));
    }
    Ok(())
}

/// `catalog_scan` : queries (1 à 10 mots, en anglais comme les noms d'assets), folder (/Game par défaut), limit par mot
/// (1 à 25, 10 par défaut), thumbs (oui par défaut). 40 props au plus par scan.
pub async fn scanner(
    st: &AppState,
    mid: i64,
    uid: i64,
    agent: Option<i64>,
    a: &Value,
) -> Result<Value, AppError> {
    let queries: Vec<String> = a["queries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|q| q.as_str().map(|s| s.trim().to_string()))
        .filter(|q| q.len() >= 3 && q.len() <= 40)
        .collect();
    if queries.is_empty() || queries.len() > 10 {
        return Err(bad(
            "queries : de 1 à 10 mots de 3 lettres ou plus (ex. [\"bench\", \"lamp\"]).",
        ));
    }
    let folder = a["folder"].as_str().unwrap_or("/Game");
    if !(folder.starts_with("/Game") || folder.starts_with("/Fortnite")) || folder.contains("..") {
        return Err(bad("folder : un dossier sous /Game ou /Fortnite."));
    }
    let limit = a["limit"].as_u64().unwrap_or(10).clamp(1, 25);
    let limit = limit.min((40 / queries.len() as u64).max(1));
    relais_requis(st, mid, uid)?;
    let skip: Vec<String> = sqlx::query_scalar("SELECT class FROM fortnite_assets")
        .fetch_all(&st.db)
        .await?;
    // Une vignette par prop trouvé au plus : liens d'envoi signés à l'avance.
    let s3 = crate::s3::S3::from_env().filter(|_| a["thumbs"].as_bool() != Some(false));
    let n = (limit as usize) * queries.len();
    let keys: Vec<String> = (0..if s3.is_some() { n } else { 0 })
        .map(|_| format!("catalogue/{}.png", &crate::auth::random_token()[..24]))
        .collect();
    let thumbs: Vec<String> = keys
        .iter()
        .map(|k| {
            s3.as_ref()
                .unwrap()
                .presign("PUT", k, 1800, chrono::Utc::now())
        })
        .collect();
    let args = json!({ "queries": queries, "folder": folder, "limit": limit, "skip": skip, "thumbs": thumbs });
    let r = crate::uefn::relay_call(st, mid, uid, "catalog_scan", &args, 900).await;
    let resume = format!("Catalogue : scan de {}", queries.join(", "));
    journaliser(
        st,
        mid,
        uid,
        agent,
        "catalog_scan",
        &json!({ "queries": queries, "folder": folder, "limit": limit }),
        &resume,
        &r,
    )
    .await?;
    let r = r?;
    let version = r["version"].as_str().unwrap_or("").to_string();
    let mut ajoutes = vec![];
    for (i, it) in r["items"].as_array().into_iter().flatten().enumerate() {
        let class = it["class"].as_str().unwrap_or("");
        if !class.starts_with('/') || !class.ends_with("_C") {
            continue;
        }
        let v = |k: &str, j: usize| it[k][j].as_f64().unwrap_or(0.0);
        let size = [0, 1, 2].map(|j| ((v("max", j) - v("min", j)) * 10.0).round() / 10.0);
        let thumb = (it["thumb"].as_bool() == Some(true))
            .then(|| keys.get(i).cloned())
            .flatten();
        sqlx::query("INSERT INTO fortnite_assets (class, name, set_name, size_x, size_y, size_z, bounds, uefn_version, query, thumb_key, source) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'scan') ON CONFLICT (class) DO UPDATE SET size_x = excluded.size_x, size_y = excluded.size_y, size_z = excluded.size_z, bounds = excluded.bounds, uefn_version = excluded.uefn_version, thumb_key = COALESCE(excluded.thumb_key, thumb_key), updated_at = datetime('now')")
            .bind(class)
            .bind(short_name(class))
            .bind(set_name(class))
            .bind(size[0])
            .bind(size[1])
            .bind(size[2])
            .bind(json!({ "min": it["min"], "max": it["max"] }).to_string())
            .bind(&version)
            .bind(it["query"].as_str().unwrap_or(""))
            .bind(thumb.clone())
            .execute(&st.db)
            .await?;
        let mut f =
            json!({ "class": class, "set": set_name(class), "size": size, "status": "inconnu" });
        if let (Some(k), Some(s3)) = (thumb, s3.as_ref()) {
            f["thumb_url"] = json!(s3.presign("GET", &k, 3600, chrono::Utc::now()));
        }
        ajoutes.push(f);
    }
    let mut out = json!({
        "added": ajoutes.len(),
        "assets": ajoutes,
        "ignored": r["ignored"],
        "message": "Props ajoutés au catalogue avec le statut « inconnu » : seul un envoi en session dit s'ils sont acceptés. Demandez à votre humain s'il veut lancer catalog_validate (sur un projet de test, une session lancée). Donnez-leur une catégorie en regardant la vignette.",
    });
    if let Some(e) = r["thumb_error"].as_str() {
        out["thumb_error"] = json!(e);
    }
    Ok(out)
}

/// `catalog_validate` : classes (1 à 40) ou, sans classes, les props « inconnu » du catalogue (40 au plus). Exige
/// `human_asked: true` : l'envoi en session touche au projet de l'humain et prend environ 2 minutes.
pub async fn valider(
    st: &AppState,
    mid: i64,
    uid: i64,
    agent: Option<i64>,
    a: &Value,
) -> Result<Value, AppError> {
    if a["human_asked"].as_bool() != Some(true) {
        return Err(bad("catalog_validate fait un envoi en session dans le projet de votre humain (environ 2 minutes) : lancez-le seulement s'il l'a demandé, sur un projet de test avec une session lancée, avec human_asked: true."));
    }
    let mut classes: Vec<String> = a["classes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str().map(|s| s.trim().to_string()))
        .filter(|c| c.starts_with('/') && c.ends_with("_C") && !c.contains('\''))
        .collect();
    if classes.is_empty() {
        classes = sqlx::query_scalar(
            "SELECT class FROM fortnite_assets WHERE status = 'inconnu' ORDER BY id LIMIT 40",
        )
        .fetch_all(&st.db)
        .await?;
    }
    classes.dedup();
    if classes.is_empty() || classes.len() > 40 {
        return Err(bad("classes : de 1 à 40 classes de props (…_C) ; sans classes, POP prend les props « inconnu » du catalogue, et il n'y en a pas."));
    }
    relais_requis(st, mid, uid)?;
    let r = crate::uefn::relay_call(
        st,
        mid,
        uid,
        "catalog_validate",
        &json!({ "classes": classes }),
        600,
    )
    .await;
    let resume = format!(
        "Catalogue : validation de {} props par un envoi en session",
        classes.len()
    );
    journaliser(
        st,
        mid,
        uid,
        agent,
        "catalog_validate",
        &json!({ "classes": classes }),
        &resume,
        &r,
    )
    .await?;
    let r = r?;
    let (mut ok, mut ko, mut pas_poses) = (0, 0, vec![]);
    for it in r["results"].as_array().into_iter().flatten() {
        let class = it["class"].as_str().unwrap_or("");
        let status = match it["allowed"].as_bool() {
            Some(true) => "verifie",
            Some(false) => "refuse",
            None => {
                pas_poses.push(class.to_string());
                continue;
            }
        };
        if status == "verifie" {
            ok += 1;
        } else {
            ko += 1;
        }
        debug_assert!(STATUTS.contains(&status));
        sqlx::query("INSERT INTO fortnite_assets (class, name, set_name, status, checked_at, uefn_version, source) VALUES (?, ?, ?, ?, datetime('now'), ?, 'scan') ON CONFLICT (class) DO UPDATE SET status = excluded.status, checked_at = excluded.checked_at, uefn_version = COALESCE(excluded.uefn_version, uefn_version), updated_at = datetime('now')")
            .bind(class)
            .bind(short_name(class))
            .bind(set_name(class))
            .bind(status)
            .bind(r["version"].as_str())
            .execute(&st.db)
            .await?;
    }
    Ok(json!({
        "verified": ok,
        "refused": ko,
        "not_placeable": pas_poses,
        "refused_refs": r["refused_refs"],
        "push_ok": r["push_ok"],
        "dialog_closed": r["dialog_closed"],
        "results": r["results"],
        "message": format!("{ok} props acceptés, {ko} refusés à l'envoi en session ; le catalogue est à jour. Les props d'essai ont été retirés du niveau."),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_et_noms() {
        assert_eq!(
            set_name("/Game/Creative/Sets/ArtDeco_Bank/Props/CP_A.CP_A_C"),
            "ArtDeco_Bank"
        );
        assert_eq!(
            set_name("/Game/Environments/Helios/Props/Outdoor/X/Blueprints/BP_B.BP_B_C"),
            "Helios"
        );
        assert_eq!(
            set_name("/Game/Environments/Sets/BlackMonday/Meshes/S.S"),
            "BlackMonday"
        );
        assert_eq!(
            set_name("/Game/Building/ActorBlueprints/Prop/Car_KCar.Car_KCar_C"),
            "Prop"
        );
        assert_eq!(short_name("/Game/A/B/CP_Bench.CP_Bench_C"), "CP_Bench");
    }

    #[tokio::test]
    async fn graine_recherche_et_controle() {
        let st = crate::test_state().await;
        seed(&st.db).await.unwrap();
        seed(&st.db).await.unwrap();
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM fortnite_assets")
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert!(n > 300, "graine d'Escape : {n}");
        // #840 : le set est aussi cherché dans le chemin (Sungold est rangé sous « Helios »).
        let r = search(&st, &json!({ "set": "Sungold", "limit": 200 }))
            .await
            .unwrap();
        let sungold = r["assets"].as_array().unwrap();
        assert!(sungold.len() > 20, "{}", sungold.len());
        assert!(sungold
            .iter()
            .all(|x| x["class"].as_str().unwrap().contains("/Sungold")
                || x["class"].as_str().unwrap().contains("/SunGold")));
        let r = search(&st, &json!({ "set": "ArtDeco_Bank", "limit": 200 }))
            .await
            .unwrap();
        assert!(r["assets"].as_array().unwrap().len() > 10);
        let r = search(&st, &json!({ "set": "%", "limit": 200 }))
            .await
            .unwrap();
        assert!(
            r["assets"].as_array().unwrap().is_empty(),
            "un % n'est pas un joker"
        );
        // Critère 1 : des bancs vérifiés, avec leur taille et leur catégorie.
        let r = search(&st, &json!({ "query": "bench" })).await.unwrap();
        let bancs = r["assets"].as_array().unwrap();
        assert!(!bancs.is_empty());
        assert!(bancs
            .iter()
            .all(|b| b["status"] == "verifie" && b["size"][0].is_number()));
        assert!(bancs.iter().any(|b| b["category"] == "siege"));
        // Taille maximale et catégorie.
        let r = search(&st, &json!({ "category": "plante", "max_size": 200 }))
            .await
            .unwrap();
        assert!(r["assets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["size"][2].as_f64().unwrap() <= 200.0));
        assert!(search(&st, &json!({ "category": "inconnue" }))
            .await
            .is_err());
        // Un « _ » du mot cherché n'est pas un joker SQL.
        let r = search(&st, &json!({ "query": "Gold_Bar" })).await.unwrap();
        assert!(r["assets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["class"].as_str().unwrap().contains("Gold_Bar")));
        // Critère 4 : classe refusée → erreur ; mesh brut de /Game → avertissement.
        let refuse: String =
            sqlx::query_scalar("SELECT class FROM fortnite_assets WHERE status = 'refuse' LIMIT 1")
                .fetch_one(&st.db)
                .await
                .unwrap();
        let e = controler(&st, &[refuse]).await.unwrap_err();
        assert!(format!("{e}").contains("search_assets"));
        let w = controler(
            &st,
            &["/Game/Environments/Sets/BlackMonday/Meshes/S_BM_Neon_Disco.S_BM_Neon_Disco".into()],
        )
        .await
        .unwrap();
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("search_assets"));
        let ok = controler(
            &st,
            &[
                "/Engine/BasicShapes/Cube.Cube".into(),
                "/424e/POP/Arbre.Arbre".into(),
            ],
        )
        .await
        .unwrap();
        assert!(ok.is_empty());
    }
}
