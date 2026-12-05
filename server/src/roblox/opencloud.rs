//! Client Open Cloud partagé (#4), réutilisé par la publication (#5), les assets (#6), les places (#7), les passes et
//! produits (#8), l'exécution de Luau (#9), les DataStores et messages (#10).
//!
//! - Base `https://apis.roblox.com` (remplaçable dans les tests par un faux serveur local).
//! - En-tête `x-api-key` marqué sensible ; la clé est lue dans le trousseau à l'ouverture du client et effacée de la
//!   mémoire quand il est libéré. Elle n'est jamais écrite dans la base, un fichier ou le journal.
//! - Erreurs en français : 401 clé refusée, 403 permission manquante (nommée), 404, 429 limite (réessai avec
//!   attente), autres refus avec le message de Roblox.
//! - Suivi des opérations longues (`operations/{id}`).
//! - Journal : tout appel qui modifie Roblox passe par [`OpenCloud::modifier`], qui le note avec de quoi l'annuler
//!   ([`Annulation::Appel`]) ou l'action qui le compense ([`Annulation::Compense`]).
// Une partie de l'API ne sert qu'aux issues suivantes (#5 à #10).
#![allow(dead_code)]
use crate::{error::AppError, AppState};
use reqwest::{header::HeaderValue, Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{borrow::Cow, time::Duration};
use zeroize::Zeroizing;

/// Adresse d'Open Cloud.
pub const BASE_ROBLOX: &str = "https://apis.roblox.com";
/// Réessais après un 429 (limite de Roblox).
const REESSAIS_429: u32 = 3;
/// Attente maximale entre deux essais après un 429.
const ATTENTE_MAX: Duration = Duration::from_secs(60);
/// Longueur gardée d'un corps ou d'une réponse dans le journal.
const JOURNAL_MAX: usize = 4000;

/// Erreur d'un appel à Open Cloud, avec un message en français.
#[derive(Debug, Clone, PartialEq)]
pub enum ErreurRoblox {
    /// Aucune clé enregistrée (Paramètres → Compte Roblox).
    CleAbsente,
    /// Le trousseau du système ne répond pas.
    Trousseau(String),
    /// 401 : clé invalide, expirée, désactivée, ou refusée depuis cette adresse IP.
    CleRefusee(String),
    /// 403 : la clé n'a pas la permission (ou pas sur cette expérience).
    PermissionManquante { permission: String, detail: String },
    /// 404.
    Introuvable(String),
    /// 429 après tous les réessais.
    Limite { attente_s: u64 },
    /// Autre refus de Roblox.
    Refus { http: u16, message: String },
    /// Roblox injoignable.
    Reseau(String),
    /// Opération longue pas finie à temps.
    Delai(String),
    /// Opération longue finie en échec.
    Operation(String),
}

impl std::fmt::Display for ErreurRoblox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErreurRoblox::CleAbsente => f.write_str(
                "Aucune clé Open Cloud enregistrée : ajoutez-la dans Paramètres → Compte Roblox.",
            ),
            ErreurRoblox::Trousseau(m) => write!(f, "Clé Open Cloud illisible : {m}"),
            ErreurRoblox::CleRefusee(m) => write!(
                f,
                "Roblox refuse la clé Open Cloud (invalide, expirée, désactivée ou limitée à d'autres adresses IP) : {m}"
            ),
            ErreurRoblox::PermissionManquante { permission, detail } => write!(
                f,
                "Permission Open Cloud manquante : « {permission} » (ou elle ne couvre pas cette expérience). \
                 Ajoutez-la à la clé sur le Creator Hub, puis vérifiez-la dans Paramètres → Compte Roblox. {detail}"
            ),
            ErreurRoblox::Introuvable(m) => write!(f, "Introuvable sur Roblox : {m}"),
            ErreurRoblox::Limite { attente_s } => write!(
                f,
                "Limite de Roblox atteinte : réessayez dans {attente_s} s."
            ),
            ErreurRoblox::Refus { http, message } => {
                write!(f, "Roblox a refusé la demande ({http}) : {message}")
            }
            ErreurRoblox::Reseau(m) => write!(f, "Roblox ne répond pas : {m}"),
            ErreurRoblox::Delai(m) => {
                write!(f, "L'opération Roblox n'est pas finie à temps : {m}")
            }
            ErreurRoblox::Operation(m) => write!(f, "L'opération Roblox a échoué : {m}"),
        }
    }
}
impl std::error::Error for ErreurRoblox {}

impl From<ErreurRoblox> for AppError {
    fn from(e: ErreurRoblox) -> Self {
        match &e {
            ErreurRoblox::CleAbsente => AppError::Guard("cle_roblox_absente", e.to_string()),
            ErreurRoblox::PermissionManquante { .. } => {
                AppError::Guard("permission_roblox", e.to_string())
            }
            ErreurRoblox::Limite { .. } => AppError::TooManyMsg(e.to_string()),
            _ => AppError::BadRequest(e.to_string()),
        }
    }
}

/// Corps d'une requête.
#[derive(Clone, Debug)]
pub enum Corps {
    Aucun,
    Json(Value),
    /// Fichier (ex. place `.rbxl` pour la publication) : jamais recopié dans le journal, seulement sa taille.
    Octets {
        type_contenu: &'static str,
        donnees: bytes::Bytes,
    },
    /// Formulaire `multipart/form-data` (Assets API : `request` en JSON et `fileContent`). Les parties texte vont
    /// dans le journal, les fichiers seulement par leur nom et leur taille.
    Multipart(Vec<Partie>),
}

/// Une partie d'un formulaire `multipart/form-data`.
#[derive(Clone, Debug)]
pub struct Partie {
    /// Nom du champ (ex. `request`, `fileContent`).
    pub nom: &'static str,
    /// Nom du fichier (`None` pour un champ texte).
    pub fichier: Option<String>,
    /// Type du contenu (ex. `model/fbx`, `image/png`) ; `None` pour un champ texte.
    pub type_contenu: Option<&'static str>,
    pub donnees: bytes::Bytes,
}

impl Partie {
    /// Champ texte.
    pub fn texte(nom: &'static str, valeur: impl Into<String>) -> Self {
        Self {
            nom,
            fichier: None,
            type_contenu: None,
            donnees: bytes::Bytes::from(valeur.into()),
        }
    }

    /// Fichier.
    pub fn fichier(
        nom: &'static str,
        fichier: &str,
        type_contenu: &'static str,
        donnees: impl Into<bytes::Bytes>,
    ) -> Self {
        Self {
            nom,
            fichier: Some(fichier.to_string()),
            type_contenu: Some(type_contenu),
            donnees: donnees.into(),
        }
    }
}

/// Nom de fichier sûr dans un en-tête `Content-Disposition` (ni guillemet, ni retour à la ligne).
fn nom_en_tete(n: &str) -> String {
    n.chars()
        .map(|c| {
            if c == '"' || c == '\\' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// Encode un formulaire `multipart/form-data` (RFC 7578) ; rend `(type du contenu avec la frontière, corps)`.
/// Fait à la main pour pouvoir renvoyer le même corps après un 429 (un `reqwest::multipart::Form` ne se copie pas).
pub fn encoder_multipart(parties: &[Partie]) -> (String, bytes::Bytes) {
    let frontiere = format!("----POPRoblox{:032x}", rand::random::<u128>());
    let mut b: Vec<u8> = Vec::new();
    for p in parties {
        b.extend_from_slice(format!("--{frontiere}\r\n").as_bytes());
        match &p.fichier {
            Some(f) => b.extend_from_slice(
                format!(
                    "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\n",
                    p.nom,
                    nom_en_tete(f)
                )
                .as_bytes(),
            ),
            None => b.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{}\"\r\n", p.nom).as_bytes(),
            ),
        }
        if let Some(t) = p.type_contenu {
            b.extend_from_slice(format!("Content-Type: {t}\r\n").as_bytes());
        }
        b.extend_from_slice(b"\r\n");
        b.extend_from_slice(&p.donnees);
        b.extend_from_slice(b"\r\n");
    }
    b.extend_from_slice(format!("--{frontiere}--\r\n").as_bytes());
    (
        format!("multipart/form-data; boundary={frontiere}"),
        bytes::Bytes::from(b),
    )
}

/// Résumé d'un formulaire pour le journal : champs texte en clair, fichiers par leur nom, taille et type.
fn multipart_pour_journal(parties: &[Partie]) -> String {
    parties
        .iter()
        .map(|p| match &p.fichier {
            Some(f) => format!(
                "{} = fichier {f} ({} octets, {})",
                p.nom,
                p.donnees.len(),
                p.type_contenu.unwrap_or("?")
            ),
            None => format!("{} = {}", p.nom, String::from_utf8_lossy(&p.donnees)),
        })
        .collect::<Vec<_>>()
        .join(" ; ")
}

/// Appel inverse gardé dans le journal.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AppelInverse {
    pub methode: String,
    pub chemin: String,
    #[serde(default)]
    pub corps: Option<Value>,
    pub permission: String,
    /// Phrase du journal pour l'annulation.
    pub resume: String,
}

/// De quoi défaire un appel.
#[derive(Clone, Debug, PartialEq)]
pub enum Annulation {
    /// Un appel Open Cloud remet l'état d'avant (ex. ancienne valeur d'une entrée de DataStore).
    Appel(AppelInverse),
    /// Roblox ne permet pas de défaire : l'action qui compense, dite telle quelle dans l'interface
    /// (ex. « Republier la version 12 de la place »).
    Compense(String),
}

/// Un appel qui modifie quelque chose sur Roblox.
pub struct Modification {
    pub methode: Method,
    /// Chemin sous la base, commençant par `/` (ex. `/cloud/v2/universes/1/places/2`).
    pub chemin: String,
    pub corps: Corps,
    /// Permission Open Cloud demandée par l'appel (nommée si Roblox répond 403), ex. `"universe-places:write".into()`.
    pub permission: Cow<'static, str>,
    /// Code court (ex. `place.publier`).
    pub action: &'static str,
    /// Phrase du journal, en français.
    pub resume: String,
    pub map_id: Option<i64>,
    pub user_id: Option<i64>,
    /// `web` (Kl1600 dans l'application), `mcp` (agent IA) ou `annulation`.
    pub source: &'static str,
    pub annulation: Annulation,
    /// Corps sensible (ex. secret d'expérience) : masqué dans le journal.
    pub corps_sensible: bool,
}

/// Résultat d'une modification : la réponse de Roblox et la ligne du journal.
#[derive(Debug, Clone)]
pub struct Fait {
    pub valeur: Value,
    pub journal: i64,
}

/// Client Open Cloud ouvert avec la clé du trousseau.
pub struct OpenCloud {
    http: reqwest::Client,
    base: String,
    cle: Zeroizing<String>,
}

impl std::fmt::Debug for OpenCloud {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Jamais la clé, même dans un `{:?}`.
        write!(f, "OpenCloud({})", self.base)
    }
}

/// Message lisible d'une réponse d'erreur de Roblox (formats v1 et v2).
fn message_roblox(v: &Value, brut: &str) -> String {
    let m = v["message"]
        .as_str()
        .or_else(|| v["errors"][0]["message"].as_str())
        .or_else(|| v["error"].as_str())
        .or_else(|| v["errorMessage"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| brut.chars().take(300).collect());
    let code = v["code"].as_str().unwrap_or("");
    if code.is_empty() || m.contains(code) {
        m
    } else {
        format!("{code} : {m}")
    }
}

/// Texte court pour le journal, sans jamais la clé.
fn pour_journal(v: &str, cle: &str) -> String {
    let t: String = if v.chars().count() > JOURNAL_MAX {
        let mut t: String = v.chars().take(JOURNAL_MAX).collect();
        t.push('…');
        t
    } else {
        v.to_string()
    };
    if !cle.is_empty() && t.contains(cle) {
        t.replace(cle, "•••")
    } else {
        t
    }
}

impl OpenCloud {
    /// Ouvre le client avec la clé du trousseau.
    pub async fn ouvrir(st: &AppState) -> Result<Self, ErreurRoblox> {
        let cle = super::coffre::lire(&st.roblox.coffre)
            .await
            .map_err(ErreurRoblox::Trousseau)?
            .ok_or(ErreurRoblox::CleAbsente)?;
        Ok(Self::avec_cle(st.http.clone(), &st.roblox.base, cle))
    }

    /// Client avec une clé donnée (vérification d'une clé avant de l'enregistrer).
    pub fn avec_cle(http: reqwest::Client, base: &str, cle: Zeroizing<String>) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_string(),
            cle,
        }
    }

    fn url(&self, chemin: &str) -> String {
        if chemin.starts_with('/') {
            format!("{}{chemin}", self.base)
        } else {
            format!("{}/{chemin}", self.base)
        }
    }

    /// Envoie une requête (avec réessais sur 429) et rend `(statut, corps JSON)` ou l'erreur en français.
    async fn envoyer(
        &self,
        methode: Method,
        chemin: &str,
        corps: &Corps,
        permission: &str,
        avec_cle: bool,
    ) -> Result<(u16, Value), ErreurRoblox> {
        let mut essai = 0;
        loop {
            let mut rb = self.http.request(methode.clone(), self.url(chemin));
            if avec_cle {
                let mut h = HeaderValue::from_str(&self.cle)
                    .map_err(|_| ErreurRoblox::CleRefusee("caractères invalides".into()))?;
                h.set_sensitive(true);
                rb = rb.header("x-api-key", h);
            }
            rb = match corps {
                Corps::Aucun => rb,
                Corps::Json(v) => rb.json(v),
                Corps::Octets {
                    type_contenu,
                    donnees,
                } => rb
                    .header("content-type", *type_contenu)
                    .body(donnees.clone()),
                Corps::Multipart(parties) => {
                    let (type_contenu, donnees) = encoder_multipart(parties);
                    rb.header("content-type", type_contenu).body(donnees)
                }
            };
            let res = rb
                .send()
                .await
                // Le message de reqwest contient l'adresse, jamais les en-têtes.
                .map_err(|e| ErreurRoblox::Reseau(e.without_url().to_string()))?;
            let statut = res.status();
            let attente = res
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok());
            let brut = res.text().await.unwrap_or_default();
            let v: Value = serde_json::from_str(&brut).unwrap_or(Value::Null);
            if statut.is_success() {
                return Ok((statut.as_u16(), v));
            }
            let msg = message_roblox(&v, &brut);
            return Err(match statut {
                StatusCode::TOO_MANY_REQUESTS => {
                    let s = attente.unwrap_or(1u64 << essai.min(5));
                    if essai < REESSAIS_429 {
                        essai += 1;
                        tracing::info!(
                            "Open Cloud : limite atteinte sur {chemin}, nouvel essai dans {s} s"
                        );
                        tokio::time::sleep(Duration::from_secs(s).min(ATTENTE_MAX)).await;
                        continue;
                    }
                    ErreurRoblox::Limite { attente_s: s }
                }
                StatusCode::UNAUTHORIZED => ErreurRoblox::CleRefusee(msg),
                StatusCode::FORBIDDEN => ErreurRoblox::PermissionManquante {
                    permission: permission.to_string(),
                    detail: msg,
                },
                StatusCode::NOT_FOUND => ErreurRoblox::Introuvable(msg),
                s => ErreurRoblox::Refus {
                    http: s.as_u16(),
                    message: msg,
                },
            });
        }
    }

    /// Lecture (GET), sans effet sur Roblox : pas de journal.
    pub async fn lire(&self, chemin: &str, permission: &str) -> Result<Value, ErreurRoblox> {
        Ok(self
            .envoyer(Method::GET, chemin, &Corps::Aucun, permission, true)
            .await?
            .1)
    }

    /// Introspection de la clé (`POST /api-keys/v1/introspect`) : la clé va dans le corps, comme le demande Roblox.
    pub async fn introspecter(&self) -> Result<Value, ErreurRoblox> {
        let corps = Corps::Json(json!({ "apiKey": self.cle.as_str() }));
        let r = self
            .envoyer(Method::POST, "/api-keys/v1/introspect", &corps, "", false)
            .await;
        // Le corps contenait la clé : `serde_json::Value` n'efface pas sa mémoire, on écrase la chaîne à la main.
        if let Corps::Json(mut v) = corps {
            if let Some(Value::String(s)) = v.get_mut("apiKey") {
                zeroize::Zeroize::zeroize(s);
            }
        }
        match r {
            Ok((_, v)) => Ok(v),
            // L'introspection répond 400/401/403 pour une clé inconnue ou mal formée.
            Err(ErreurRoblox::Refus { http: 400, message })
            | Err(ErreurRoblox::PermissionManquante {
                detail: message, ..
            }) => Err(ErreurRoblox::CleRefusee(message)),
            Err(e) => Err(e),
        }
    }

    /// Appel qui modifie Roblox : noté dans le journal avant l'envoi, puis marqué fait ou échoué.
    pub async fn modifier(&self, st: &AppState, m: Modification) -> Result<Fait, ErreurRoblox> {
        let corps_txt = if m.corps_sensible {
            Some("(masqué)".to_string())
        } else {
            match &m.corps {
                Corps::Aucun => None,
                Corps::Json(v) => Some(pour_journal(&v.to_string(), &self.cle)),
                Corps::Octets {
                    type_contenu,
                    donnees,
                } => Some(format!("({} octets, {type_contenu})", donnees.len())),
                Corps::Multipart(parties) => {
                    Some(pour_journal(&multipart_pour_journal(parties), &self.cle))
                }
            }
        };
        let (inverse, compense) = match &m.annulation {
            Annulation::Appel(a) => (
                Some(pour_journal(
                    &serde_json::to_string(a).unwrap_or_default(),
                    &self.cle,
                )),
                None,
            ),
            Annulation::Compense(t) => (None, Some(t.clone())),
        };
        let id: i64 = sqlx::query_scalar("INSERT INTO roblox_actions (map_id, user_id, source, action, resume, methode, chemin, corps, permission, annulation, compense) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id")
            .bind(m.map_id)
            .bind(m.user_id)
            .bind(m.source)
            .bind(m.action)
            .bind(&m.resume)
            .bind(m.methode.as_str())
            .bind(&m.chemin)
            .bind(corps_txt)
            .bind(m.permission.as_ref())
            .bind(inverse)
            .bind(compense)
            .fetch_one(&st.db)
            .await
            .map_err(|e| ErreurRoblox::Reseau(format!("journal indisponible : {e}")))?;
        let r = self
            .envoyer(m.methode, &m.chemin, &m.corps, &m.permission, true)
            .await;
        match &r {
            Ok((http, v)) => {
                let _ = sqlx::query(
                    "UPDATE roblox_actions SET statut = 'faite', http = ?, reponse = ? WHERE id = ?",
                )
                .bind(*http as i64)
                .bind(pour_journal(&v.to_string(), &self.cle))
                .bind(id)
                .execute(&st.db)
                .await;
            }
            Err(e) => {
                let http = match e {
                    ErreurRoblox::Refus { http, .. } => Some(*http as i64),
                    ErreurRoblox::PermissionManquante { .. } => Some(403),
                    ErreurRoblox::CleRefusee(_) => Some(401),
                    ErreurRoblox::Introuvable(_) => Some(404),
                    ErreurRoblox::Limite { .. } => Some(429),
                    _ => None,
                };
                let _ = sqlx::query(
                    "UPDATE roblox_actions SET statut = 'echouee', http = ?, erreur = ? WHERE id = ?",
                )
                .bind(http)
                .bind(pour_journal(&e.to_string(), &self.cle))
                .bind(id)
                .execute(&st.db)
                .await;
            }
        }
        if let Some(mid) = m.map_id {
            crate::access::notify(st, mid, json!({ "t": "roblox", "what": "journal" }));
        }
        r.map(|(_, valeur)| Fait {
            valeur,
            journal: id,
        })
    }

    /// Suit une opération longue jusqu'à `done: true` (ou l'échec, ou le délai).
    ///
    /// `chemin` est le chemin de lecture complet, ex. `/assets/v1/operations/{id}` ou
    /// `/cloud/v2/universes/1/places/2/instances/3/operations/{id}`. Rend `response` (ou l'opération entière si elle
    /// n'en a pas).
    pub async fn attendre_operation(
        &self,
        chemin: &str,
        permission: &str,
        delai_max: Duration,
    ) -> Result<Value, ErreurRoblox> {
        let debut = std::time::Instant::now();
        let mut pause = Duration::from_millis(250);
        loop {
            let v = self.lire(chemin, permission).await?;
            if v["done"].as_bool() == Some(true) {
                let err = if v["error"].is_object() {
                    Some(&v["error"])
                } else if v["status"].is_object() && v["status"]["code"].as_i64().unwrap_or(0) != 0
                {
                    Some(&v["status"])
                } else {
                    None
                };
                if let Some(e) = err {
                    return Err(ErreurRoblox::Operation(message_roblox(e, &e.to_string())));
                }
                return Ok(if v.get("response").is_some_and(|r| !r.is_null()) {
                    v["response"].clone()
                } else {
                    v
                });
            }
            if debut.elapsed() + pause > delai_max {
                return Err(ErreurRoblox::Delai(chemin.to_string()));
            }
            tokio::time::sleep(pause).await;
            pause = (pause * 2).min(Duration::from_secs(5));
        }
    }

    /// Chemin de lecture d'une opération rendue par Roblox (`operations/{id}` pour les assets v1, chemin complet
    /// pour Cloud v2).
    pub fn chemin_operation(prefixe_v1: &str, path: &str) -> String {
        if path.starts_with("operations/") {
            format!("{}/{path}", prefixe_v1.trim_end_matches('/'))
        } else {
            format!("/cloud/v2/{}", path.trim_start_matches('/'))
        }
    }
}

/// Note dans le journal l'annulation connue seulement après l'appel (ex. id d'un passe créé).
pub async fn preciser_annulation(
    st: &AppState,
    journal: i64,
    annulation: &Annulation,
) -> Result<(), AppError> {
    let (inverse, compense) = match annulation {
        Annulation::Appel(a) => (Some(serde_json::to_string(a)?), None),
        Annulation::Compense(t) => (None, Some(t.clone())),
    };
    sqlx::query("UPDATE roblox_actions SET annulation = ?, compense = ? WHERE id = ?")
        .bind(inverse)
        .bind(compense)
        .bind(journal)
        .execute(&st.db)
        .await?;
    Ok(())
}
