//! « Faire un retour » (#567) : on écrit ce qu'on a remarqué en testant la map, POP retrouve les tâches qui en parlent
//! déjà. Algorithme local (pas d'IA externe) : mots normalisés sans accents, mots vides retirés, pluriels ramenés au
//! singulier, pondération TF-IDF sur le titre (compté deux fois) et la description, similarité cosinus.
//! Ajouter le retour à une tâche, la rouvrir ou en créer une passe par les routes habituelles des tâches.

use crate::{
    access::{map_ctx, Role},
    auth::AuthUser,
    error::{check_len, ApiResult},
    AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Note minimale pour proposer une tâche (similarité cosinus, de 0 à 1).
pub const SEUIL: f64 = 0.12;
/// Nombre de tâches proposées au plus.
pub const MAX: usize = 3;

const MOTS_VIDES: &[&str] = &[
    // français
    "a", "ai", "au", "aux", "avec", "c", "ca", "ce", "ces", "cet", "cette", "d", "dans", "de",
    "des", "du", "elle", "en", "est", "et", "etre", "eu", "il", "ils", "j", "je", "l", "la", "le",
    "les", "leur", "lui", "m", "ma", "mais", "me", "mes", "moi", "mon", "n", "ne", "ni", "nos",
    "notre", "nous", "on", "ou", "par", "pas", "plus", "pour", "qu", "que", "qui", "s", "sa", "se",
    "ses", "si", "son", "sont", "sur", "t", "ta", "te", "tes", "toi", "ton", "tres", "trop", "tu",
    "un", "une", "vos", "votre", "vous", "y", "fait", "faire", "faut", "peu", "bien", "tout",
    "tous", "toute", "toutes", "quand", "comme", "alors", "aussi", "encore", "deja", "ici",
    "la-bas", "quoi", "dont", "ont", "avoir", "va", "vont", "sans", "sous", "entre", "apres",
    "avant", "chez", "cela", "ceci", "etait", // anglais
    "the", "an", "and", "or", "of", "to", "in", "on", "is", "are", "it", "this", "that", "too",
    "for", "with", "be", "not", "no", "at", "by", "as", "was", "so", "very",
];

fn sans_accent(c: char) -> char {
    match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' | 'ì' => 'i',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'ç' => 'c',
        'œ' => 'o',
        c => c,
    }
}

/// Ramène un mot à une racine simple : pluriels (`s`, `x`) et féminin (`e`) retirés (« courtes » → « court »).
fn racine(m: &str) -> String {
    let mut m = m.to_string();
    for fin in ["s", "x"] {
        if m.chars().count() > 3 && m.ends_with(fin) {
            m.pop();
            break;
        }
    }
    if m.chars().count() > 4 && m.ends_with('e') {
        m.pop();
    }
    m
}

/// Mots significatifs d'un texte, normalisés.
pub fn mots(texte: &str) -> Vec<String> {
    let bas: String = texte.to_lowercase().chars().map(sans_accent).collect();
    bas.split(|c: char| !c.is_alphanumeric())
        .filter(|m| m.chars().count() >= 2 && !MOTS_VIDES.contains(m))
        .filter(|m| !m.chars().all(|c| c.is_ascii_digit()))
        .map(racine)
        .collect()
}

/// Une tâche candidate : son titre et sa description.
pub struct Doc<'a> {
    pub titre: &'a str,
    pub description: &'a str,
}

fn compte(d: &Doc) -> HashMap<String, f64> {
    let mut tf: HashMap<String, f64> = HashMap::new();
    for m in mots(d.titre) {
        *tf.entry(m).or_default() += 2.0;
    }
    for m in mots(d.description) {
        *tf.entry(m).or_default() += 1.0;
    }
    tf
}

/// Les tâches les plus proches du retour : (indice dans `docs`, note de 0 à 1), meilleure d'abord, au-dessus du seuil.
pub fn proches(retour: &str, docs: &[Doc]) -> Vec<(usize, f64)> {
    let q = mots(retour);
    if q.is_empty() || docs.is_empty() {
        return vec![];
    }
    let tfs: Vec<HashMap<String, f64>> = docs.iter().map(compte).collect();
    let n = docs.len() as f64;
    let mut df: HashMap<&str, f64> = HashMap::new();
    for tf in &tfs {
        for m in tf.keys() {
            *df.entry(m.as_str()).or_default() += 1.0;
        }
    }
    let idf = |m: &str| ((n + 1.0) / (df.get(m).copied().unwrap_or(0.0) + 1.0)).ln() + 1.0;
    let mut qv: HashMap<&str, f64> = HashMap::new();
    for m in &q {
        *qv.entry(m.as_str()).or_default() += 1.0;
    }
    let qv: HashMap<&str, f64> = qv.into_iter().map(|(m, f)| (m, f * idf(m))).collect();
    let qn = qv.values().map(|v| v * v).sum::<f64>().sqrt();
    let mut notes: Vec<(usize, f64)> = tfs
        .iter()
        .enumerate()
        .filter_map(|(i, tf)| {
            let dv: Vec<(&str, f64)> = tf.iter().map(|(m, f)| (m.as_str(), f * idf(m))).collect();
            let dn = dv.iter().map(|(_, v)| v * v).sum::<f64>().sqrt();
            if dn == 0.0 {
                return None;
            }
            let dot: f64 = dv
                .iter()
                .filter_map(|(m, v)| qv.get(m).map(|q| q * v))
                .sum();
            let s = dot / (qn * dn);
            (s >= SEUIL).then_some((i, s))
        })
        .collect();
    notes.sort_by(|a, b| b.1.total_cmp(&a.1));
    notes.truncate(MAX);
    notes
}

/// Titre proposé pour une nouvelle tâche : la première phrase du retour, avec une majuscule, 80 caractères au plus.
pub fn titre_propose(retour: &str) -> String {
    let t = retour.trim();
    let phrase = t
        .split(['.', '!', '?', '\n'])
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or(t);
    let mut s: String = phrase.chars().take(80).collect();
    if phrase.chars().count() > 80 {
        if let Some(i) = s.rfind(' ') {
            s.truncate(i);
        }
        s.push('…');
    }
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

#[derive(Deserialize)]
pub struct RetourIn {
    pub texte: String,
}

/// `POST /api/maps/{mid}/retours/analyse` : tâches proches du retour et titre proposé. Ne modifie rien.
pub async fn analyse(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
    Json(b): Json<RetourIn>,
) -> ApiResult<Value> {
    let ctx = map_ctx(&st, &u, mid).await?;
    // Même droit que pour commenter une tâche.
    ctx.require(Role::Freelance)?;
    check_len("Retour", &b.texte, 1, 4000)?;
    let rows: Vec<(i64, i64, String, String, String)> = sqlx::query_as(
        "SELECT id, number, title, description, status FROM tasks WHERE map_id = ? ORDER BY number",
    )
    .bind(mid)
    .fetch_all(&st.db)
    .await?;
    let docs: Vec<Doc> = rows
        .iter()
        .map(|r| Doc {
            titre: &r.2,
            description: &r.3,
        })
        .collect();
    let proches: Vec<Value> = proches(&b.texte, &docs)
        .into_iter()
        .map(|(i, s)| {
            let r = &rows[i];
            json!({ "id": r.0, "number": r.1, "title": r.2, "status": r.4, "score": (s * 100.0).round() / 100.0 })
        })
        .collect();
    Ok(Json(json!({
        "proches": proches,
        "titre": titre_propose(&b.texte),
        "peut_creer": ctx.require(Role::Member).is_ok(),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d<'a>(titre: &'a str, description: &'a str) -> Doc<'a> {
        Doc { titre, description }
    }

    #[test]
    fn mots_normalises() {
        assert_eq!(mots("Le SAUT est trop courté !"), vec!["saut", "court"]);
        assert_eq!(mots("Les zones sombres"), vec!["zone", "sombr"]);
        assert!(mots("de la, et le 12 !").is_empty());
    }

    #[test]
    fn la_tache_qui_en_parle_d_abord() {
        let docs = [
            d("Placer les spawns", "Huit points d'apparition"),
            d(
                "Régler la hauteur du saut",
                "Le joueur doit pouvoir monter sur les caisses",
            ),
            d("Éclairage de la zone du boss", ""),
        ];
        let r = proches("le saut est trop court", &docs);
        assert_eq!(r.first().map(|x| x.0), Some(1), "{r:?}");
        let r = proches("La zone du Boss est trop sombre, on ne voit rien", &docs);
        assert_eq!(r.first().map(|x| x.0), Some(2), "{r:?}");
    }

    #[test]
    fn accents_et_pluriels() {
        let docs = [d("Éclairer les arènes", ""), d("Musique du menu", "")];
        let r = proches("l'arene est mal eclairee", &docs);
        assert_eq!(r.first().map(|x| x.0), Some(0), "{r:?}");
    }

    #[test]
    fn rien_sous_le_seuil() {
        let docs = [d("Placer les spawns", ""), d("Musique du menu", "")];
        assert!(proches("le saut est trop court", &docs).is_empty());
        assert!(proches("et le la de", &docs).is_empty());
        assert!(proches("saut", &[]).is_empty());
    }

    #[test]
    fn au_plus_trois() {
        let docs: Vec<Doc> = (0..6).map(|_| d("Saut du joueur", "")).collect();
        assert_eq!(proches("saut", &docs).len(), MAX);
    }

    #[test]
    fn titre_de_la_premiere_phrase() {
        assert_eq!(
            titre_propose("  le saut est trop court. Et aussi la musique"),
            "Le saut est trop court"
        );
        let long = "a ".repeat(60);
        let t = titre_propose(&long);
        assert!(t.chars().count() <= 81 && t.ends_with('…'), "{t}");
    }

    async fn personne(st: &AppState, sid: Option<i64>, email: &str, role: &str) -> AuthUser {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO users (email, name, password_hash) VALUES (?, ?, 'x') RETURNING id",
        )
        .bind(email)
        .bind(email)
        .fetch_one(&st.db)
        .await
        .unwrap();
        if let Some(sid) = sid {
            sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, ?)")
                .bind(sid)
                .bind(id)
                .bind(role)
                .execute(&st.db)
                .await
                .unwrap();
        }
        AuthUser {
            id,
            email: email.into(),
            name: email.into(),
            sid: String::new(),
        }
    }

    /// La route : tâches proches pour un membre, refus pour un invité en lecture et pour quelqu'un hors du studio.
    #[tokio::test]
    async fn route_et_droits() {
        let st = crate::test_state().await;
        let sid: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES ('S') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        let mid: i64 = sqlx::query_scalar(
            "INSERT INTO maps (studio_id, name) VALUES (?, 'GrassCutter') RETURNING id",
        )
        .bind(sid)
        .fetch_one(&st.db)
        .await
        .unwrap();
        for (n, t, s) in [
            (1, "Placer les spawns", "todo"),
            (2, "Régler la hauteur du saut", "done"),
        ] {
            sqlx::query("INSERT INTO tasks (map_id, number, title, status) VALUES (?, ?, ?, ?)")
                .bind(mid)
                .bind(n)
                .bind(t)
                .bind(s)
                .execute(&st.db)
                .await
                .unwrap();
        }
        let membre = personne(&st, Some(sid), "m@a.fr", "member").await;
        let lecteur = personne(&st, Some(sid), "v@a.fr", "viewer").await;
        let freelance = personne(&st, Some(sid), "f@a.fr", "freelance").await;
        let dehors = personne(&st, None, "x@a.fr", "").await;
        let corps = || {
            Json(RetourIn {
                texte: "Le saut est trop court".into(),
            })
        };
        let Json(v) = analyse(State(st.clone()), membre, Path(mid), corps())
            .await
            .unwrap();
        assert_eq!(v["proches"][0]["number"], 2, "{v}");
        assert_eq!(v["proches"][0]["status"], "done");
        assert_eq!(v["proches"].as_array().unwrap().len(), 1);
        assert_eq!(v["titre"], "Le saut est trop court");
        assert_eq!(v["peut_creer"], true);
        let Json(v) = analyse(State(st.clone()), freelance, Path(mid), corps())
            .await
            .unwrap();
        assert_eq!(v["peut_creer"], false);
        assert!(matches!(
            analyse(State(st.clone()), lecteur, Path(mid), corps()).await,
            Err(crate::error::AppError::Forbidden)
        ));
        assert!(analyse(State(st.clone()), dehors, Path(mid), corps())
            .await
            .is_err());
        let vide = personne(&st, Some(sid), "w@a.fr", "member").await;
        assert!(analyse(
            State(st.clone()),
            vide,
            Path(mid),
            Json(RetourIn { texte: "  ".into() })
        )
        .await
        .is_err());
    }
}
