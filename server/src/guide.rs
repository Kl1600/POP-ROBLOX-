//! Léo (anciennement Popy) : guide virtuel du jour. Pas d'IA : des règles simples appliquées aux tâches,
//! aux dépendances et aux objectifs pour résumer la journée, signaler les retards et proposer quoi faire.
use crate::{access::map_ctx, auth::AuthUser, error::ApiResult, AppState};
use axum::{
    extract::{Path, Query, State},
    Json,
};

/// Texte en français ou en anglais (`?lang=en`), avec les mêmes arguments.
macro_rules! tf {
    ($en:expr, $fr:literal, $e:literal $(, $a:expr)* $(,)?) => { if $en { format!($e $(, $a)*) } else { format!($fr $(, $a)*) } };
}
fn ls(en: bool, fr: &str, e: &str) -> String {
    if en {
        e.to_string()
    } else {
        fr.to_string()
    }
}

#[derive(serde::Deserialize, Default)]
pub struct LangQ {
    lang: Option<String>,
}
fn is_en(l: &Option<String>) -> bool {
    l.as_deref().map(|x| x.starts_with("en")).unwrap_or(false)
}
use chrono::{Datelike, NaiveDate, Timelike};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(sqlx::FromRow, Clone)]
struct T {
    id: i64,
    number: i64,
    title: String,
    tag: String,
    status: String,
    assignee_id: Option<i64>,
    assignee: Option<String>,
    planned_day: Option<String>,
    since: Option<String>,
    // `default` : `ask` ne lit pas ces colonnes.
    #[sqlx(default)]
    origin: Option<String>,
    #[sqlx(default)]
    lot: String,
}

fn day(s: &Option<String>) -> Option<NaiveDate> {
    s.as_deref()
        .and_then(|d| NaiveDate::parse_from_str(&d[..d.len().min(10)], "%Y-%m-%d").ok())
}
fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n > 1 { many } else { one })
}
fn jours(en: bool, n: i64) -> String {
    if en {
        plural(n, "day", "days")
    } else {
        plural(n, "jour", "jours")
    }
}
fn taches(en: bool, n: i64) -> String {
    if en {
        plural(n, "task", "tasks")
    } else {
        plural(n, "tâche", "tâches")
    }
}
fn s_fr(en: bool, n: i64) -> &'static str {
    if !en && n > 1 {
        "s"
    } else {
        ""
    }
}
fn first_name(n: &str) -> String {
    n.split_whitespace().next().unwrap_or(n).to_string()
}
fn fr_day(en: bool, d: NaiveDate) -> String {
    const M: [&str; 12] = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    const E: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{} {}",
        d.day(),
        if en { E } else { M }[d.month0() as usize]
    )
}

pub async fn guide(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
    Query(lq): Query<LangQ>,
) -> ApiResult<Value> {
    let en = is_en(&lq.lang);
    let ctx = map_ctx(&st, &u, mid).await?;
    let me = ctx.user.id;
    let now = chrono::Utc::now().with_timezone(&chrono_tz::Europe::Paris);
    let today = now.date_naive();

    let tasks: Vec<T> = sqlx::query_as(
        "SELECT t.id, t.number, t.title, t.tag, t.status, t.assignee_id, u.name AS assignee, t.planned_day,
                (SELECT MAX(e.at) FROM task_events e WHERE e.task_id = t.id) AS since, t.origin, t.lot
         FROM tasks t LEFT JOIN users u ON u.id = t.assignee_id WHERE t.map_id = ? AND t.status != 'done'",
    ).bind(mid).fetch_all(&st.db).await?;
    let deps: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT d.task_id, d.depends_on, o.status FROM task_deps d JOIN tasks o ON o.id = d.depends_on JOIN tasks t ON t.id = d.task_id WHERE t.map_id = ?",
    ).bind(mid).fetch_all(&st.db).await?;
    let (done_yesterday_me, done_yesterday, done_today_me, done_14): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(date(done_at) = date('now', '-1 day') AND assignee_id = ?), 0), COALESCE(SUM(date(done_at) = date('now', '-1 day')), 0),
                COALESCE(SUM(date(done_at) = date('now') AND assignee_id = ?), 0), COALESCE(SUM(done_at >= datetime('now', '-14 days')), 0)
         FROM tasks WHERE map_id = ? AND status = 'done'",
    ).bind(me).bind(me).bind(mid).fetch_one(&st.db).await?;
    let milestone: Option<(String, String)> = sqlx::query_as("SELECT title, date FROM milestones WHERE map_id = ? AND date >= date('now') ORDER BY date LIMIT 1").bind(mid).fetch_optional(&st.db).await?;

    // Dépendances : ce qui attend quoi, et combien de tâches chaque tâche débloque.
    let mut waiting: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut unlocks: HashMap<i64, i64> = HashMap::new();
    let num: HashMap<i64, i64> = tasks.iter().map(|t| (t.id, t.number)).collect();
    for (tid, on, s) in &deps {
        if s != "done" {
            waiting
                .entry(*tid)
                .or_default()
                .push(*num.get(on).unwrap_or(on));
            *unlocks.entry(*on).or_default() += 1;
        }
    }

    let mine = |t: &&T| t.assignee_id == Some(me);
    let my_today: Vec<&T> = tasks
        .iter()
        .filter(mine)
        .filter(|t| day(&t.planned_day) == Some(today))
        .collect();
    let my_late: Vec<&T> = tasks
        .iter()
        .filter(mine)
        .filter(|t| day(&t.planned_day).map(|d| d < today).unwrap_or(false))
        .collect();
    let my_doing: Vec<&T> = tasks
        .iter()
        .filter(mine)
        .filter(|t| t.status == "doing")
        .collect();
    let team_late: Vec<&T> = tasks
        .iter()
        .filter(|t| day(&t.planned_day).map(|d| d < today).unwrap_or(false))
        .collect();
    let blocked: Vec<&T> = tasks.iter().filter(|t| t.status == "blocked").collect();
    let unassigned = tasks
        .iter()
        .filter(|t| t.assignee_id.is_none() && t.status == "todo")
        .count() as i64;
    let stale_days = |t: &T| day(&t.since).map(|d| (today - d).num_days()).unwrap_or(0);

    // ---------- Résumé ----------
    let mut points: Vec<Value> = vec![];
    let mut say = |tone: &str, text: String| points.push(json!({ "tone": tone, "text": text }));
    if !my_late.is_empty() {
        let oldest = my_late
            .iter()
            .filter_map(|t| day(&t.planned_day))
            .min()
            .unwrap_or(today);
        say(
            "bad",
            tf!(
                en,
                "Vous avez {} en retard (la plus ancienne était prévue le {}).",
                "You have {} late (the oldest was due on {}).",
                taches(en, my_late.len() as i64),
                fr_day(en, oldest)
            ),
        );
    }
    match my_today.len() {
        0 if my_late.is_empty() => say(
            "info",
            ls(
                en,
                "Rien n’est prévu pour vous aujourd’hui : piochez dans les suggestions ci-dessous.",
                "Nothing is planned for you today: pick from the suggestions below.",
            ),
        ),
        0 => {}
        n => say(
            "info",
            tf!(
                en,
                "{} prévue{} pour vous aujourd’hui, soit environ {} de travail.",
                "{}{} planned for you today, about {} of work.",
                taches(en, n as i64),
                s_fr(en, n as i64),
                if en {
                    if n == 1 {
                        "1 hour".into()
                    } else {
                        format!("{n} hours")
                    }
                } else if n == 1 {
                    "1 heure".into()
                } else {
                    format!("{n} heures")
                }
            ),
        ),
    }
    for t in my_doing.iter().filter(|t| stale_days(t) >= 2) {
        say("warn", tf!(en, "#{} « {} » est en cours depuis {}. Terminez-la, ou passez-la en bloquée si quelque chose coince.", "#{} “{}” has been in progress for {}. Finish it, or mark it blocked if something is stuck.", t.number, t.title, jours(en, stale_days(t))));
    }
    if done_today_me > 0 {
        say(
            "good",
            tf!(
                en,
                "Déjà {} terminée{} aujourd’hui, bravo.",
                "Already {}{} done today, well done.",
                taches(en, done_today_me),
                s_fr(en, done_today_me)
            ),
        )
    } else if done_yesterday_me > 0 {
        say(
            "good",
            tf!(
                en,
                "Hier, vous avez terminé {} (l’équipe : {}).",
                "Yesterday you finished {} (team: {}).",
                taches(en, done_yesterday_me),
                done_yesterday
            ),
        )
    } else if done_yesterday > 0 {
        say(
            "good",
            tf!(
                en,
                "Hier, l’équipe a terminé {}.",
                "Yesterday the team finished {}.",
                taches(en, done_yesterday)
            ),
        )
    }
    if let Some(b) = blocked.iter().min_by_key(|t| t.since.clone()) {
        say(
            "warn",
            tf!(
                en,
                "{} bloquée{} dans l’équipe, dont #{} depuis {}{}.",
                "{}{} blocked in the team, including #{} for {}{}.",
                taches(en, blocked.len() as i64),
                s_fr(en, blocked.len() as i64),
                b.number,
                jours(en, stale_days(b).max(0)),
                b.assignee
                    .as_deref()
                    .map(|a| format!(" ({})", first_name(a)))
                    .unwrap_or_default()
            ),
        );
    }
    let others_late = team_late.len() - my_late.len();
    if others_late > 0 {
        say(
            "warn",
            tf!(
                en,
                "L’équipe a {} en retard en plus des vôtres.",
                "The team has {} late on top of yours.",
                if en {
                    plural(others_late as i64, "other task", "other tasks")
                } else {
                    plural(others_late as i64, "autre tâche", "autres tâches")
                }
            ),
        )
    }
    // Objectif : au rythme des 14 derniers jours, est-ce qu'on y arrive ?
    let mut pace = Value::Null;
    if let Some((title, date)) = &milestone {
        if let Some(md) = day(&Some(date.clone())) {
            let left = (md - today).num_days().max(0);
            let remaining = tasks
                .iter()
                .filter(|t| day(&t.planned_day).map(|d| d <= md).unwrap_or(false))
                .count() as i64;
            let per_day = done_14 as f64 / 14.0;
            let need = if per_day > 0.0 {
                (remaining as f64 / per_day).ceil() as i64
            } else if remaining > 0 {
                i64::MAX
            } else {
                0
            };
            let (tone, text) = if remaining == 0 {
                (
                    "good",
                    tf!(
                        en,
                        "Objectif « {title} » dans {} : aucune tâche restante prévue avant.",
                        "Milestone “{title}” in {}: no tasks left planned before it.",
                        jours(en, left)
                    ),
                )
            } else if need == i64::MAX {
                ("warn", tf!(en, "Objectif « {title} » dans {} avec {} à finir avant, et aucune tâche finie ces 14 derniers jours.", "Milestone “{title}” in {} with {} to finish before it, and no tasks finished in the last 14 days.", jours(en, left), taches(en, remaining)))
            } else if need <= left {
                (
                    "good",
                    if en {
                        format!("Milestone “{title}” in {}: {} to finish. At the current pace ({:.1} per day), you’re on track.", jours(en, left), taches(en, remaining), per_day)
                    } else {
                        format!("Objectif « {title} » dans {} : {} à finir. Au rythme actuel ({:.1} par jour), c’est dans les temps.", jours(en, left), taches(en, remaining), per_day).replace('.', ",")
                    },
                )
            } else {
                ("bad", tf!(en, "Objectif « {title} » dans {} : {} à finir, il faudrait environ {} au rythme actuel. Retard prévu : {}.", "Milestone “{title}” in {}: {} to finish, about {} needed at the current pace. Expected delay: {}.", jours(en, left), taches(en, remaining), jours(en, need), jours(en, need - left)))
            };
            say(tone, text);
            pace = json!({ "title": title, "date": date, "days_left": left, "remaining": remaining, "per_day": (per_day * 10.0).round() / 10.0, "on_track": remaining == 0 || (need != i64::MAX && need <= left) });
        }
    }
    if unassigned > 0 {
        say(
            "info",
            if en {
                format!(
                    "{} up for grabs: nobody has taken them yet.",
                    plural(unassigned, "task to do is", "tasks to do are")
                )
            } else {
                format!(
                    "{} à prendre : personne ne s’en occupe encore.",
                    plural(unassigned, "tâche à faire est", "tâches à faire sont")
                )
            },
        )
    }

    // ---------- Suggestions ----------
    let md = milestone.as_ref().and_then(|m| day(&Some(m.1.clone())));
    let cl = Classement::new(&tasks, &deps, today, md, en);
    let mut cands: Vec<(i64, Value)> = vec![];
    for t in &tasks {
        if !prenable(t, me, waiting.contains_key(&t.id)) {
            continue;
        }
        let (score, why) = cl.noter(t, Some(me));
        cands.push((score, json!({
            "id": t.id, "number": t.number, "title": t.title, "tag": t.tag, "status": t.status, "mine": t.assignee_id == Some(me),
            "planned_day": t.planned_day, "why": why, "action": if t.status == "doing" { "continue" } else { "take" },
        })));
    }
    // Tri stable : à score égal, l'ordre des numéros.
    cands.sort_by(|a, b| b.0.cmp(&a.0));
    let suggestions: Vec<Value> = cands.into_iter().take(5).map(|c| c.1).collect();
    // #735 : une tâche de test ou de publication « en retard » alors que le level design n'est pas fini : sa date
    // vient sans doute d'un ancien planning.
    let vieilles: Vec<&T> = tasks
        .iter()
        .filter(|t| day(&t.planned_day).map(|d| d < today).unwrap_or(false))
        .filter(|t| !cl.finition_avant(t).is_empty())
        .collect();
    if !vieilles.is_empty() {
        let n: Vec<i64> = vieilles.iter().map(|t| t.number).collect();
        points.push(json!({ "tone": "warn", "text": phrase_vieilles(en, &n) }));
    }

    let hour = now.hour();
    let hello = if en {
        if hour < 5 || hour >= 18 {
            "Good evening"
        } else {
            "Hi"
        }
    } else if hour < 5 || hour >= 18 {
        "Bonsoir"
    } else {
        "Bonjour"
    };
    let name = first_name(&ctx.user.name);
    let headline = if !my_late.is_empty() {
        tf!(
            en,
            "{hello} {name}, on rattrape le retard ?",
            "{hello} {name}, shall we catch up?"
        )
    } else if let Some(s) = suggestions.first() {
        tf!(
            en,
            "{hello} {name}, je vous propose de commencer par #{}.",
            "{hello} {name}, I suggest starting with #{}.",
            s["number"]
        )
    } else if tasks.is_empty() {
        tf!(
            en,
            "{hello} {name}, toutes les tâches sont faites. Ajoutez-en pour la suite !",
            "{hello} {name}, all tasks are done. Add some for what’s next!"
        )
    } else {
        tf!(
            en,
            "{hello} {name}, rien d’urgent pour vous.",
            "{hello} {name}, nothing urgent for you."
        )
    };
    Ok(Json(json!({
        "name": "Léo", "headline": headline, "points": points, "suggestions": suggestions, "pace": pace,
        "counts": { "today": my_today.len(), "late": my_late.len(), "doing": my_doing.len(), "blocked": blocked.len(), "team_late": team_late.len() },
    })))
}

// ---------- Ordre des tâches (#735) ----------

/// Un retour (bug, régression, test raté) : passe avant la finition (#731).
const RETOUR: i64 = 70;
/// Par tâche ouverte qui attend celle-ci, même indirectement (chemin critique). Deux tâches débloquées pèsent
/// plus que le plus gros retard.
const PAR_TACHE_DEBLOQUEE: i64 = 25;
/// Au plus 12 tâches comptées : une très longue chaîne ne doit pas tout écraser.
const CASCADE_MAX: usize = 12;
/// Une tâche de test ou de publication alors que le level design ou le code de la map ne sont pas finis.
const FINITION_AVANT: i64 = 100;

/// Points d'un retard : plafonnés à 45, sous un retour (70) et sous une chaîne de 2 tâches (50), mais toujours
/// au-dessus d'une tâche sans date ni dépendance (0). Une date dépassée vient souvent d'un ancien planning.
fn points_retard(jours: i64) -> i64 {
    30 + jours.clamp(1, 5) * 3
}

fn nums(v: &[i64], max: usize) -> String {
    let mut s = v
        .iter()
        .take(max)
        .map(|n| format!("#{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    if v.len() > max {
        s.push_str(", …")
    }
    s
}

/// Ce qui classe les tâches prenables d'une map, sans requête (testé seul). Ordre des phases :
/// conception → level design (`carte`) et code → test → publication.
struct Classement<'a> {
    tasks: &'a [T],
    /// id → numéros des tâches ouvertes qui l'attendent, même indirectement.
    cascade: HashMap<i64, Vec<i64>>,
    today: NaiveDate,
    md: Option<NaiveDate>,
    en: bool,
}

impl<'a> Classement<'a> {
    /// `deps` : (tâche, dépendance, statut de la dépendance), comme dans `guide`.
    fn new(
        tasks: &'a [T],
        deps: &[(i64, i64, String)],
        today: NaiveDate,
        md: Option<NaiveDate>,
        en: bool,
    ) -> Self {
        let ouvertes: HashMap<i64, i64> = tasks
            .iter()
            .filter(|t| t.status != "done")
            .map(|t| (t.id, t.number))
            .collect();
        let mut attendue_par: HashMap<i64, Vec<i64>> = HashMap::new();
        for (tid, on, s) in deps {
            if s != "done" && ouvertes.contains_key(tid) {
                attendue_par.entry(*on).or_default().push(*tid);
            }
        }
        let mut cascade = HashMap::new();
        for t in tasks {
            // Parcours en largeur ; `vu` empêche de boucler sur des dépendances en cycle.
            let mut vu = std::collections::HashSet::from([t.id]);
            let mut file = std::collections::VecDeque::from([t.id]);
            let mut out = vec![];
            while let Some(id) = file.pop_front() {
                for n in attendue_par.get(&id).into_iter().flatten() {
                    if vu.insert(*n) {
                        out.push(ouvertes[n]);
                        file.push_back(*n);
                    }
                }
            }
            out.sort();
            cascade.insert(t.id, out);
        }
        Self {
            tasks,
            cascade,
            today,
            md,
            en,
        }
    }

    /// Tâche de fin de projet : test ou publication (et pas un retour à traiter).
    fn finale(t: &T) -> bool {
        let titre = t.title.trim_start().to_lowercase();
        let lot = t.lot.to_lowercase();
        !crate::ordre::est_retour(&t.title, t.origin.as_deref())
            && (t.tag == "test"
                || titre.starts_with("publication")
                || titre.starts_with("publish")
                || lot.contains("publication"))
    }

    /// Pour une tâche de test ou de publication : les tâches de level design et de code encore ouvertes, sauf
    /// celles qui l'attendent elle-même. Vide pour les autres tâches.
    fn finition_avant(&self, t: &T) -> Vec<i64> {
        if t.status == "done" || !Self::finale(t) {
            return vec![];
        }
        let apres = self.cascade.get(&t.id).cloned().unwrap_or_default();
        let mut v: Vec<i64> = self
            .tasks
            .iter()
            .filter(|o| o.id != t.id && o.status != "done")
            .filter(|o| o.tag == "carte" || o.tag == "code")
            .filter(|o| !Self::finale(o) && !apres.contains(&o.number))
            .map(|o| o.number)
            .collect();
        v.sort();
        v
    }

    /// Score et raisons, de celle qui pèse le plus à celle qui pèse le moins. `me` : la personne qui demande.
    fn noter(&self, t: &T, me: Option<i64>) -> (i64, Vec<String>) {
        let en = self.en;
        // Points sans raison affichée (date lointaine, tâche à soi).
        let mut bonus = 0;
        let mut why: Vec<(i64, String)> = vec![];
        let mut add = |p: i64, w: String| why.push((p, w));
        if t.status == "doing" {
            add(
                100,
                ls(
                    en,
                    "déjà commencée : finissez-la d’abord",
                    "already started: finish it first",
                ),
            )
        }
        if let Some(d) = day(&t.planned_day) {
            if d < self.today {
                let j = (self.today - d).num_days();
                add(
                    points_retard(j),
                    tf!(en, "en retard de {}", "{} late", jours(en, j)),
                )
            } else if d == self.today {
                add(45, ls(en, "prévue aujourd’hui", "due today"))
            } else if d == self.today.succ_opt().unwrap_or(self.today) {
                add(20, ls(en, "prévue demain", "due tomorrow"))
            } else {
                bonus -= (d - self.today).num_days().min(15)
            }
            if let Some(m) = self.md {
                if d <= m && d >= self.today {
                    add(
                        15,
                        ls(
                            en,
                            "compte pour le prochain objectif",
                            "counts for the next milestone",
                        ),
                    )
                }
            }
        }
        let apres = self.cascade.get(&t.id).cloned().unwrap_or_default();
        if !apres.is_empty() {
            let n = apres.len().min(CASCADE_MAX) as i64;
            add(
                PAR_TACHE_DEBLOQUEE * n,
                if apres.len() == 1 {
                    tf!(en, "débloque {}", "unblocks {}", nums(&apres, 1))
                } else {
                    tf!(
                        en,
                        "débloque {} en cascade ({})",
                        "unblocks {} down the chain ({})",
                        taches(en, apres.len() as i64),
                        nums(&apres, 4)
                    )
                },
            )
        }
        // #731 : un retour (bug, régression, test raté) passe avant la finition.
        if crate::ordre::est_retour(&t.title, t.origin.as_deref()) {
            add(
                RETOUR,
                ls(
                    en,
                    "retour à traiter avant la finition",
                    "feedback to handle before polishing",
                ),
            )
        }
        let avant = self.finition_avant(t);
        if !avant.is_empty() {
            add(
                -FINITION_AVANT,
                tf!(
                    en,
                    "à faire après le level design et le code : {} {} ({})",
                    "due after the level design and code: {} {} ({})",
                    taches(en, avant.len() as i64),
                    match (en, avant.len()) {
                        (true, _) => "left",
                        (false, 1) => "reste",
                        _ => "restent",
                    },
                    nums(&avant, 4)
                ),
            )
        }
        if me.is_some() && t.assignee_id == me {
            bonus += 10
        } else if t.assignee_id.is_none() {
            add(0, ls(en, "personne ne l’a prise", "nobody has taken it"))
        }
        let score = bonus + why.iter().map(|w| w.0).sum::<i64>();
        // Tri stable : à poids égal, l'ordre d'ajout.
        why.sort_by_key(|w| std::cmp::Reverse(w.0.abs()));
        let mut why: Vec<String> = why.into_iter().map(|w| w.1).collect();
        if why.is_empty() {
            why.push(ls(en, "prête à démarrer", "ready to start"))
        }
        (score, why)
    }
}

/// #750 : tâches « en retard » dont la date vient sans doute d'un ancien planning, au singulier ou au pluriel.
fn phrase_vieilles(en: bool, n: &[i64]) -> String {
    let l = nums(n, 3);
    match (en, n.len() > 1) {
        (false, false) => format!("{l} : en retard, mais à faire après le level design et le code encore ouverts. Sa date vient sans doute d’un ancien planning : replanifiez-la."),
        (false, true) => format!("{l} : en retard, mais à faire après le level design et le code encore ouverts. Leurs dates viennent sans doute d’un ancien planning : replanifiez-les."),
        (true, false) => format!("{l}: late, but due after the level design and code still open. Its date probably comes from an old plan: reschedule it."),
        (true, true) => format!("{l}: late, but due after the level design and code still open. Their dates probably come from an old plan: reschedule them."),
    }
}

/// Peut être proposée à `me` : libre ou à lui, pas bloquée, pas commencée par un autre, n'attend rien.
fn prenable(t: &T, me: i64, attend: bool) -> bool {
    let libre = t.assignee_id.is_none() || t.assignee_id == Some(me);
    libre && t.status != "blocked" && !(t.status == "doing" && t.assignee_id != Some(me)) && !attend
}

/// Score de chaque tâche ouverte de la map (numéro → score), comme dans les suggestions de Léo mais sans tenir
/// compte de qui demande. Sert à ranger les tâches attribuées à un agent (`next_task`).
pub async fn rangs(st: &AppState, mid: i64) -> Result<HashMap<i64, i64>, crate::error::AppError> {
    let today = chrono::Utc::now()
        .with_timezone(&chrono_tz::Europe::Paris)
        .date_naive();
    let tasks: Vec<T> = sqlx::query_as(
        "SELECT t.id, t.number, t.title, t.tag, t.status, t.assignee_id, NULL AS assignee, t.planned_day, NULL AS since, t.origin, t.lot
         FROM tasks t WHERE t.map_id = ? AND t.status != 'done'",
    )
    .bind(mid)
    .fetch_all(&st.db)
    .await?;
    let deps: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT d.task_id, d.depends_on, o.status FROM task_deps d JOIN tasks o ON o.id = d.depends_on JOIN tasks t ON t.id = d.task_id WHERE t.map_id = ?",
    )
    .bind(mid)
    .fetch_all(&st.db)
    .await?;
    let md: Option<String> = sqlx::query_scalar(
        "SELECT date FROM milestones WHERE map_id = ? AND date >= date('now') ORDER BY date LIMIT 1",
    )
    .bind(mid)
    .fetch_optional(&st.db)
    .await?;
    let cl = Classement::new(&tasks, &deps, today, day(&md), false);
    Ok(tasks
        .iter()
        .map(|t| (t.number, cl.noter(t, None).0))
        .collect())
}

// ---------- Questions sur les données de la map ----------

#[derive(serde::Deserialize)]
pub struct AskQ {
    q: String,
    lang: Option<String>,
}

fn status_fr(en: bool, s: &str) -> &'static str {
    if en {
        return match s {
            "todo" => "to do",
            "doing" => "in progress",
            "blocked" => "blocked",
            "done" => "done",
            _ => "?",
        };
    }
    match s {
        "todo" => "à faire",
        "doing" => "en cours",
        "blocked" => "bloquée",
        "done" => "faite",
        _ => "?",
    }
}

/// Répond avec les vraies données de la map (retards, personnes, tâche n°, objectif, chiffres de la semaine…).
/// Renvoie `{ "answer": null }` quand la question ne porte pas sur les données : l'interface utilise alors le guide de POP.
pub async fn ask(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
    axum::extract::Query(q): axum::extract::Query<AskQ>,
) -> ApiResult<Value> {
    let en = is_en(&q.lang);
    let ctx = map_ctx(&st, &u, mid).await?;
    let raw = q.q.chars().take(300).collect::<String>();
    let f = crate::account::fold_str(&raw);
    let has = |ws: &[&str]| ws.iter().any(|w| f.contains(w));
    let today = chrono::Utc::now()
        .with_timezone(&chrono_tz::Europe::Paris)
        .date_naive();
    let line = |t: &T| {
        format!(
            "#{} {} · {}{}{}",
            t.number,
            t.title,
            status_fr(en, &t.status),
            t.assignee
                .as_deref()
                .map(|a| format!(" · {}", first_name(a)))
                .unwrap_or_default(),
            day(&t.planned_day)
                .map(|d| if d < today && t.status != "done" {
                    tf!(
                        en,
                        " · en retard depuis le {}",
                        " · late since {}",
                        fr_day(en, d)
                    )
                } else {
                    tf!(en, " · prévue le {}", " · due {}", fr_day(en, d))
                })
                .unwrap_or_default()
        )
    };
    let item = |t: &T| json!({ "label": line(t), "link": format!("/taches?t={}", t.id) });
    let all: Vec<T> = sqlx::query_as(
        "SELECT t.id, t.number, t.title, t.tag, t.status, t.assignee_id, u.name AS assignee, t.planned_day, (SELECT MAX(e.at) FROM task_events e WHERE e.task_id = t.id) AS since
         FROM tasks t LEFT JOIN users u ON u.id = t.assignee_id WHERE t.map_id = ? ORDER BY t.number",
    ).bind(mid).fetch_all(&st.db).await?;
    let open: Vec<&T> = all.iter().filter(|t| t.status != "done").collect();
    let reply =
        |text: String, items: Vec<Value>| Ok(Json(json!({ "answer": text, "items": items })));

    // 1. Une tâche précise : « #12 », « tâche 12 ».
    let num_re =
        regex::Regex::new(r"(?:#|\b(?:tache|task)\s*(?:n|numero|no|number)?\s*)(\d{1,5})\b")
            .unwrap();
    if let Some(c) = num_re.captures(&f) {
        let n: i64 = c[1].parse().unwrap_or(0);
        let Some(t) = all.iter().find(|t| t.number == n) else {
            return reply(
                tf!(
                    en,
                    "Je ne trouve pas de tâche #{n} dans cette map.",
                    "I can’t find task #{n} in this map."
                ),
                vec![],
            );
        };
        let deps: Vec<(i64, String)> = sqlx::query_as("SELECT o.number, o.status FROM task_deps d JOIN tasks o ON o.id = d.depends_on WHERE d.task_id = ?").bind(t.id).fetch_all(&st.db).await?;
        let waiting: Vec<String> = deps
            .iter()
            .filter(|d| d.1 != "done")
            .map(|d| format!("#{}", d.0))
            .collect();
        let mut text = tf!(
            en,
            "#{} « {} » est {}{}.",
            "#{} “{}” is {}{}.",
            t.number,
            t.title,
            status_fr(en, &t.status),
            t.assignee
                .as_deref()
                .map(|a| tf!(en, ", assignée à {}", ", assigned to {}", first_name(a)))
                .unwrap_or_else(|| ls(en, ", sans personne assignée", ", with nobody assigned"))
        );
        if let Some(d) = day(&t.planned_day) {
            let fd = fr_day(en, d);
            text += &tf!(
                en,
                " Prévue le {fd}{}",
                " Due {fd}{}",
                if fd.ends_with('.') { "" } else { "." }
            )
        }
        if !waiting.is_empty() {
            text += &tf!(
                en,
                " Elle attend {}.",
                " It’s waiting for {}.",
                waiting.join(", ")
            )
        }
        return reply(text, vec![item(t)]);
    }

    // Une question « comment… / pourquoi… » porte sur l'utilisation de POP : le guide y répond mieux que les données.
    let howto = regex::Regex::new(r"^\s*(comment|pourquoi|c est quoi|qu est ce qu|ou (est|se trouve|sont|trouver)|est ce qu(e|on) (je|on) peu|puis je|peut on|peux tu m expliquer|a quoi sert|how|why|what is|where (is|are|do|can)|can i|can you explain)").unwrap().is_match(&f);
    if howto {
        return Ok(Json(json!({ "answer": null })));
    }
    // 2. Une personne de l'équipe : « sur quoi travaille Hugo », « tâches de Léa », « moi ».
    let people: Vec<(i64, String)> = sqlx::query_as("SELECT u.id, u.name FROM memberships m JOIN users u ON u.id = m.user_id WHERE m.studio_id = ?").bind(ctx.studio_id).fetch_all(&st.db).await?;
    let words: Vec<&str> = f
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
        .collect();
    let me_q = regex::Regex::new(r"\b(je|j|mes|moi|ma|i|my|me|mine)\b")
        .unwrap()
        .is_match(&f)
        && has(&[
            "travaill", "tache", "fais", "faire", "bosse", "journee", "dois", "assign", "occupe",
            "task", "work", "doing", "do ", "day", "should",
        ]);
    let person = people
        .iter()
        .find(|(_, n)| {
            let nf = crate::account::fold_str(n);
            let first = nf.split_whitespace().next().unwrap_or("").to_string();
            first.len() >= 2 && words.iter().any(|w| *w == first)
                || words.windows(2).any(|w| format!("{} {}", w[0], w[1]) == nf)
        })
        .map(|(id, n)| (*id, n.clone()))
        .or(if me_q {
            Some((u.id, u.name.clone()))
        } else {
            None
        });
    if let Some((pid, pname)) = person {
        let theirs: Vec<&T> = open
            .iter()
            .copied()
            .filter(|t| t.assignee_id == Some(pid))
            .collect();
        let done_w: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE map_id = ? AND assignee_id = ? AND status = 'done' AND done_at > datetime('now', '-7 days')").bind(mid).bind(pid).fetch_one(&st.db).await?;
        let who = if pid == u.id {
            ls(en, "Vous avez", "You have")
        } else {
            tf!(en, "{} a", "{} has", first_name(&pname))
        };
        let doing = theirs.iter().filter(|t| t.status == "doing").count();
        let late = theirs
            .iter()
            .filter(|t| day(&t.planned_day).map(|d| d < today).unwrap_or(false))
            .count();
        let mut text = if theirs.is_empty() {
            tf!(
                en,
                "{who} aucune tâche ouverte dans cette map.",
                "{who} no open tasks in this map."
            )
        } else {
            tf!(
                en,
                "{who} {} en cours et {} à faire ou bloquée{}.",
                "{who} {} in progress and {} to do or blocked{}.",
                doing,
                theirs.len() - doing,
                s_fr(en, (theirs.len() - doing) as i64)
            )
        };
        if late > 0 {
            text += &tf!(
                en,
                " Dont {} en retard.",
                " {} of them late.",
                taches(en, late as i64)
            )
        }
        text += &if en {
            format!(
                " {} this week.",
                if done_w == 0 {
                    "No tasks finished".to_string()
                } else {
                    format!("{} finished", taches(en, done_w))
                }
            )
        } else {
            format!(
                " {} cette semaine.",
                if done_w == 0 {
                    "Aucune tâche terminée".to_string()
                } else {
                    format!("{} terminée{}", taches(en, done_w), s_fr(en, done_w))
                }
            )
        };
        let mut list = theirs.clone();
        list.sort_by_key(|t| (t.status != "doing", t.planned_day.clone()));
        return reply(text, list.iter().take(8).map(|t| item(t)).collect());
    }

    // 3. Questions générales sur l'avancement.
    if has(&["retard", "en retard", "late", "overdue", "behind"])
        && !has(&[
            "jalon",
            "sortie",
            "beta",
            "deadline",
            "milestone",
            "release",
        ])
    {
        let late: Vec<&T> = open
            .iter()
            .copied()
            .filter(|t| day(&t.planned_day).map(|d| d < today).unwrap_or(false))
            .collect();
        if late.is_empty() {
            return reply(
                ls(
                    en,
                    "Aucune tâche en retard, bravo.",
                    "No late tasks, well done.",
                ),
                vec![],
            );
        }
        return reply(
            tf!(
                en,
                "{} en retard :",
                "{} late:",
                taches(en, late.len() as i64)
            ),
            late.iter().take(10).map(|t| item(t)).collect(),
        );
    }
    if has(&["bloque", "coince", "blocage", "blocked", "stuck"]) {
        let b: Vec<&T> = open
            .iter()
            .copied()
            .filter(|t| t.status == "blocked")
            .collect();
        if b.is_empty() {
            return reply(
                ls(
                    en,
                    "Aucune tâche bloquée en ce moment.",
                    "No blocked tasks right now.",
                ),
                vec![],
            );
        }
        return reply(
            tf!(
                en,
                "{} bloquée{} :",
                "{}{} blocked:",
                taches(en, b.len() as i64),
                s_fr(en, b.len() as i64)
            ),
            b.iter().take(10).map(|t| item(t)).collect(),
        );
    }
    if has(&[
        "qui travaille",
        "qui fait quoi",
        "qui bosse",
        "en cours",
        "equipe fait",
        "who is working",
        "who s working",
        "who works",
        "in progress",
        "team doing",
    ]) {
        let d: Vec<&T> = open
            .iter()
            .copied()
            .filter(|t| t.status == "doing")
            .collect();
        if d.is_empty() {
            return reply(
                ls(
                    en,
                    "Personne n’a de tâche en cours pour l’instant.",
                    "Nobody has a task in progress right now.",
                ),
                vec![],
            );
        }
        return reply(
            tf!(
                en,
                "{} en cours :",
                "{} in progress:",
                taches(en, d.len() as i64)
            ),
            d.iter().map(|t| item(t)).collect(),
        );
    }
    if has(&[
        "sans personne",
        "non assign",
        "personne n a pris",
        "libre",
        "dispo",
        "unassigned",
        "nobody",
        "free",
        "available",
    ]) && has(&["tache", "task"])
    {
        let free: Vec<&T> = open
            .iter()
            .copied()
            .filter(|t| t.assignee_id.is_none() && t.status == "todo")
            .collect();
        if free.is_empty() {
            return reply(
                ls(
                    en,
                    "Toutes les tâches à faire ont quelqu’un.",
                    "Every task to do has someone.",
                ),
                vec![],
            );
        }
        return reply(
            tf!(
                en,
                "{} sans personne assignée :",
                "{} with nobody assigned:",
                taches(en, free.len() as i64)
            ),
            free.iter().take(10).map(|t| item(t)).collect(),
        );
    }
    if has(&[
        "jalon",
        "sortie",
        "beta",
        "deadline",
        "echeance",
        "on sort quand",
        "date de sortie",
        "milestone",
        "release",
        "launch",
    ]) {
        let ms: Vec<(String, String)> = sqlx::query_as("SELECT title, date FROM milestones WHERE map_id = ? AND date >= date('now') ORDER BY date LIMIT 3").bind(mid).fetch_all(&st.db).await?;
        let Some((title, date)) = ms.first() else {
            return reply(
                ls(
                    en,
                    "Aucun objectif à venir. Ajoutez-en un dans Planifier → Objectifs.",
                    "No upcoming milestone. Add one in Plan → Milestones.",
                ),
                vec![
                    json!({ "label": ls(en, "Ouvrir Planifier", "Open Plan"), "link": "/planifier" }),
                ],
            );
        };
        let md = day(&Some(date.clone())).unwrap_or(today);
        let remaining: Vec<&T> = open
            .iter()
            .copied()
            .filter(|t| day(&t.planned_day).map(|d| d <= md).unwrap_or(false))
            .collect();
        let done14: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE map_id = ? AND status = 'done' AND done_at > datetime('now', '-14 days')").bind(mid).fetch_one(&st.db).await?;
        let per = done14 as f64 / 14.0;
        let left = (md - today).num_days();
        let mut text = tf!(
            en,
            "Prochain objectif : « {title} » le {} (dans {}). {} à finir avant.",
            "Next milestone: “{title}” on {} (in {}). {} to finish before it.",
            fr_day(en, md),
            jours(en, left),
            taches(en, remaining.len() as i64)
        );
        if !remaining.is_empty() {
            if per > 0.0 {
                let need = (remaining.len() as f64 / per).ceil() as i64;
                text += &if need <= left {
                    if en {
                        format!(" At the current pace ({per:.1} per day), you’re on track.")
                    } else {
                        format!(
                            " Au rythme actuel ({} par jour), c’est dans les temps.",
                            format!("{per:.1}").replace('.', ",")
                        )
                    }
                } else {
                    tf!(
                        en,
                        " Au rythme actuel, il faudrait {} : retard prévu de {}.",
                        " At the current pace, it would take {}: expected delay of {}.",
                        jours(en, need),
                        jours(en, need - left)
                    )
                }
            } else {
                text += &ls(
                    en,
                    " Aucune tâche terminée ces 14 derniers jours : impossible d’estimer.",
                    " No tasks finished in the last 14 days: can’t estimate.",
                )
            }
        }
        return reply(text, remaining.iter().take(6).map(|t| item(t)).collect());
    }
    if has(&[
        "combien",
        "chiffre",
        "stat",
        "avancement",
        "ou en est",
        "on en est",
        "progression",
        "bilan",
        "semaine",
        "how many",
        "progress",
        "summary",
        "week",
        "numbers",
    ]) {
        let (todo, doing, blocked, done) =
            all.iter()
                .fold((0, 0, 0, 0), |a, t| match t.status.as_str() {
                    "todo" => (a.0 + 1, a.1, a.2, a.3),
                    "doing" => (a.0, a.1 + 1, a.2, a.3),
                    "blocked" => (a.0, a.1, a.2 + 1, a.3),
                    _ => (a.0, a.1, a.2, a.3 + 1),
                });
        let week: Vec<(String, i64)> = sqlx::query_as("SELECT COALESCE(u.name, '-'), COUNT(*) FROM tasks t LEFT JOIN users u ON u.id = t.assignee_id WHERE t.map_id = ? AND t.status = 'done' AND t.done_at > datetime('now', '-7 days') GROUP BY 1 ORDER BY 2 DESC").bind(mid).fetch_all(&st.db).await?;
        let total = all.len().max(1);
        let mut text = tf!(
            en,
            "{} au total : {} faite{} ({} %), {} en cours, {} à faire, {} bloquée{}.",
            "{} in total: {} done{} ({}%), {} in progress, {} to do, {} blocked{}.",
            taches(en, all.len() as i64),
            done,
            s_fr(en, done as i64),
            done * 100 / total,
            doing,
            todo,
            blocked,
            s_fr(en, blocked as i64)
        );
        let wk: i64 = week.iter().map(|w| w.1).sum();
        text += &tf!(
            en,
            " Cette semaine : {} terminée{}",
            " This week: {} done{}",
            taches(en, wk),
            s_fr(en, wk)
        );
        text += &if week.is_empty() {
            ".".into()
        } else {
            format!(
                " ({}).",
                week.iter()
                    .map(|w| format!("{} {}", first_name(&w.0), w.1))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        return reply(text, vec![]);
    }
    if has(&[
        "relais",
        "studio est",
        "studio connecte",
        "roblox studio",
        "mcp",
        "relay",
        "studio is",
        "studio connected",
    ]) && has(&[
        "connecte",
        "marche",
        "en ligne",
        "statut",
        "etat",
        "est",
        "connected",
        "online",
        "working",
        "status",
        "is",
    ]) {
        let s = crate::uefn::statut(&st, mid, u.id).await?;
        let text = match s {
            "online" => ls(
                en,
                "Le relais est en ligne : POP Roblox parle à Roblox Studio.",
                "The relay is online: POP Roblox is talking to Roblox Studio.",
            ),
            "offline" => ls(
                en,
                "Le relais est hors ligne : lancez POP Roblox, ouvrez la place dans Roblox Studio et activez son serveur MCP (Assistant → … → Manage MCP Servers → Enable Studio as MCP server).",
                "The relay is offline: run POP Roblox, open the place in Roblox Studio and turn on its MCP server (Assistant → … → Manage MCP Servers → Enable Studio as MCP server).",
            ),
            "unlinked" => ls(
                en,
                "Aucune place Roblox n’est reliée à cette map : ouvrez-la dans Roblox Studio avec le serveur MCP activé.",
                "No Roblox place is linked to this map: open it in Roblox Studio with the MCP server turned on.",
            ),
            other => tf!(en, "Relais Roblox Studio : {other}.", "Roblox Studio relay: {other}."),
        };
        return reply(
            text,
            vec![
                json!({ "label": ls(en, "Ouvrir l’Organiseur", "Open the Organizer"), "link": "/organiseur" }),
            ],
        );
    }
    Ok(Json(json!({ "answer": null })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(number: i64, title: &str, tag: &str, status: &str, planned: Option<&str>) -> T {
        T {
            id: number * 10,
            number,
            title: title.into(),
            tag: tag.into(),
            status: status.into(),
            assignee_id: None,
            assignee: None,
            planned_day: planned.map(Into::into),
            since: None,
            origin: None,
            lot: String::new(),
        }
    }
    fn jour(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    /// (tâche, dépendance) en numéros → (id, id, statut de la dépendance), comme la requête de `guide`.
    fn liens(tasks: &[T], d: &[(i64, i64)]) -> Vec<(i64, i64, String)> {
        d.iter()
            .map(|(a, b)| {
                let s = tasks
                    .iter()
                    .find(|t| t.number == *b)
                    .unwrap()
                    .status
                    .clone();
                (a * 10, b * 10, s)
            })
            .collect()
    }
    /// Les numéros proposés à `me`, dans l'ordre, comme dans `guide`.
    fn ordre(tasks: &[T], d: &[(i64, i64)], today: &str, me: i64) -> Vec<(i64, Vec<String>)> {
        let deps = liens(tasks, d);
        let cl = Classement::new(tasks, &deps, jour(today), None, false);
        let attend: std::collections::HashSet<i64> =
            deps.iter().filter(|d| d.2 != "done").map(|d| d.0).collect();
        let mut v: Vec<(i64, i64, Vec<String>)> = tasks
            .iter()
            .filter(|t| t.status != "done" && prenable(t, me, attend.contains(&t.id)))
            .map(|t| {
                let (s, w) = cl.noter(t, Some(me));
                (s, t.number, w)
            })
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v.into_iter().map(|x| (x.1, x.2)).collect()
    }

    /// #750 : la phrase sur les dates d'un ancien planning suit le nombre de tâches.
    #[test]
    fn phrase_des_vieilles_dates_au_pluriel() {
        assert!(phrase_vieilles(false, &[19]).starts_with("#19 : en retard"));
        assert!(phrase_vieilles(false, &[19])
            .ends_with("Sa date vient sans doute d’un ancien planning : replanifiez-la."));
        assert!(phrase_vieilles(false, &[19, 21]).starts_with("#19, #21 : en retard"));
        assert!(phrase_vieilles(false, &[19, 21])
            .ends_with("Leurs dates viennent sans doute d’un ancien planning : replanifiez-les."));
        assert!(phrase_vieilles(true, &[19]).ends_with("reschedule it."));
        assert!(phrase_vieilles(true, &[19, 21])
            .ends_with("Their dates probably come from an old plan: reschedule them."));
        assert!(phrase_vieilles(false, &[1, 2, 3, 4]).starts_with("#1, #2, #3, … :"));
    }

    /// Critère 1 : une chaîne de 3 tâches passe devant un retard de 4 jours qui en débloque 1.
    #[test]
    fn le_chemin_critique_passe_devant_le_retard() {
        let tasks = vec![
            t(1, "Réaligner les terrains", "conception", "todo", None),
            t(2, "Ambiance", "conception", "todo", None),
            t(3, "Décor", "conception", "todo", None),
            t(4, "Rangement", "conception", "todo", None),
            t(
                5,
                "Fiche d'équilibrage",
                "conception",
                "todo",
                Some("2026-11-25"),
            ),
            t(6, "Suite de la fiche", "conception", "todo", None),
        ];
        let o = ordre(&tasks, &[(2, 1), (3, 2), (4, 3), (6, 5)], "2026-11-29", 99);
        assert_eq!(o[0].0, 1, "{o:?}");
        assert_eq!(o[1].0, 5, "{o:?}");
        assert_eq!(o[0].1[0], "débloque 3 tâches en cascade (#2, #3, #4)");
        assert!(
            o[1].1.contains(&"en retard de 4 jours".to_string()),
            "{o:?}"
        );
    }

    /// Critère 2 : un test passe derrière le level design ouvert, puis retrouve son rang une fois le level design fini.
    #[test]
    fn les_tests_attendent_la_fin_du_level_design() {
        let mut tasks = vec![
            t(
                1,
                "Test : partie à plusieurs",
                "test",
                "todo",
                Some("2026-11-25"),
            ),
            t(2, "Décor du Parc", "carte", "todo", None),
            t(3, "Quêtes du jour", "code", "todo", None),
        ];
        let o = ordre(&tasks, &[], "2026-11-29", 99);
        assert_eq!(o.iter().map(|x| x.0).collect::<Vec<_>>(), vec![2, 3, 1]);
        assert_eq!(
            o[2].1[0],
            "à faire après le level design et le code : 2 tâches restent (#2, #3)"
        );
        tasks[1].status = "done".into();
        tasks[2].status = "done".into();
        let o = ordre(&tasks, &[], "2026-11-29", 99);
        assert_eq!(o[0].0, 1);
        assert!(!o[0].1.iter().any(|w| w.starts_with("à faire après")));
        // Une tâche de publication (titre ou lot) aussi ; un test « bug » non.
        let mut p = t(4, "Publication : miniature", "conception", "todo", None);
        assert!(Classement::finale(&p));
        p.title = "Mise en ligne sur Roblox".into();
        p.lot = "Tests et publication".into();
        assert!(Classement::finale(&p));
        assert!(!Classement::finale(&t(
            5,
            "Bug: le test plante",
            "test",
            "todo",
            None
        )));
    }

    /// Critère 3 : un retour passe devant une tâche en retard de 10 jours.
    #[test]
    fn un_retour_passe_devant_un_gros_retard() {
        let tasks = vec![
            t(
                1,
                "Visuels des terrains",
                "carte",
                "todo",
                Some("2026-11-19"),
            ),
            t(2, "Bug: on ne coupe plus l'herbe", "code", "todo", None),
        ];
        let o = ordre(&tasks, &[], "2026-11-29", 99);
        assert_eq!(o[0].0, 2, "{o:?}");
    }

    /// Critère 4 : des dépendances en boucle ne font ni planter ni boucler le calcul.
    #[test]
    fn des_dependances_en_boucle_ne_bloquent_pas() {
        let tasks = vec![
            t(1, "A", "carte", "todo", None),
            t(2, "B", "carte", "todo", None),
            t(3, "C", "carte", "todo", None),
            t(4, "Test final", "test", "todo", None),
        ];
        let deps = liens(&tasks, &[(1, 2), (2, 3), (3, 1), (4, 1)]);
        let cl = Classement::new(&tasks, &deps, jour("2026-11-29"), None, false);
        assert_eq!(cl.cascade[&10], vec![2, 3, 4]);
        assert_eq!(cl.finition_avant(&tasks[3]), vec![1, 2, 3]);
        let _ = cl.noter(&tasks[0], None);
    }

    /// Critère 5 : la vraie map GrassCutter du 29/11/2026 (tâches ouvertes, dépendances enregistrées, sans les
    /// liens #19 → #42 et #34 → #44 qui manquaient) : #19 n'est plus en tête, #43 passe en premier.
    #[test]
    fn grasscutter_du_29_novembre() {
        let (benybens, kl, maalty) = (1, 2, 3);
        let mut tasks = vec![
            t(19, "Test : partie à plusieurs (coopératif et classement)", "test", "todo", Some("2026-11-25")),
            t(16, "Quêtes du jour et récompense quotidienne", "code", "doing", Some("2026-11-26")),
            t(21, "Publication : miniature, description, mise en ligne sur Roblox", "conception", "todo", Some("2026-11-26")),
            t(24, "Miniature de la map", "conception", "doing", Some("2026-11-29")),
            t(25, "Miniature de la map", "conception", "todo", None),
            t(34, "Level design : test du parcours (temps vente ↔ terrains, lisibilité nouveau joueur)", "test", "blocked", None),
            t(35, "Level design : ambiance (ciel, lumière, brouillard) et thème de chaque terrain", "carte", "todo", None),
            t(36, "Level design : décor de la place centrale", "carte", "todo", None),
            t(37, "Level design : décor du terrain Jardin", "carte", "todo", None),
            t(38, "Level design : décor du terrain Parc", "carte", "todo", None),
            t(39, "Level design : décor du terrain Stade", "carte", "todo", None),
            t(40, "Level design : décor du terrain Golf", "carte", "todo", None),
            t(41, "Level design : décor du terrain ChampGeant", "carte", "todo", None),
            t(42, "Level design : rangement du niveau et vérification des performances", "carte", "todo", None),
            t(43, "Bug: players can no longer cut grass (regression after the last push)", "code", "todo", None),
            t(44, "Level design: realign all terrains and the central square with the 2D plan (#26)", "carte", "todo", None),
            t(45, "Miniature de la map", "conception", "todo", None),
            t(46, "Miniature de la map", "conception", "todo", None),
        ];
        tasks[0].lot = "Tests et publication".into();
        tasks[0].origin = Some("ia".into());
        tasks[1].assignee_id = Some(maalty);
        tasks[3].assignee_id = Some(kl);
        let mut d = vec![(21, 19), (35, 34)];
        for n in 36..=41 {
            d.push((n, 35));
            d.push((42, n));
        }
        let o = ordre(&tasks, &d, "2026-11-29", benybens);
        let rang = |n: i64| o.iter().position(|x| x.0 == n).unwrap();
        assert_eq!(o[0].0, 43, "{o:?}");
        assert!(rang(19) > rang(44), "{o:?}");
        assert!(
            o[rang(19)].1[0].starts_with("à faire après le level design"),
            "{o:?}"
        );
        // Avec le lien #34 → #44 posé (set_task_deps), #44 passe devant tout : elle débloque 9 tâches.
        d.push((34, 44));
        let o = ordre(&tasks, &d, "2026-11-29", benybens);
        assert_eq!(o[0].0, 44, "{o:?}");
        assert!(
            o[0].1[0].starts_with("débloque 9 tâches en cascade (#34, #35, #36, #37, …)"),
            "{o:?}"
        );
    }
}
