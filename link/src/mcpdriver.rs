//! Pilote du vrai UEFN via son serveur MCP local (http://127.0.0.1:8000/mcp par défaut).
//!
//! UEFN n'expose que trois outils « méta » (`list_toolsets`, `describe_toolset`, `call_tool`) ;
//! les vrais outils sont rangés dans des toolsets et s'appellent par `call_tool`. On découvre au
//! démarrage les toolsets utiles à POP, puis on choisit chaque outil par son nom réel
//! (`execute_python`, `BuildAll`, `PushChanges`…). Pour un autre serveur MCP sans toolsets, on garde
//! la détection par mots-clés. Le fichier de configuration peut imposer les noms (`tools`).
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Lancement de session en cours (#803) : jusqu'à quand (millisecondes depuis 1970) UEFN ne doit recevoir aucune
/// autre requête de ce processus, tous projets reliés confondus. 0 : pas de lancement.
static CALME_JUSQUA: AtomicU64 = AtomicU64::new(0);
/// Délai de StartSession côté relais : un peu moins que les 300 s du serveur, mais jamais une coupure à 180 s.
const DELAI_LANCEMENT: Duration = Duration::from_secs(290);
/// Pause après StartSession avant de laisser repartir les autres requêtes (UEFN finit d'ouvrir la partie).
const APRES_LANCEMENT: Duration = Duration::from_secs(10);

fn maintenant_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Temps restant avant que le relais puisse de nouveau parler à UEFN (lancement de session en cours).
pub fn calme_restant() -> Option<Duration> {
    let fin = CALME_JUSQUA.load(Ordering::SeqCst);
    let now = maintenant_ms();
    (fin > now).then(|| Duration::from_millis(fin - now))
}

fn calme_pendant(d: Duration) {
    CALME_JUSQUA.store(maintenant_ms() + d.as_millis() as u64, Ordering::SeqCst);
}

/// Erreur de connexion pendant le lancement : UEFN s'est fermé (ou a planté) sous la requête.
fn uefn_tombe(e: &anyhow::Error) -> bool {
    let t = format!("{e:#}").to_lowercase();
    [
        "error sending request",
        "connection",
        "10054",
        "10061",
        "connexion",
    ]
    .iter()
    .any(|m| t.contains(m))
}

/// Toolsets décrits à chaque connexion (les autres ne le sont que par `pop-link diagnostic`).
const USEFUL_TOOLSETS: &[&str] = &[
    "python_scripting",
    "VerseToolset.VerseToolset",
    "SessionToolset",
    "DeviceToolset",
    "RevisionControl",
    "LevelToolset",
    "ActorToolset",
];

/// Outil attendu pour chaque rôle : (morceau du nom du toolset, nom de l'outil).
const KNOWN: &[(&str, &str, &str)] = &[
    ("python", "python_scripting", "execute_python"),
    ("compile", "verse", "BuildAll"),
    ("push", "session", "PushChanges"),
    ("session_status", "session", "GetSessionStatus"),
    ("session_start", "session", "StartSession"),
    ("session_stop", "session", "StopSession"),
    ("session_output", "session", "GetVerseOutput"),
    ("props_get", "device", "ListClassicDeviceOptions"),
    ("props_set", "device", "SetClassicDeviceOption"),
    ("verse_props_list", "device", "ListDeviceProperties"),
    ("verse_props_get", "device", "GetDeviceProperties"),
    ("verse_props_set", "device", "SetDeviceProperty"),
    ("checkin", "revision", "CheckIn"),
    ("lore_status", "revision", "GetRevisionControlStatus"),
];

pub struct Mcp {
    pub url: String,
    http: reqwest::Client,
    session: Option<String>,
    /// Outils utilisables. Pour un outil de toolset : `name` complet, `tool` (nom court) et `toolset`.
    pub tools: Vec<Value>,
    /// Tous les toolsets annoncés par UEFN (nom, description).
    pub toolsets: Vec<(String, String)>,
    pub overrides: HashMap<String, String>,
    next_id: u64,
    /// Cette instance lance la session : elle seule parle à UEFN pendant le calme (#803).
    lance: bool,
    /// Délai de la prochaine requête, à la place des 180 s du client.
    delai: Option<Duration>,
}

impl Mcp {
    pub fn new(url: String, overrides: HashMap<String, String>) -> Self {
        Self {
            url,
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(180))
                .build()
                .unwrap(),
            session: None,
            tools: vec![],
            toolsets: vec![],
            overrides,
            next_id: 1,
            lance: false,
            delai: None,
        }
    }

    async fn rpc(&mut self, method: &str, params: Value) -> Result<Value> {
        // Pendant le lancement d'une session, aucune autre requête vers UEFN (#803) : une courte attente si la fin
        // est proche, sinon un refus clair (rien n'est envoyé).
        if !self.lance {
            if let Some(r) = calme_restant() {
                if r > Duration::from_secs(15) {
                    bail!("UEFN lance la session de test : réessayez dans {} s (aucune requête pendant le lancement).", r.as_secs() + 1);
                }
                tokio::time::sleep(r).await;
            }
        }
        self.next_id += 1;
        let mut req = self.http.post(&self.url)
            .header("accept", "application/json, text/event-stream")
            .header("content-type", "application/json")
            .json(&json!({ "jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params }));
        if let Some(s) = &self.session {
            req = req.header("mcp-session-id", s);
        }
        if let Some(d) = self.delai {
            req = req.timeout(d);
        }
        let res = req.send().await?;
        if let Some(s) = res
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
        {
            self.session = Some(s.to_string());
        }
        let ctype = res
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let text = res.text().await?;
        // Réponse JSON directe ou flux SSE (lignes « data: »).
        let v: Value = if ctype.contains("event-stream") {
            text.lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok())
                .find(|v| v.get("id").is_some())
                .ok_or_else(|| anyhow!("réponse MCP vide"))?
        } else {
            serde_json::from_str(&text)?
        };
        if let Some(e) = v.get("error") {
            bail!("{}", e["message"].as_str().unwrap_or("erreur MCP"));
        }
        Ok(v["result"].clone())
    }

    pub async fn connect(&mut self) -> Result<()> {
        self.connect_with(false).await
    }

    /// `all` : décrit tous les toolsets (diagnostic), sinon seulement ceux dont POP se sert.
    pub async fn connect_with(&mut self, all: bool) -> Result<()> {
        // On repart de zéro : une connexion ratée (UEFN qui se ferme) ne doit pas laisser d'outils sans session,
        // sinon `alive` croit la connexion bonne à la réouverture et chaque appel est refusé (#4).
        self.session = None;
        self.tools.clear();
        self.toolsets.clear();
        self.rpc("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "pop-link", "version": "0.1.0" } })).await?;
        let _ = self
            .http
            .post(&self.url)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-session-id", self.session.clone().unwrap_or_default())
            .json(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .send()
            .await;
        let r = self.rpc("tools/list", json!({})).await?;
        let top = r["tools"].as_array().cloned().unwrap_or_default();
        let has = |n: &str| top.iter().any(|t| t["name"] == n);
        if !(has("call_tool") && has("list_toolsets") && has("describe_toolset")) {
            self.tools = top;
            self.toolsets.clear();
            return Ok(());
        }
        // Serveur à toolsets (UEFN) : on aplatit les outils des toolsets utiles.
        let mut tools: Vec<Value> = top
            .into_iter()
            .filter(|t| {
                !["call_tool", "list_toolsets", "describe_toolset"]
                    .contains(&t["name"].as_str().unwrap_or(""))
            })
            .collect();
        let listing = self.raw_call("list_toolsets", json!({})).await?;
        self.toolsets = parse_toolsets(&listing);
        let wanted: Vec<String> = self
            .toolsets
            .iter()
            .map(|(n, _)| n.clone())
            .filter(|n| {
                all || USEFUL_TOOLSETS.iter().any(|w| n.contains(w))
                    || self
                        .overrides
                        .values()
                        .any(|o| o.starts_with(&format!("{n}.")))
            })
            .collect();
        for ts in wanted {
            let Ok(txt) = self
                .raw_call("describe_toolset", json!({ "toolset_name": ts }))
                .await
            else {
                continue;
            };
            let Ok(d) = serde_json::from_str::<Value>(&txt) else {
                continue;
            };
            for t in d["tools"].as_array().into_iter().flatten() {
                let full = t["name"].as_str().unwrap_or("").to_string();
                let short = full.rsplit('.').next().unwrap_or(&full).to_string();
                tools.push(json!({ "name": full, "tool": short, "toolset": ts, "description": t["description"], "inputSchema": t.get("inputSchema").or(t.get("input_schema")).cloned().unwrap_or(json!({})) }));
            }
        }
        self.tools = tools;
        Ok(())
    }

    /// Appel direct d'un outil de premier niveau ; renvoie le texte (erreur si `isError`).
    async fn raw_call(&mut self, name: &str, args: Value) -> Result<String> {
        let r = match self
            .rpc("tools/call", json!({ "name": name, "arguments": args }))
            .await
        {
            Ok(r) => r,
            Err(e) => {
                // Session MCP perdue (UEFN relancé) : la prochaine vérification refait la connexion complète.
                if e.to_string().contains("Mcp-Session-Id") {
                    self.tools.clear();
                    self.session = None;
                }
                return Err(e);
            }
        };
        let txt: String = r["content"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if r["isError"].as_bool() == Some(true) {
            bail!("{}", txt.trim());
        }
        Ok(txt)
    }

    pub async fn alive(&mut self) -> bool {
        if self.tools.is_empty() {
            return self.connect().await.is_ok();
        }
        if self.rpc("ping", json!({})).await.is_ok() {
            return true;
        }
        self.connect().await.is_ok()
    }

    /// Outil réel d'UEFN pour un rôle (nom imposé par la configuration, sinon nom connu).
    fn known(&self, role: &str) -> Option<Value> {
        if let Some(n) = self.overrides.get(role) {
            return self
                .tools
                .iter()
                .find(|t| t["name"] == n.as_str() || t["tool"] == n.as_str())
                .cloned();
        }
        let (_, ts, tool) = KNOWN.iter().find(|(r, _, _)| *r == role)?;
        self.tools
            .iter()
            .find(|t| {
                t["tool"] == *tool
                    && t["toolset"]
                        .as_str()
                        .map(|s| s.to_lowercase().contains(ts))
                        .unwrap_or(false)
            })
            .cloned()
    }

    /// Choisit l'outil pour un rôle (« python », « compile », « push »…) : nom réel d'UEFN d'abord,
    /// puis mots-clés pour les autres serveurs MCP.
    fn pick(&self, role: &str, words: &[&[&str]]) -> Option<Value> {
        if self.overrides.contains_key(role) || KNOWN.iter().any(|(r, _, _)| *r == role) {
            if let Some(t) = self.known(role) {
                return Some(t);
            }
            if self.overrides.contains_key(role) || !self.toolsets.is_empty() {
                return None;
            }
        }
        // Les outils de lecture ne doivent jamais servir à écrire, et inversement.
        let (avoid, verb): (&[&str], &[&str]) = match role {
            "props_set" => (
                &["get", "list", "read", "describe"],
                &["set", "update", "write", "modify", "change"],
            ),
            "props_get" => (&["set", "update", "write", "modify"], &[]),
            _ => (&[], &[]),
        };
        self.tools
            .iter()
            .find(|t| {
                let n = t["name"].as_str().unwrap_or("").to_lowercase();
                words.iter().all(|alts| alts.iter().any(|w| n.contains(w)))
                    && !avoid.iter().any(|w| n.contains(w))
                    && (verb.is_empty() || verb.iter().any(|w| n.contains(w)))
            })
            .cloned()
    }

    /// Appelle un outil (de premier niveau, ou d'un toolset via `call_tool`).
    /// UEFN enveloppe les résultats dans `{"returnValue": …}` : on renvoie la valeur elle-même.
    async fn call_tool(&mut self, tool: &Value, args: Value) -> Result<String> {
        let txt = match tool["toolset"].as_str() {
            Some(ts) => {
                let (ts, short) = (
                    ts.to_string(),
                    tool["tool"].as_str().unwrap_or("").to_string(),
                );
                self.raw_call(
                    "call_tool",
                    json!({ "toolset_name": ts, "tool_name": short, "arguments": args }),
                )
                .await?
            }
            None => {
                self.raw_call(tool["name"].as_str().unwrap_or(""), args)
                    .await?
            }
        };
        Ok(unwrap_return(&txt))
    }

    /// Exécute un script Python dans l'éditeur (Python Editor Scripting doit être activé).
    pub async fn python(&mut self, code: &str) -> Result<String> {
        let t = self.pick("python", &[&["python"], &["exec", "run"]]).ok_or_else(|| anyhow!("Aucun outil Python dans UEFN : activez « Enable Project Python Scripts » et démarrez le serveur MCP."))?;
        // UEFN : `script: { content, language }` ; autres serveurs : un simple champ texte.
        let args = if t["inputSchema"]["properties"]["script"]["type"] == "object" {
            json!({ "script": { "content": code, "language": "Python" } })
        } else {
            json!({ first_string_prop(&t).unwrap_or_else(|| "code".into()): code })
        };
        self.call_tool(&t, args).await
    }

    /// Outils d'appareils d'UEFN (DeviceToolset) disponibles.
    fn device_tools(&self) -> bool {
        self.known("props_set").is_some() || self.known("verse_props_set").is_some()
    }

    /// Catalogue des appareils de la version d'UEFN ouverte (#119).
    pub async fn device_catalog(&mut self) -> Result<Value> {
        let out = self.python(PY_CATALOG).await?;
        let line = out
            .lines()
            .rev()
            .find(|l| l.trim_start().starts_with('{'))
            .ok_or_else(|| anyhow!("catalogue des appareils illisible"))?;
        Ok(serde_json::from_str(line.trim())?)
    }

    pub async fn list_actors(&mut self) -> Result<Vec<Value>> {
        let out = self.python(&format!("{PY_FICHE}{PY_LIST}")).await?;
        let line = out
            .lines()
            .rev()
            .find(|l| l.trim_start().starts_with('['))
            .ok_or_else(|| anyhow!("liste d'acteurs illisible"))?;
        Ok(serde_json::from_str(line.trim())?)
    }

    /// Fiches des acteurs `ids` seulement (#686), et les identifiants qui ne sont plus dans le niveau.
    pub async fn list_ids(&mut self, ids: &[String]) -> Result<(Vec<Value>, Vec<String>)> {
        if ids.is_empty() {
            return Ok((vec![], vec![]));
        }
        let code = format!(
            "{PY_FICHE}\nIDS = {}\n{PY_IDS}",
            serde_json::to_string(ids)?
        );
        let out = self.python(&code).await?;
        let v: Value = out
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("IDS="))
            .and_then(|l| serde_json::from_str(l).ok())
            .ok_or_else(|| anyhow!("liste d'acteurs illisible"))?;
        let ids = |k: &str| -> Vec<String> {
            v[k].as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        };
        Ok((
            v["actors"].as_array().cloned().unwrap_or_default(),
            ids("missing"),
        ))
    }

    pub async fn patch(&mut self, patches: &Value) -> Result<()> {
        // Options d'appareils : DeviceToolset d'UEFN quand il existe, sinon outil trouvé par mots-clés, sinon Python.
        let mut patches = patches.clone();
        if self.device_tools() {
            let mut classes: HashMap<String, String> = HashMap::new();
            // Classes des seuls acteurs modifiés (#686), pas de tout le niveau.
            if let Ok((list, _)) = self.list_ids(&ids_des(&patches)).await {
                for a in list {
                    classes.insert(
                        a["id"].as_str().unwrap_or("").into(),
                        a["class"].as_str().unwrap_or("").to_lowercase(),
                    );
                }
            }
            for p in patches.as_array_mut().into_iter().flatten() {
                let id = p["id"].as_str().unwrap_or("").to_string();
                for key in ["options", "props"] {
                    let Some(m) = p["changes"][key].as_object().cloned() else {
                        continue;
                    };
                    let verse = key == "props"
                        || classes
                            .get(&id)
                            .map(|c| c.contains("verse") || c.contains("scriptdevice"))
                            .unwrap_or(false);
                    for (k, v) in &m {
                        // Un appareil Verse a ses réglages @editable et aussi des options classiques
                        // (« Enabled at Game Start »…) : on tente le réglage Verse, puis l'option classique.
                        let mut err = None;
                        if verse {
                            if let Some(t) = self.known("verse_props_set") {
                                match self.call_tool(&t, json!({ "device": { "refPath": id }, "propertyName": k, "value": serde_json::to_string(v)? })).await {
                                    Ok(_) => continue,
                                    Err(e) => err = Some(e),
                                }
                            }
                        }
                        let t = self
                            .known("props_set")
                            .ok_or_else(|| anyhow!("UEFN n'expose pas SetClassicDeviceOption."))?;
                        let val = v
                            .as_str()
                            .map(String::from)
                            .unwrap_or_else(|| v.to_string());
                        if let Err(e) = self.call_tool(&t, json!({ "devicePath": { "refPath": id }, "optionName": k, "value": val })).await {
                            bail!("option {k} : {}", err.map(|x| format!("{x} ; {e}")).unwrap_or_else(|| e.to_string()));
                        }
                    }
                    p["changes"].as_object_mut().unwrap().remove(key);
                }
            }
        } else if let Some(t) = self.pick(
            "props_set",
            &[
                &["propert", "editable", "option"],
                &["set", "update", "edit", "write"],
            ],
        ) {
            let mut names: HashMap<String, String> = HashMap::new();
            if let Ok((list, _)) = self.list_ids(&ids_des(&patches)).await {
                for a in list {
                    names.insert(
                        a["id"].as_str().unwrap_or("").into(),
                        a["name"].as_str().unwrap_or("").into(),
                    );
                }
            }
            for p in patches.as_array_mut().into_iter().flatten() {
                let id = p["id"].as_str().unwrap_or("").to_string();
                let name = names.get(&id).cloned().unwrap_or_default();
                for key in ["options", "props"] {
                    if let Some(m) = p["changes"][key].as_object().cloned() {
                        for (k, v) in &m {
                            self.call_tool(&t, Self::fill_args(&t, &id, &name, Some((k, v))))
                                .await
                                .map_err(|e| anyhow!("option {k} : {e}"))?;
                        }
                        p["changes"].as_object_mut().unwrap().remove(key);
                    }
                }
            }
        }
        let patches = &patches;
        let code = format!(
            "import json\nPATCHES = json.loads({})\n{}",
            serde_json::to_string(&serde_json::to_string(patches)?)?,
            PY_PATCH
        );
        let out = self.python(&code).await?;
        if let Some(f) = out.lines().find_map(|l| l.strip_prefix("FAILED=")) {
            bail!("UEFN a refusé ces options : {}", f.replace('|', " ; "));
        }
        Ok(())
    }

    /// Pose un appareil et rend l'identifiant de l'acteur créé.
    pub async fn spawn(&mut self, args: &Value) -> Result<String> {
        let code = format!(
            "{PY_POSER}\nARGS = {}\n{PY_SPAWN}",
            serde_json::to_string(&args.to_string())?
        );
        let out = self.python(&code).await?;
        out.lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("SPAWNED=").map(String::from))
            .ok_or_else(|| anyhow!("UEFN n'a pas confirmé la pose : {}", out.trim()))
    }

    /// Pose tout un lot d'appareils en un seul appel Python (#686) : identifiants créés et leurs fiches. En cas d'échec,
    /// rien ne reste posé et l'erreur donne le numéro de l'élément fautif.
    pub async fn spawn_lot(&mut self, items: &Value) -> Result<(Vec<String>, Vec<Value>)> {
        let code = format!(
            "{PY_FICHE}\n{PY_POSER}\nITEMS = json.loads({})\n{PY_LOT}",
            serde_json::to_string(&items.to_string())?
        );
        let out = self.python(&code).await?;
        if let Some(e) = out.lines().find_map(|l| l.trim().strip_prefix("ECHEC=")) {
            let (n, msg) = e.split_once('|').unwrap_or(("?", e));
            bail!("arrêté à l'élément {n} : {msg} (rien n'est resté posé)");
        }
        let v: Value = out
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("LOT="))
            .and_then(|l| serde_json::from_str(l).ok())
            .ok_or_else(|| anyhow!("UEFN n'a pas confirmé la pose : {}", out.trim()))?;
        let ids = v["ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(String::from))
            .collect();
        Ok((ids, v["actors"].as_array().cloned().unwrap_or_default()))
    }

    /// Pose un mesh (#148) : forme de base ou mesh du projet, avec échelle ; rend l'identifiant de l'acteur créé.
    pub async fn spawn_mesh(&mut self, args: &Value) -> Result<String> {
        let code = format!(
            "ARGS = {}
{PY_MESH_FN}
{PY_MESH}",
            serde_json::to_string(&args.to_string())?
        );
        let out = self.python(&code).await?;
        out.lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("SPAWNED=").map(String::from))
            .ok_or_else(|| anyhow!("UEFN n'a pas confirmé la pose du mesh : {}", out.trim()))
    }

    /// Pose tout un lot de meshes colorés en un seul appel Python (#816) : identifiants créés et leurs fiches. En cas
    /// d'échec, rien ne reste posé et l'erreur donne le numéro de l'élément fautif.
    pub async fn spawn_mesh_lot(&mut self, items: &Value) -> Result<(Vec<String>, Vec<Value>)> {
        let code = format!(
            "{PY_FICHE}
{PY_MESH_FN}
ITEMS = json.loads({})
{PY_MESH_LOT}",
            serde_json::to_string(&items.to_string())?
        );
        let out = self.python(&code).await?;
        if let Some(e) = out.lines().find_map(|l| l.trim().strip_prefix("ECHEC=")) {
            let (n, msg) = e.split_once('|').unwrap_or(("?", e));
            bail!("arrêté au bloc {n} : {msg} (rien n'est resté posé)");
        }
        let v: Value = out
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("LOT="))
            .and_then(|l| serde_json::from_str(l).ok())
            .ok_or_else(|| anyhow!("UEFN n'a pas confirmé la pose : {}", out.trim()))?;
        let ids = v["ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(String::from))
            .collect();
        Ok((ids, v["actors"].as_array().cloned().unwrap_or_default()))
    }

    /// Réglages de l'île (#148) : l'appareil « Réglages de l'île » du niveau et ses options (valeurs permises comprises).
    pub async fn island_settings(&mut self) -> Result<(String, Value)> {
        let out = self.python(PY_ISLAND).await?;
        let id = out
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("ISLAND=").map(String::from))
            .ok_or_else(|| anyhow!("Aucun appareil « Réglages de l'île » dans le niveau."))?;
        let t = self.known("props_get").ok_or_else(|| {
            anyhow!("UEFN n'expose pas l'outil des options d'appareils (ListClassicDeviceOptions).")
        })?;
        let txt = self
            .call_tool(&t, json!({ "devicePath": { "refPath": id } }))
            .await?;
        let list: Value = serde_json::from_str(txt.trim()).map_err(|_| {
            anyhow!(
                "réponse illisible : {}",
                txt.chars().take(200).collect::<String>()
            )
        })?;
        Ok((id, list))
    }

    /// Photo de l'île depuis une caméra (#306) : rend le PNG. La vue de l'éditeur est toujours remise comme avant,
    /// même si la capture échoue.
    pub async fn capture(
        &mut self,
        location: &Value,
        rotation: &Value,
        w: u32,
        h: u32,
    ) -> Result<Vec<u8>> {
        let file = std::env::temp_dir().join(format!(
            "pop_capture_{}.png",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_millis()
        ));
        let f = file.to_string_lossy().replace('\\', "/");
        let args = json!({ "location": location, "rotation": rotation, "width": w, "height": h, "file": f }).to_string();
        let out = self
            .python(&format!(
                "ARGS = {}\n{}",
                serde_json::to_string(&args)?,
                PY_CAPTURE
            ))
            .await?;
        let avant = out
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("CAPTURE=").map(String::from))
            .ok_or_else(|| anyhow!("UEFN n'a pas lancé la capture : {}", out.trim()))?;
        // Attendre le fichier (capture asynchrone), 60 s au plus, et qu'il ne grossisse plus.
        let mut taille = 0;
        let mut png = Err(anyhow!("aucune image produite par UEFN en 60 s"));
        // La photo de secours (#715) peut recevoir une extension de plus, ajoutée par UEFN à l'export.
        let double = std::path::PathBuf::from(format!("{}.png", file.display()));
        for _ in 0..120 {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let vu = if std::fs::metadata(&file).is_ok() {
                &file
            } else {
                &double
            };
            let n = std::fs::metadata(vu).map(|m| m.len()).unwrap_or(0);
            if n > 0 && n == taille {
                png = std::fs::read(vu).map_err(anyhow::Error::from);
                break;
            }
            taille = n;
        }
        let fin = self
            .python(&format!(
                "ARGS = {}\n{}",
                serde_json::to_string(&avant)?,
                PY_CAPTURE_FIN
            ))
            .await;
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&double);
        let png = png?;
        fin?;
        if !png.starts_with(b"\x89PNG") {
            bail!("le fichier produit par UEFN n'est pas une image PNG");
        }
        Ok(png)
    }

    /// Importe `file` (fichier sur ce PC) dans le dossier `folder` du projet ; rend les chemins des assets créés.
    /// Une texture `T_*.png` d'un modèle Blender (#972) déjà créée par l'import de son FBX n'est pas réimportée.
    pub async fn import(&mut self, file: &str, folder: &str, project: &str) -> Result<Vec<String>> {
        let nom = file.rsplit(['/', '\\']).next().unwrap_or("");
        let deja = crate::blender::est_texture(nom);
        let args =
            json!({ "file": file, "folder": folder, "project": project, "deja": deja }).to_string();
        let code = format!("ARGS = {}\n{}", serde_json::to_string(&args)?, PY_IMPORT);
        let out = self.python(&code).await?;
        let line = out
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("IMPORTED=").map(String::from))
            .ok_or_else(|| anyhow!("UEFN n'a pas confirmé l'import : {}", out.trim()))?;
        Ok(serde_json::from_str(&line)?)
    }

    /// Retire des assets du projet s'ils ne sont pas utilisés.
    pub async fn delete_assets(&mut self, paths: &[String]) -> Result<()> {
        let args = serde_json::to_string(paths)?;
        let code = format!("ARGS = {}\n{}", serde_json::to_string(&args)?, PY_ASSET_DEL);
        // Le refus « utilisé » est un message pour l'humain : sans la trace Python d'UEFN.
        self.python(&code).await.map(|_| ()).map_err(|e| {
            let t = format!("{e:#}");
            match t.split_once("POP: ") {
                Some((_, m)) => anyhow!("{}", m.split("\nTraceback").next().unwrap_or(m).trim()),
                None => e,
            }
        })
    }

    pub async fn duplicate(&mut self, ids: &[String]) -> Result<Vec<String>> {
        let code = format!("IDS = {}\n{}", serde_json::to_string(ids)?, PY_DUP);
        let out = self.python(&code).await?;
        let line = out
            .lines()
            .rev()
            .find(|l| l.trim_start().starts_with('['))
            .unwrap_or("[]");
        Ok(serde_json::from_str(line.trim()).unwrap_or_default())
    }

    /// Sélectionne des acteurs dans UEFN et place la caméra dessus (« Voir dans l'Organiseur », #97).
    /// Ne modifie rien dans le niveau. Renvoie le nombre d'acteurs trouvés.
    pub async fn select(&mut self, ids: &[String]) -> Result<usize> {
        let code = format!("IDS = {}\n{}", serde_json::to_string(ids)?, PY_SELECT);
        let out = self.python(&code).await?;
        let n = out
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("SEL=").and_then(|x| x.parse().ok()))
            .unwrap_or(0);
        if n == 0 {
            bail!("Acteur introuvable dans le niveau ouvert dans UEFN.");
        }
        Ok(n)
    }

    /// Supprime des acteurs et renvoie leur sauvegarde (texte T3D, en base64) pour pouvoir les recréer.
    /// Une suppression faite par Python n'entre pas dans l'historique d'annulation d'UEFN : sans cette
    /// sauvegarde, elle serait définitive.
    pub async fn delete(&mut self, ids: &[String]) -> Result<String> {
        let code = format!("IDS = {}\n{}", serde_json::to_string(ids)?, PY_DEL);
        let out = self.python(&code).await?;
        let saved = out
            .lines()
            .find_map(|l| l.strip_prefix("T3D="))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if saved.is_empty() {
            bail!("UEFN n'a pas pu sauvegarder les acteurs avant suppression : rien n'a été supprimé.");
        }
        Ok(saved)
    }

    pub async fn save_level(&mut self) -> Result<()> {
        self.python("import unreal\nunreal.EditorLevelLibrary.save_current_level()\nprint('ok')")
            .await
            .map(|_| ())
    }

    pub async fn compile(&mut self) -> Result<Vec<Value>> {
        let t = self
            .pick("compile", &[&["verse"], &["compile", "build"]])
            .ok_or_else(|| anyhow!("Outil de compilation Verse introuvable dans UEFN."))?;
        let out = self
            .call_tool(&t, json!({}))
            .await
            .or_else(|e| Ok::<String, anyhow::Error>(e.to_string()))?;
        // UEFN (BuildAll) : liste JSON structurée ; sinon, lignes du journal de compilation.
        if let Ok(Value::Array(list)) = serde_json::from_str::<Value>(out.trim()) {
            return Ok(list.iter().map(build_diag).collect());
        }
        Ok(parse_diagnostics(&out))
    }

    /// Paquets modifiés non enregistrés d'UEFN (#785) : leur nombre, et parmi les acteurs `ids`, ceux dont le paquet
    /// n'est pas marqué comme modifié (perdus à la fermeture d'UEFN, #763). `None` si UEFN ne sait pas le dire.
    pub async fn marques(&mut self, ids: &[String]) -> Result<Option<Marques>> {
        let code = format!("IDS = {}\n{PY_SALE}", serde_json::to_string(ids)?);
        let out = self.python(&code).await?;
        Ok(lire_marques(&out))
    }

    /// Des changements enregistrés attendent un check-in Lore (`GetRevisionControlStatus`), `None` si inconnu.
    pub async fn lore_en_attente(&mut self) -> Option<bool> {
        let t = self.known("lore_status")?;
        let out = self.call_tool(&t, json!({})).await.ok()?;
        en_attente_lore(&out)
    }

    /// Archive dans Lore (ou le système de version du projet) via UEFN : enregistre tout, puis un check-in.
    pub async fn checkin(&mut self, message: &str) -> Result<()> {
        let t = self.known("checkin").ok_or_else(|| {
            anyhow!("UEFN n'expose pas l'archivage (ValkyrieRevisionControl.CheckIn).")
        })?;
        self.call_tool(&t, json!({ "description": message }))
            .await
            .map(|_| ())
    }

    pub fn can_checkin(&self) -> bool {
        self.known("checkin").is_some()
    }

    /// Recrée des acteurs supprimés à partir de leur sauvegarde (mêmes réglages, position, dossier, nom).
    /// Les acteurs recréés ont un nouvel identifiant interne : on renvoie la liste des nouveaux.
    pub async fn restore(&mut self, saved: &str, expected: usize) -> Result<Vec<String>> {
        if saved.is_empty() {
            bail!("Pas de sauvegarde pour cette suppression (faite avant cette version de pop-link) : elle ne peut pas être annulée.");
        }
        let code = format!("SAVED = {}\n{}", serde_json::to_string(saved)?, PY_RESTORE);
        let out = self.python(&code).await?;
        let line = out
            .lines()
            .rev()
            .find(|l| l.trim_start().starts_with('['))
            .ok_or_else(|| {
                anyhow!(
                    "UEFN n'a pas pu recréer les acteurs : {}",
                    out.chars().take(200).collect::<String>()
                )
            })?;
        let ids: Vec<String> = serde_json::from_str(line.trim())?;
        if ids.len() < expected {
            bail!(
                "UEFN n'a recréé que {} acteur(s) sur {expected}.",
                ids.len()
            );
        }
        Ok(ids)
    }

    /// Remplit les arguments d'un outil d'appareil d'après son schéma (acteur, propriété, valeur).
    fn fill_args(tool: &Value, id: &str, name: &str, prop: Option<(&str, &Value)>) -> Value {
        let mut args = json!({});
        let Some(props) = tool["inputSchema"]["properties"].as_object() else {
            return args;
        };
        for (k, sch) in props {
            let lk = k.to_lowercase();
            if lk.contains("value") {
                if let Some((_, v)) = prop {
                    args[k] = if sch["type"] == "string" && !v.is_string() {
                        json!(v.to_string())
                    } else {
                        v.clone()
                    }
                }
            } else if lk.contains("prop")
                || lk.contains("field")
                || lk == "name"
                    && prop.is_some()
                    && props.keys().any(|x| {
                        x.to_lowercase().contains("actor") || x.to_lowercase().contains("device")
                    })
            {
                if let Some((p, _)) = prop {
                    args[k] = json!(p)
                }
            } else if lk.contains("path")
                || lk.contains("actor")
                || lk.contains("device")
                || lk.contains("id")
                || lk.contains("target")
            {
                args[k] = json!(if lk.contains("label") || lk.contains("name") {
                    name
                } else {
                    id
                });
            } else if lk.contains("label") || lk == "name" {
                args[k] = json!(name);
            }
        }
        args
    }

    /// Options réelles d'un appareil (outil « Device » d'UEFN MCP).
    pub async fn device_props(&mut self, id: &str, name: &str) -> Result<Value> {
        if self.device_tools() {
            return self.device_props_uefn(id).await;
        }
        let t = self.pick("props_get", &[&["propert", "editable", "option"], &["get", "list", "read", "describe"]]).ok_or_else(|| anyhow!("UEFN n'expose pas d'outil pour lire les options des appareils (voir pop-link diagnostic)."))?;
        let out = self
            .call_tool(&t, Self::fill_args(&t, id, name, None))
            .await?;
        let start = out.find('{').ok_or_else(|| {
            anyhow!(
                "réponse illisible : {}",
                out.chars().take(200).collect::<String>()
            )
        })?;
        let v: Value = serde_json::from_str(out[start..].trim()).or_else(|_| {
            serde_json::from_str(&out[start..=out.rfind('}').unwrap_or(out.len() - 1)])
        })?;
        // Formes courantes : {props:{…}}, {properties:[{name,value}]}, ou directement {nom: valeur}.
        let obj = v
            .get("properties")
            .or(v.get("props"))
            .or(v.get("editables"))
            .cloned()
            .unwrap_or(v);
        Ok(match obj {
            Value::Array(list) => Value::Object(
                list.iter()
                    .filter_map(|p| {
                        Some((
                            p["name"].as_str().or(p["key"].as_str())?.to_string(),
                            p.get("value").cloned().unwrap_or(Value::Null),
                        ))
                    })
                    .collect(),
            ),
            Value::Object(m) => Value::Object(
                m.into_iter()
                    .filter(|(_, v)| !v.is_object() && !v.is_array())
                    .collect(),
            ),
            other => json!({ "valeur": other }),
        })
    }

    /// Plan vu du dessus dessiné à partir de l'emprise réelle des maillages et appareils du niveau.
    pub async fn topview(&mut self) -> Result<(String, Value)> {
        let out = self.python(PY_BOUNDS).await?;
        let line = out
            .lines()
            .rev()
            .find(|l| l.trim_start().starts_with('['))
            .ok_or_else(|| anyhow!("emprises illisibles"))?;
        let items: Vec<Value> = serde_json::from_str(line.trim())?;
        Ok(plan_svg(&items))
    }

    /// Options d'un appareil via le DeviceToolset : options classiques, plus réglages @editable s'il s'agit d'un appareil Verse.
    async fn device_props_uefn(&mut self, id: &str) -> Result<Value> {
        let mut out = serde_json::Map::new();
        let mut ok = false;
        let mut first_err = None;
        if let Some(t) = self.known("props_get") {
            match self
                .call_tool(&t, json!({ "devicePath": { "refPath": id } }))
                .await
            {
                Ok(txt) => {
                    let list: Value = serde_json::from_str(txt.trim()).map_err(|_| {
                        anyhow!(
                            "réponse illisible : {}",
                            txt.chars().take(200).collect::<String>()
                        )
                    })?;
                    for o in list.as_array().into_iter().flatten() {
                        if let Some(n) = o["name"].as_str() {
                            out.insert(
                                n.to_string(),
                                o.get("currentValue").cloned().unwrap_or(Value::Null),
                            );
                        }
                    }
                    ok = true;
                }
                Err(e) => first_err = Some(e),
            }
        }
        if let (Some(list), Some(get)) = (
            self.known("verse_props_list"),
            self.known("verse_props_get"),
        ) {
            let dev = json!({ "refPath": id });
            if let Ok(schema) = self.call_tool(&list, json!({ "device": dev })).await {
                ok = true;
                // Schéma de propriétés JSON (vide quand l'appareil n'a aucun réglage @editable).
                let s: Value = serde_json::from_str(schema.trim()).unwrap_or(Value::Null);
                let props = s.get("properties").cloned().unwrap_or(s);
                let names: Vec<String> = match &props {
                    Value::Object(m) => m.keys().cloned().collect(),
                    Value::Array(a) => a
                        .iter()
                        .filter_map(|p| p["name"].as_str().map(String::from))
                        .collect(),
                    _ => vec![],
                };
                if !names.is_empty() {
                    let txt = self
                        .call_tool(&get, json!({ "device": dev, "propertyNames": names }))
                        .await?;
                    match serde_json::from_str::<Value>(txt.trim()) {
                        Ok(Value::Array(list)) => {
                            for p in list {
                                if let Some(n) = p["name"].as_str().or(p["propertyName"].as_str()) {
                                    out.insert(
                                        n.to_string(),
                                        p.get("value").cloned().unwrap_or(Value::Null),
                                    );
                                }
                            }
                        }
                        Ok(Value::Object(m)) => out.extend(
                            m.get("properties")
                                .and_then(|p| p.as_object())
                                .cloned()
                                .unwrap_or(m),
                        ),
                        _ => {
                            out.insert("valeur".into(), json!(txt));
                        }
                    }
                }
            }
        }
        if !ok {
            return Err(first_err.unwrap_or_else(|| anyhow!("UEFN n'expose pas d'outil pour lire les options des appareils (voir pop-link diagnostic).")));
        }
        Ok(Value::Object(out))
    }

    /// Outils retenus pour chaque rôle (affiché dans le diagnostic et dans POP).
    /// Outil de session d'UEFN (`SessionToolset`) : démarrer, arrêter, lire la sortie Verse (#82).
    /// Le résultat est rendu en JSON quand UEFN en renvoie, sinon en texte.
    pub async fn session(&mut self, role: &str, args: Value) -> Result<Value> {
        let t = self.known(role).ok_or_else(|| {
            anyhow!("Outil de session introuvable dans UEFN ({role}) : vérifiez avec « pop-link diagnostic ».")
        })?;
        let out = self.call_tool(&t, args).await?;
        Ok(serde_json::from_str(&out).unwrap_or(Value::String(out)))
    }

    /// Démarre la session de test sans risque connu (#803) : jamais deux fois (lancement en cours ou session déjà
    /// connectée), délai assez long pour une grosse map, et aucune autre requête du relais vers UEFN pendant
    /// le lancement (StartSession bloque l'éditeur ; un ping ou un script Python au même moment est le suspect
    /// principal du plantage vu sur GrassCutter le 29/11/2026, non vérifié).
    pub async fn start_session(&mut self) -> Result<Value> {
        if let Some(r) = calme_restant() {
            return Ok(
                json!({ "already": true, "message": format!("Lancement de la session déjà en cours : attendez (environ {} s au plus), puis lisez session_output. Ne relancez pas start_session.", r.as_secs() + 1) }),
            );
        }
        let t = self.known("session_start").ok_or_else(|| {
            anyhow!("Outil de session introuvable dans UEFN (session_start) : vérifiez avec « pop-link diagnostic ».")
        })?;
        if let Some(s) = self.known("session_status") {
            let st = self.call_tool(&s, json!({})).await?;
            if session_connectee(&st) {
                return Ok(
                    json!({ "already": true, "status": st.trim(), "message": "La session de test tourne déjà : rien n'est relancé. Après une modification : push_to_session ; pour lire les Print : session_output." }),
                );
            }
        }
        calme_pendant(DELAI_LANCEMENT + APRES_LANCEMENT);
        self.lance = true;
        self.delai = Some(DELAI_LANCEMENT);
        let r = self.call_tool(&t, json!({})).await;
        self.lance = false;
        self.delai = None;
        match r {
            Ok(out) => {
                calme_pendant(APRES_LANCEMENT);
                Ok(serde_json::from_str(&out).unwrap_or(Value::String(out)))
            }
            Err(e) => {
                CALME_JUSQUA.store(0, Ordering::SeqCst);
                if uefn_tombe(&e) {
                    // La session MCP est perdue avec UEFN : la prochaine vérification refait la connexion.
                    self.tools.clear();
                    self.session = None;
                    bail!("UEFN s'est fermé pendant le lancement de la session de test ({e:#}). Rouvrez le projet ; avant de relancer par un agent, lancez la session une fois depuis UEFN (bouton « Lancer la session ») pour voir si le plantage vient de la map.");
                }
                Err(e)
            }
        }
    }

    pub fn roles(&self) -> Value {
        let name = |t: Option<Value>| {
            t.and_then(|t| t["name"].as_str().map(String::from))
                .unwrap_or_else(|| "introuvable".into())
        };
        json!({
            "python": name(self.pick("python", &[&["python"], &["exec", "run"]])),
            "compile": name(self.pick("compile", &[&["verse"], &["compile", "build"]])),
            "push": name(self.pick("push", &[&["session"], &["push", "update", "verse", "apply"]])),
            "props_get": name(self.pick("props_get", &[&["propert", "editable", "option"], &["get", "list", "read", "describe"]])),
            "props_set": name(self.pick("props_set", &[&["propert", "editable", "option"], &["set", "update", "edit", "write"]])),
            "checkin": name(self.known("checkin")),
        })
    }

    /// `verse_only` : seul le Verse a changé, UEFN saute la recuisson des assets (bien plus rapide).
    pub async fn push_session(&mut self, verse_only: bool) -> Result<()> {
        let t = self
            .pick(
                "push",
                &[&["session"], &["push", "update", "verse", "apply"]],
            )
            .ok_or_else(|| {
                anyhow!("Outil de session introuvable : lancez une session de test dans UEFN.")
            })?;
        if let Some(s) = self.known("session_status") {
            let st = self.call_tool(&s, json!({})).await.unwrap_or_default();
            if st.trim().eq_ignore_ascii_case("disconnected") {
                bail!("Aucune session de test en cours : lancez-en une dans UEFN (Lancer la session), puis renvoyez.");
            }
        }
        self.call_tool(&t, json!({ "bVerseOnly": verse_only }))
            .await
            .map(|_| ())
    }
}

/// `GetSessionStatus` : « Connected » (session en cours), « Disconnected » sinon.
fn session_connectee(status: &str) -> bool {
    let s = status.to_lowercase();
    s.contains("connected") && !s.contains("disconnected")
}

/// Adresse du serveur MCP : configuration, sinon le .mcp.json généré par UEFN (« Generate Client Config »), sinon le port par défaut.
pub fn find_url(configured: Option<&str>, project: &std::path::Path) -> String {
    if let Some(u) = configured {
        return u.to_string();
    }
    let mut candidates = vec![project.join(".mcp.json")];
    for base in [
        "C:/Program Files/Epic Games/Fortnite/FortniteGame",
        "D:/Epic Games/Fortnite/FortniteGame",
        "C:/Program Files (x86)/Epic Games/Fortnite/FortniteGame",
    ] {
        candidates.push(std::path::PathBuf::from(base).join(".mcp.json"));
    }
    for c in candidates {
        let Ok(s) = std::fs::read_to_string(&c) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&s) else {
            continue;
        };
        if let Some(servers) = v["mcpServers"].as_object() {
            for (_, sv) in servers {
                if let Some(u) = sv["url"].as_str().or(sv["serverUrl"].as_str()) {
                    return u.to_string();
                }
            }
        }
    }
    "http://127.0.0.1:8000/mcp".into()
}

fn plan_svg(items: &[Value]) -> (String, Value) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for it in items {
        let (cx, cy, ex, ey) = (
            it["x"].as_f64().unwrap_or(0.0),
            it["y"].as_f64().unwrap_or(0.0),
            it["ex"].as_f64().unwrap_or(0.0),
            it["ey"].as_f64().unwrap_or(0.0),
        );
        x0 = x0.min(cx - ex);
        y0 = y0.min(cy - ey);
        x1 = x1.max(cx + ex);
        y1 = y1.max(cy + ey);
    }
    if items.is_empty() || x1 <= x0 {
        x0 = -5000.0;
        y0 = -5000.0;
        x1 = 5000.0;
        y1 = 5000.0
    }
    let m = ((x1 - x0).max(y1 - y0)) * 0.05;
    let (x0, y0, x1, y1) = (x0 - m, y0 - m, x1 + m, y1 + m);
    let w = 1200.0;
    let h = (w * (y1 - y0) / (x1 - x0)).round().max(200.0);
    let sx = |x: f64| (x - x0) / (x1 - x0) * w;
    let sy = |y: f64| (y - y0) / (y1 - y0) * h;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect width="100%" height="100%" fill="#2e3b2c"/>"##
    );
    let mut sorted: Vec<&Value> = items.iter().collect();
    sorted.sort_by(|a, b| {
        (b["ex"].as_f64().unwrap_or(0.0) * b["ey"].as_f64().unwrap_or(0.0))
            .partial_cmp(&(a["ex"].as_f64().unwrap_or(0.0) * a["ey"].as_f64().unwrap_or(0.0)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for it in sorted {
        let (cx, cy, ex, ey) = (
            it["x"].as_f64().unwrap_or(0.0),
            it["y"].as_f64().unwrap_or(0.0),
            it["ex"].as_f64().unwrap_or(0.0),
            it["ey"].as_f64().unwrap_or(0.0),
        );
        let z = it["top"].as_f64().unwrap_or(0.0);
        let shade = (90.0 + (z / 30.0).clamp(-40.0, 120.0)) as u8;
        let fill = if it["kind"] == "landscape" {
            "#3d5236".to_string()
        } else {
            format!("rgb({shade},{shade},{})", shade.saturating_sub(8))
        };
        svg += &format!(
            r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="{fill}" fill-opacity="0.85" stroke="#000" stroke-opacity="0.25"/>"##,
            sx(cx - ex),
            sy(cy - ey),
            (sx(cx + ex) - sx(cx - ex)).max(1.0),
            (sy(cy + ey) - sy(cy - ey)).max(1.0)
        );
    }
    svg += "</svg>";
    use base64::Engine;
    (
        format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(svg)
        ),
        json!({ "x0": x0, "y0": y0, "x1": x1, "y1": y1 }),
    )
}

/// Liste « - Nom.Du.Toolset: description » renvoyée par `list_toolsets`.
/// Résultat de `PY_SALE` (#785).
#[derive(Debug, PartialEq)]
pub struct Marques {
    /// Paquets modifiés non enregistrés (niveau et contenu).
    pub count: usize,
    /// Acteurs changés dont le paquet n'est pas marqué : (identifiant, nom affiché).
    pub unmarked: Vec<(String, String)>,
}

fn lire_marques(out: &str) -> Option<Marques> {
    let v: Value = out
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("SALE="))
        .and_then(|l| serde_json::from_str(l).ok())?;
    let count = v["count"].as_u64()? as usize;
    let unmarked = v["unmarked"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            Some((
                x[0].as_str()?.to_string(),
                x[1].as_str().unwrap_or("").to_string(),
            ))
        })
        .collect();
    Some(Marques { count, unmarked })
}

/// `bHasChangesToCheckIn` de `GetRevisionControlStatus`.
fn en_attente_lore(out: &str) -> Option<bool> {
    let c: String = out
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    if c.contains("\"bhaschangestocheckin\":true") {
        Some(true)
    } else if c.contains("\"bhaschangestocheckin\":false") {
        Some(false)
    } else {
        None
    }
}

/// Message d'échec d'une action dont des acteurs changés ne sont pas marqués comme modifiés (#785).
pub fn message_non_marques(unmarked: &[(String, String)]) -> String {
    let noms: Vec<&str> = unmarked
        .iter()
        .take(5)
        .map(|(id, nom)| {
            if nom.is_empty() {
                id.rsplit('.').next().unwrap_or(id)
            } else {
                nom.as_str()
            }
        })
        .collect();
    let reste = if unmarked.len() > 5 {
        format!(" et {} autres", unmarked.len() - 5)
    } else {
        String::new()
    };
    format!(
        "UEFN n'a pas marqué comme modifié {} acteur(s) changé(s) par cette action ({}{reste}) : le changement se voit dans l'éditeur, mais Ctrl+S, le check-in Lore et l'envoi en session l'ignorent, et il sera perdu à la fermeture d'UEFN. Refaites ce changement à la main dans UEFN (ou annulez-le), puis enregistrez.",
        unmarked.len(),
        noms.join(", ")
    )
}

fn parse_toolsets(txt: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for l in txt.lines() {
        if let Some(rest) = l.strip_prefix("- ") {
            if let Some((n, d)) = rest.split_once(':') {
                if !n.is_empty() && !n.contains(' ') {
                    out.push((n.to_string(), d.trim().to_string()));
                    continue;
                }
            }
        }
        // Description sur plusieurs lignes.
        if let Some(last) = out.last_mut() {
            last.1.push(' ');
            last.1.push_str(l.trim());
        }
    }
    out
}

/// `{"returnValue": x}` → x (texte brut si c'est une chaîne, JSON sinon).
fn unwrap_return(txt: &str) -> String {
    match serde_json::from_str::<Value>(txt.trim()) {
        Ok(Value::Object(m)) if m.len() == 1 && m.contains_key("returnValue") => {
            match &m["returnValue"] {
                Value::String(s) => s.clone(),
                v => v.to_string(),
            }
        }
        _ => txt.to_string(),
    }
}

/// Diagnostic de BuildAll : chemin Verse `/<racine>/sous/x.verse`, lignes et colonnes comptées à partir de 0.
fn build_diag(d: &Value) -> Value {
    let verse_path = d["filePath"].as_str().unwrap_or("").to_string();
    // La racine du paquet Verse du projet correspond au dossier Content.
    let rel = verse_path
        .trim_start_matches('/')
        .split_once('/')
        .map(|(_, r)| format!("Content/{r}"))
        .unwrap_or_else(|| verse_path.clone());
    let sp = &d["span"];
    let severity = d["severity"].as_str().unwrap_or("error").to_lowercase();
    json!({
        "raw_path": rel, "path": rel, "verse_path": verse_path,
        "line": sp["startLine"].as_u64().unwrap_or(0) + 1, "col": sp["startCharacter"].as_u64().unwrap_or(0) + 1,
        "end_line": sp["endLine"].as_u64().unwrap_or(0) + 1, "end_col": sp["endCharacter"].as_u64().unwrap_or(0) + 1,
        "severity": if severity.contains("warn") { "warning" } else if severity.contains("info") || severity.contains("note") { "info" } else { "error" },
        "code": d["code"].as_i64().map(|c| c.to_string()).or_else(|| d["code"].as_str().map(String::from)).unwrap_or_default(),
        "message": d["message"].as_str().unwrap_or(""),
    })
}

fn first_string_prop(tool: &Value) -> Option<String> {
    let props = tool["inputSchema"]["properties"].as_object()?;
    for pref in ["code", "script", "python", "source", "command"] {
        if props.contains_key(pref) {
            return Some(pref.into());
        }
    }
    props
        .iter()
        .find(|(_, v)| v["type"] == "string")
        .map(|(k, _)| k.clone())
}

/// Lignes du type `C:/Projet/Content/a.verse(12,5, 12,20): Script error 3512: message`.
pub fn parse_diagnostics(out: &str) -> Vec<Value> {
    let mut d = vec![];
    for l in out.lines() {
        let Some(i) = l.find(".verse(") else { continue };
        let head = &l[..i + 6];
        // Retire le préfixe du journal (« LogSolarisIde: Error: ») : le chemin commence à la lettre de lecteur.
        let start = head
            .char_indices()
            .find(|&(k, c)| {
                c.is_ascii_alphabetic() && head[k + 1..].starts_with(":/")
                    || c.is_ascii_alphabetic() && head[k + 1..].starts_with(":\\")
            })
            .map(|x| x.0)
            .unwrap_or_else(|| head.rfind(": ").map(|k| k + 2).unwrap_or(0));
        let path_full = &head[start..];
        let rest = &l[i + 7..];
        let Some(close) = rest.find(')') else {
            continue;
        };
        let nums: Vec<usize> = rest[..close]
            .split(|c| c == ',' || c == ' ')
            .filter_map(|x| x.trim().parse().ok())
            .collect();
        let msg = rest[close + 1..].trim_start_matches(':').trim();
        let severity = if msg.to_lowercase().contains("warning") {
            "warning"
        } else {
            "error"
        };
        let code = msg
            .split_whitespace()
            .find_map(|w| w.trim_end_matches(':').parse::<u32>().ok())
            .map(|c| c.to_string())
            .unwrap_or_default();
        let message = msg
            .splitn(2, ':')
            .nth(1)
            .map(|m| m.trim())
            .filter(|m| !m.is_empty())
            .unwrap_or(msg);
        let path = path_full.replace('\\', "/");
        let path = path
            .find("/Content/")
            .map(|k| path[k + 1..].to_string())
            .unwrap_or(path);
        d.push(json!({ "raw_path": path_full.replace('\\', "/"), "path": path, "line": nums.first().copied().unwrap_or(1), "col": nums.get(1).copied().unwrap_or(1), "severity": severity, "code": code, "message": message }));
    }
    d
}

const PY_RESTORE: &str = r#"import unreal, json, base64
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
sel = unreal.get_editor_subsystem(unreal.LevelEditorSubsystem).get_selection_set()
world = unreal.get_editor_subsystem(unreal.UnrealEditorSubsystem).get_editor_world()
prev = sub.get_selected_level_actors()
before = set(a.get_path_name() for a in sub.get_all_level_actors())
unreal.TypedElementCommonActions().paste_elements_from_string(sel, world, unreal.TypedElementPasteOptions(), base64.b64decode(SAVED).decode('utf-8'))
sub.set_selected_level_actors(prev)
print(json.dumps([a.get_path_name() for a in sub.get_all_level_actors() if a.get_path_name() not in before]))
"#;

const PY_BOUNDS: &str = r#"import unreal, json
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
out = []
for a in sub.get_all_level_actors():
    cls = a.get_class().get_name()
    if cls in ('WorldSettings', 'Brush', 'DefaultPhysicsVolume', 'LevelBounds', 'SkyLight', 'DirectionalLight', 'ExponentialHeightFog', 'SkyAtmosphere', 'VolumetricCloud'): continue
    try:
        o, e = a.get_actor_bounds(False)
    except Exception:
        continue
    if e.x <= 1 and e.y <= 1: continue
    if e.x > 200000 or e.y > 200000: continue
    kind = 'landscape' if 'Landscape' in cls else 'actor'
    out.append({'x': o.x, 'y': o.y, 'ex': e.x, 'ey': e.y, 'top': o.z + e.z, 'kind': kind})
print(json.dumps(out[:6000]))
"#;

/// Catalogue des appareils créatifs (#119) : Blueprints dont le nom contient « Device » sous /Fortnite et /Game,
/// lus dans l'Asset Registry, avec la version du moteur pour ne relire qu'à chaque nouvelle version d'UEFN.
const PY_CATALOG: &str = r#"import unreal, json
ar = unreal.AssetRegistryHelpers.get_asset_registry()
out = []
for root in ('/Fortnite', '/Game'):
    try:
        f = unreal.ARFilter(package_paths=[root], recursive_paths=True, class_paths=[unreal.TopLevelAssetPath('/Script/Engine', 'Blueprint')])
    except Exception:
        f = unreal.ARFilter(package_paths=[root], recursive_paths=True, class_names=['Blueprint'])
    for d in ar.get_assets(f):
        n = str(d.asset_name)
        if 'device' not in n.lower(): continue
        pkg = str(d.package_name)
        out.append({'name': n, 'path': pkg + '.' + n, 'folder': pkg.rsplit('/', 1)[0]})
print(json.dumps({'version': unreal.SystemLibrary.get_engine_version(), 'devices': out[:8000]}))
"#;

/// Photo de l'île (#306), étape 1 : garde la vue de l'éditeur, passe en vue jeu (sans icônes ni aides), place la
/// caméra et demande la capture haute résolution. La capture est asynchrone : le fichier arrive aux images suivantes.
/// Sans vue 3D active dans UEFN (#715), `get_level_viewport_camera_info` rend None : photo de secours par une caméra
/// de capture posée le temps de la photo, rendue dans une texture et exportée en PNG (fichier écrit tout de suite).
const PY_CAPTURE: &str = r#"import unreal, json
A = json.loads(ARGS)
ues = unreal.get_editor_subsystem(unreal.UnrealEditorSubsystem)
les = unreal.get_editor_subsystem(unreal.LevelEditorSubsystem)
l, r = A['location'], A['rotation']
rot = unreal.Rotator(roll=r[2], pitch=r[0], yaw=r[1])
info = ues.get_level_viewport_camera_info()
if isinstance(info, tuple) and len(info) == 3: info = info[1:]
if isinstance(info, (tuple, list)) and len(info) == 2 and info[0] is not None and info[1] is not None:
    loc0, rot0 = info
    avant = {'loc': [loc0.x, loc0.y, loc0.z], 'rot': [rot0.pitch, rot0.yaw, rot0.roll], 'game': 1 if les.editor_get_game_view() else 0}
    ues.set_level_viewport_camera_info(unreal.Vector(l[0], l[1], l[2]), rot)
    les.editor_set_game_view(True)
    unreal.AutomationLibrary.take_high_res_screenshot(A['width'], A['height'], A['file'], None, False, False)
    print('CAPTURE=' + json.dumps(avant))
else:
    sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
    cam = None
    try:
        monde = ues.get_editor_world()
        cam = sub.spawn_actor_from_class(unreal.SceneCapture2D, unreal.Vector(l[0], l[1], l[2]), rot)
        comp = cam.get_editor_property('capture_component2d')
        rt = unreal.RenderingLibrary.create_render_target2d(monde, A['width'], A['height'], unreal.TextureRenderTargetFormat.RTF_RGBA8)
        comp.set_editor_property('texture_target', rt)
        comp.set_editor_property('capture_source', unreal.SceneCaptureSource.SCS_FINAL_COLOR_LDR)
        comp.capture_scene()
        d, n = A['file'].rsplit('/', 1)
        unreal.RenderingLibrary.export_render_target(monde, rt, d, n)
    except Exception as e:
        raise Exception("Aucune vue 3D du niveau n'est active dans UEFN et la photo de secours a échoué (" + str(e) + "). Dans UEFN : Fenêtre > Viewports > Viewport 1, cliquez une fois dans la vue, puis réessayez.")
    finally:
        if cam is not None:
            try: sub.destroy_actor(cam)
            except Exception: pass
    print('CAPTURE=' + json.dumps({'secours': 1}))
"#;

/// Photo de l'île (#306), étape 2 : remet la vue de l'éditeur comme avant la capture.
const PY_CAPTURE_FIN: &str = r#"import unreal, json
A = json.loads(ARGS)
# Photo de secours (#715) : la vue de l'éditeur n'a pas bougé, rien à remettre.
if not A.get('secours'):
    ues = unreal.get_editor_subsystem(unreal.UnrealEditorSubsystem)
    les = unreal.get_editor_subsystem(unreal.LevelEditorSubsystem)
    l, r = A['loc'], A['rot']
    ues.set_level_viewport_camera_info(unreal.Vector(l[0], l[1], l[2]), unreal.Rotator(roll=r[2], pitch=r[0], yaw=r[1]))
    les.editor_set_game_view(A['game'] == 1)
print('RESTORED')
"#;

/// Fiche d'un acteur pour l'Organiseur (#686 : partagée par la liste complète et la liste par identifiants).
pub(crate) const PY_FICHE: &str = r#"import unreal, json
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
def fiche(a):
    t = a.get_actor_transform(); l = t.translation; r = t.rotation.rotator(); s = t.scale3d
    cls = a.get_class().get_name()
    kind = 'verse_device' if 'verse' in cls.lower() else ('device' if 'device' in cls.lower() else ('mesh' if 'StaticMesh' in cls else 'prop'))
    vcls = ''
    if kind == 'verse_device':
        # La classe d'un appareil Verse posé est VerseDevice_C ; sa classe Verse est celle de l'objet « script ».
        try:
            sc = a.get_editor_property('script')
            if sc: vcls = sc.get_class().get_name()
        except Exception:
            pass
    tags = [str(x) for x in a.tags]
    # Bornes vues de dessus pour le plan 2D (#162) : centre et demi-tailles en cm.
    try:
        bo, be = a.get_actor_bounds(False)
        bounds = {'center': [bo.x, bo.y, bo.z], 'extent': [be.x, be.y, be.z]}
    except Exception:
        bounds = None
    try:
        for comp in a.get_components_by_class(unreal.ActorComponent):
            if 'TagMarkup' in comp.get_class().get_name():
                for t in comp.get_editor_property('tags') or []:
                    n = t.get_name() if hasattr(t, 'get_name') else str(t)
                    if n and n not in tags: tags.append(n)
    except Exception:
        pass
    return {'id': a.get_path_name(), 'name': a.get_actor_label(), 'type': kind, 'class': cls, 'verse_class': vcls, 'folder': str(a.get_folder_path()),
                'hidden': bool(a.is_temporarily_hidden_in_editor()), 'tags': tags, 'bounds': bounds,
                'transform': {'location': [l.x, l.y, l.z], 'rotation': [r.pitch, r.yaw, r.roll], 'scale': [s.x, s.y, s.z]},
                'options': {}, 'props': {}, 'events': []}
"#;

const PY_LIST: &str = r#"
print(json.dumps([fiche(a) for a in sub.get_all_level_actors()]))
"#;

/// Seulement les acteurs `IDS` (#686) : après une action, le relais ne renvoie que ce qui a changé, au lieu de tout le niveau.
const PY_IDS: &str = r#"
S = set(IDS)
vus = {}
for a in sub.get_all_level_actors():
    p = a.get_path_name()
    if p in S: vus[p] = fiche(a)
print('IDS=' + json.dumps({'actors': [vus[i] for i in IDS if i in vus], 'missing': [i for i in IDS if i not in vus]}))
"#;

/// Paquets modifiés (#785) : nombre de paquets du niveau et du contenu non enregistrés, et parmi les acteurs `IDS`,
/// ceux dont le paquet (paquet externe de l'acteur, sinon celui du niveau) n'est pas marqué comme modifié.
/// `SALE=null` si UEFN n'expose pas ces fonctions : on ne conclut rien.
const PY_SALE: &str = r#"
import unreal, json
U = unreal.EditorLoadingAndSavingUtils
paquets = None
for f in ('get_dirty_map_packages', 'get_dirty_content_packages'):
    try:
        l = list(getattr(U, f)())
        paquets = (paquets or []) + l
    except Exception:
        pass
if paquets is None:
    print('SALE=null')
else:
    noms = set()
    for p in paquets:
        try: noms.add(p.get_name())
        except Exception: pass
    non = []
    if IDS:
        S = set(IDS)
        sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
        for a in sub.get_all_level_actors():
            pth = a.get_path_name()
            if pth not in S: continue
            try:
                pk = a.get_package()
            except Exception:
                try: pk = a.get_outermost()
                except Exception: continue
            try:
                if pk.get_name() in noms: continue
            except Exception: continue
            try:
                if pk.is_dirty(): continue
            except Exception: pass
            non.append([pth, a.get_actor_label()])
    print('SALE=' + json.dumps({'count': len(noms), 'unmarked': non}))
"#;

const PY_PATCH: &str = r#"import unreal
# Sans modify(), un acteur changé par Python n'est pas marqué comme modifié : ni enregistré, ni archivé par Lore,
# ni envoyé en session, et perdu à la fermeture d'UEFN (#763, vérifié dans UEFN). Le composant racine porte la
# position, la rotation et l'échelle : il est marqué aussi, pour que l'annulation d'UEFN les retrouve.
def marquer(a):
    a.modify()
    try:
        rc = a.get_editor_property('root_component')
        if rc: rc.modify()
    except Exception: pass
FAILED = []
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
by_id = {a.get_path_name(): a for a in sub.get_all_level_actors()}
with unreal.ScopedEditorTransaction('POP'):
    for p in PATCHES:
        a = by_id.get(p['id'])
        if a is None: continue
        marquer(a)
        c = p['changes']
        if 'name' in c: a.set_actor_label(c['name'])
        if 'folder' in c: a.set_folder_path(c['folder'])
        if 'hidden' in c: a.set_is_temporarily_hidden_in_editor(bool(c['hidden']))
        if 'transform' in c:
            t = c['transform']
            a.set_actor_location(unreal.Vector(*t['location']), False, False)
            a.set_actor_rotation(unreal.Rotator(*t['rotation']), False)
            a.set_actor_scale3d(unreal.Vector(*t['scale']))
        if 'tags' in c: a.tags = [unreal.Name(x) for x in c['tags']]
        if 'events' in c: FAILED.append('liens d\'événements : réglez-les dans les options de l\'appareil (« Quand … envoyer un événement à »)')
        for k, v in list(c.get('options', {}).items()) + list(c.get('props', {}).items()):
            try: a.set_editor_property(k, v)
            except Exception as e: FAILED.append(k + ' : ' + str(e))
print('FAILED=' + '|'.join(FAILED) if FAILED else 'ok')
"#;

/// Pose un appareil (#81) : depuis un asset du Content Browser, ou sur le modèle d'un acteur du niveau (copie avec
/// ses réglages). Nom, dossier, position et rotation facultatifs ; rotation en [pitch, yaw, roll] comme la liste.
const PY_POSER: &str = r#"import unreal, json
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
def poser(A, modeles=None):
    if A.get('like'):
        src = [modeles[A['like']]] if modeles and A['like'] in modeles else [a for a in sub.get_all_level_actors() if a.get_path_name() == A['like']]
        if not src: raise Exception('Appareil modèle introuvable dans le niveau : ' + A['like'])
        act = sub.duplicate_actors(src, None, unreal.Vector(300, 0, 0))[0]
    else:
        obj = unreal.EditorAssetLibrary.load_asset(A['asset'])
        if obj is None: raise Exception('Asset introuvable : ' + A['asset'])
        act = sub.spawn_actor_from_object(obj, unreal.Vector(0, 0, 0), unreal.Rotator(0, 0, 0))
        if act is None: raise Exception('UEFN refuse de poser cet asset : ' + A['asset'])
    act.modify()  # #763 : enregistré avec sa position finale
    loc = A.get('location')
    if loc: act.set_actor_location(unreal.Vector(*loc), False, False)
    rot = A.get('rotation')
    if rot: act.set_actor_rotation(unreal.Rotator(roll=rot[2], pitch=rot[0], yaw=rot[1]), False)
    if A.get('name'): act.set_actor_label(A['name'])
    if A.get('folder'): act.set_folder_path(A['folder'])
    return act
"#;

const PY_SPAWN: &str = r#"
print('SPAWNED=' + poser(json.loads(ARGS)).get_path_name())
"#;

/// Blockout et dispersion (#686) : tous les éléments en un seul script, dans une transaction de l'éditeur. Tout ou
/// rien : si un élément échoue, ceux déjà posés sont retirés et le numéro de l'élément fautif est renvoyé. Les fiches
/// des acteurs posés repartent avec, sans relire le niveau.
const PY_LOT: &str = r#"
crees = []
modeles = {}
besoin = set(x['like'] for x in ITEMS if x.get('like'))
if besoin:
    for a in sub.get_all_level_actors():
        if a.get_path_name() in besoin: modeles[a.get_path_name()] = a
with unreal.ScopedEditorTransaction('POP blockout'):
    for n, A in enumerate(ITEMS, 1):
        try:
            crees.append(poser(A, modeles))
        except Exception as e:
            for a in crees:
                try: sub.destroy_actor(a)
                except Exception: pass
            print('ECHEC=' + str(n) + '|' + str(e))
            crees = None
            break
if crees is not None:
    print('LOT=' + json.dumps({'ids': [a.get_path_name() for a in crees], 'actors': [fiche(a) for a in crees]}))
"#;

/// Pose un mesh (#148) : le chemin doit désigner un StaticMesh (forme de base /Engine/BasicShapes/… ou mesh importé).
/// Position en cm, rotation [pitch, yaw, roll], échelle [x, y, z].
const PY_MESH_FN: &str = r#"import unreal, json
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
def poser_mesh(A):
    obj = unreal.EditorAssetLibrary.load_asset(A['mesh'])
    if obj is None: raise Exception('Mesh introuvable : ' + A['mesh'])
    if not isinstance(obj, unreal.StaticMesh): raise Exception("Ce n'est pas un mesh (StaticMesh) : " + A['mesh'] + ' ; pour un appareil, utilisez place_device.')
    act = sub.spawn_actor_from_object(obj, unreal.Vector(0, 0, 0), unreal.Rotator(0, 0, 0))
    if act is None: raise Exception('UEFN refuse de poser ce mesh : ' + A['mesh'])
    act.modify()  # #763 : enregistré avec sa position finale
    loc = A.get('location')
    if loc: act.set_actor_location(unreal.Vector(*loc), False, False)
    rot = A.get('rotation')
    if rot: act.set_actor_rotation(unreal.Rotator(roll=rot[2], pitch=rot[0], yaw=rot[1]), False)
    sc = A.get('scale')
    if sc: act.set_actor_scale3d(unreal.Vector(*sc))
    if A.get('name'): act.set_actor_label(A['name'])
    if A.get('folder'): act.set_folder_path(A['folder'])
    # Couleur de blockout (#667) : une instance de BasicShapeMaterial (paramètre Color) par couleur, créée une fois
    # dans /<projet>/POP/Blockout puis réutilisée ; l'annulation retire l'acteur, pas le matériau partagé.
    hx = A.get('color')
    if hx:
        try:
            w = unreal.EditorLevelLibrary.get_editor_world()
            dossier = '/' + w.get_path_name().split('/')[1] + '/POP/Blockout'
            nom = 'MI_Blockout_' + ''.join(c if c.isalnum() else '_' for c in (A.get('color_name') or hx).lstrip('#'))
            lib = unreal.EditorAssetLibrary
            mi, cree = None, False
            # Un matériau supprimé reste en mémoire jusqu'au ramasse-miettes et bloque son nom : on essaie alors _2, _3…
            for n in [nom] + [nom + '_' + str(k) for k in range(2, 10)]:
                chemin = dossier + '/' + n
                if lib.does_asset_exist(chemin):
                    mi = lib.load_asset(chemin)
                    if isinstance(mi, unreal.MaterialInstanceConstant): break
                    mi = None
                    continue
                mi = unreal.AssetToolsHelpers.get_asset_tools().create_asset(n, dossier, unreal.MaterialInstanceConstant, unreal.MaterialInstanceConstantFactoryNew())
                if mi is not None:
                    cree = True
                    break
            if mi is None: raise Exception('création du matériau refusée')
            # Un matériau sans parent (création interrompue) est réglé comme un neuf.
            if cree or mi.get_editor_property('parent') is None:
                mel = unreal.MaterialEditingLibrary
                mel.set_material_instance_parent(mi, lib.load_asset('/Engine/BasicShapes/BasicShapeMaterial'))
                lin = lambda v: v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
                r, g, b = (lin(int(hx[i:i + 2], 16) / 255.0) for i in (1, 3, 5))
                mel.set_material_instance_vector_parameter_value(mi, 'Color', unreal.LinearColor(r, g, b, 1.0))
                mel.update_material_instance(mi)
                lib.save_loaded_asset(mi)
            comp = act.get_component_by_class(unreal.StaticMeshComponent)
            for i in range(max(1, comp.get_num_materials())): comp.set_material(i, mi)
        except Exception as e:
            sub.destroy_actors([act])
            raise Exception('Couleur ' + hx + ' impossible à appliquer : ' + str(e))
    return act
"#;

/// Un mesh : la fonction, puis la pose de `ARGS`.
const PY_MESH: &str = r#"
A = json.loads(ARGS)
print('SPAWNED=' + poser_mesh(A).get_path_name())
"#;

/// Blockout d'après le plan (#816) : tout un lot de meshes colorés en un seul script, dans une transaction. Tout ou
/// rien : si un élément échoue, ceux déjà posés sont retirés et le numéro de l'élément fautif est renvoyé.
const PY_MESH_LOT: &str = r#"
crees = []
with unreal.ScopedEditorTransaction('POP blockout du plan'):
    for n, A in enumerate(ITEMS, 1):
        try:
            crees.append(poser_mesh(A))
        except Exception as e:
            for a in crees:
                try: sub.destroy_actor(a)
                except Exception: pass
            print('ECHEC=' + str(n) + '|' + str(e))
            crees = None
            break
if crees is not None:
    print('LOT=' + json.dumps({'ids': [a.get_path_name() for a in crees], 'actors': [fiche(a) for a in crees]}))
"#;

/// Trouve l'appareil « Réglages de l'île » du niveau (#148) : Device_ExperienceSettings_V2_UEFN_C dans UEFN 43.
const PY_ISLAND: &str = r#"import unreal
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
for a in sub.get_all_level_actors():
    c = a.get_class().get_name()
    if 'ExperienceSettings' in c or 'IslandSettings' in c:
        print('ISLAND=' + a.get_path_name())
        break
"#;

/// Importe un fichier dans le projet (#90) : AssetImportTask automatique, sans remplacer un asset existant.
const PY_IMPORT: &str = r#"import unreal, json, os
A = json.loads(ARGS)
folder = A.get('folder') or ''
if not folder:
    # Le contenu du projet est monté sous le nom du monde ouvert (souvent un identifiant), pas sous le nom du dossier.
    w = unreal.EditorLevelLibrary.get_editor_world()
    racine = w.get_path_name().split('/')[1] if w else ''
    folder = '/' + (racine or os.path.basename(os.path.normpath(A['project']))) + '/POP'
# Texture T_*.png d'un modèle (#972) : déjà créée par l'import du FBX (même nom, même dossier) → rien à faire.
deja = A.get('deja') and unreal.EditorAssetLibrary.does_asset_exist(folder.rstrip('/') + '/' + os.path.splitext(os.path.basename(A['file']))[0])
t = unreal.AssetImportTask()
t.set_editor_property('filename', A['file'])
t.set_editor_property('destination_path', folder)
t.set_editor_property('automated', True)
t.set_editor_property('save', True)
t.set_editor_property('replace_existing', False)
if not deja: unreal.AssetToolsHelpers.get_asset_tools().import_asset_tasks([t])
paths = [str(p) for p in (t.get_editor_property('imported_object_paths') or [])]
if not paths and not deja: raise Exception('UEFN n\'a rien importé depuis ' + A['file'] + ' vers ' + folder)
print('IMPORTED=' + json.dumps(paths))
"#;

/// Retire des assets importés, seulement s'ils ne sont utilisés nulle part (annulation d'un import).
const PY_ASSET_DEL: &str = r#"import unreal, json
lib = unreal.EditorAssetLibrary
pkgs = [p.split('.')[0] for p in json.loads(ARGS)]
# Les assets d'un même import se référencent entre eux (un mesh FBX et ses matériaux) : seuls comptent les autres.
for pkg in pkgs:
    refs = [str(r) for r in (lib.find_package_referencers_for_asset(pkg, False) or []) if str(r) not in pkgs]
    niveau = [r for r in refs if '/__ExternalActors__/' in r or '/__ExternalObjects__/' in r]
    autres = [r for r in refs if r not in niveau]
    if refs:
        nom = pkg.split('/')[-1]
        raise Exception('POP: Annulation refusée : « ' + nom + ' » est encore utilisé'
            + (' dans le niveau (' + str(len(niveau)) + ' acteur(s))' if niveau else '')
            + (' par ' + ', '.join(a.split('/')[-1] for a in autres[:5]) if autres else '')
            + '. Retirez-le d’abord, puis réessayez.')
# D'abord ceux que personne d'autre du lot n'utilise (le mesh), puis ce qu'ils utilisaient (les matériaux).
reste = [p for p in pkgs if lib.does_asset_exist(p)]
while reste:
    libres = [p for p in reste if not [r for r in (lib.find_package_referencers_for_asset(p, False) or []) if str(r) in reste and str(r) != p]]
    for p in (libres or reste): lib.delete_asset(p)
    apres = [p for p in reste if lib.does_asset_exist(p)]
    if len(apres) == len(reste): raise Exception('UEFN refuse de retirer : ' + ', '.join(reste[:5]))
    reste = apres
print('DELETED')
"#;

const PY_SELECT: &str = r#"import unreal
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
targets = [a for a in sub.get_all_level_actors() if a.get_path_name() in IDS]
sub.set_selected_level_actors(targets)
if targets:
    # Caméra placée devant le premier acteur, à une distance qui dépend de sa taille.
    try:
        origin, extent = targets[0].get_actor_bounds(False)
        d = max(extent.x, extent.y, extent.z, 100.0) * 3.0
        cam = origin + unreal.Vector(-d, -d * 0.5, d * 0.6)
        rot = unreal.MathLibrary.find_look_at_rotation(cam, origin)
        unreal.get_editor_subsystem(unreal.UnrealEditorSubsystem).set_level_viewport_camera_info(cam, rot)
    except Exception:
        pass
print('SEL=%d' % len(targets))
"#;

const PY_DUP: &str = r#"import unreal, json
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
src = [a for a in sub.get_all_level_actors() if a.get_path_name() in IDS]
new = sub.duplicate_actors(src, None, unreal.Vector(300, 0, 0))
print(json.dumps([a.get_path_name() for a in new]))
"#;

const PY_DEL: &str = r#"import unreal, base64
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
sel = unreal.get_editor_subsystem(unreal.LevelEditorSubsystem).get_selection_set()
targets = [a for a in sub.get_all_level_actors() if a.get_path_name() in IDS]
prev = sub.get_selected_level_actors()
sub.set_selected_level_actors(targets)
txt = unreal.TypedElementCommonActions().copy_selected_elements_to_string(sel) if targets else ''
sub.set_selected_level_actors([a for a in prev if a not in targets])
if targets and not txt:
    raise RuntimeError('sauvegarde impossible')
sub.destroy_actors(targets)
print('T3D=' + base64.b64encode((txt or '').encode('utf-8')).decode('ascii'))
"#;

/// Identifiants des acteurs visés par des modifications.
fn ids_des(patches: &Value) -> Vec<String> {
    patches
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["id"].as_str().map(String::from))
        .collect()
}

#[cfg(test)]
mod t {
    use serde_json::{json, Value};
    use std::sync::{Arc, Mutex};

    /// Tests qui dépendent du calme global d'un lancement de session (#803) : jamais en même temps (#835).
    static CALME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// Faux serveur MCP d'UEFN (#803) : StartSession dure 400 ms ; on note chaque requête reçue.
    async fn faux_uefn(connecte: bool) -> (String, Arc<Mutex<Vec<String>>>) {
        let vu: Arc<Mutex<Vec<String>>> = Arc::default();
        let v2 = vu.clone();
        let app = axum::Router::new().route(
            "/mcp",
            axum::routing::post(move |axum::Json(b): axum::Json<Value>| {
                let vu = v2.clone();
                async move {
                    let outil = b["params"]["arguments"]["tool_name"]
                        .as_str()
                        .unwrap_or(b["method"].as_str().unwrap_or(""))
                        .to_string();
                    vu.lock().unwrap().push(outil.clone());
                    let texte = match outil.as_str() {
                        "GetSessionStatus" if connecte => "Connected",
                        "GetSessionStatus" => "Disconnected",
                        "StartSession" => {
                            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                            vu.lock().unwrap().push("fin StartSession".into());
                            "ok"
                        }
                        _ => "",
                    };
                    axum::Json(json!({ "jsonrpc": "2.0", "id": b["id"], "result": { "content": [{ "type": "text", "text": texte }] } }))
                }
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.ok() });
        (url, vu)
    }

    fn mcp(url: &str) -> super::Mcp {
        let mut m = super::Mcp::new(url.into(), Default::default());
        m.tools = ["StartSession", "GetSessionStatus", "StopSession"]
            .iter()
            .map(|t| json!({ "name": format!("SessionToolset.{t}"), "tool": t, "toolset": "ValkyrieFortniteToolset.SessionToolset" }))
            .collect();
        m
    }

    #[tokio::test]
    async fn lancement_de_session_sans_derangement() {
        let _calme = CALME.lock().await;
        let (url, vu) = faux_uefn(false).await;
        let mut a = mcp(&url);
        let mut b = mcp(&url);
        let lancement = tokio::spawn(async move { a.start_session().await });
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        // Pendant le lancement : un autre relais (autre projet relié) ne parle pas à UEFN et ne relance pas.
        let e = b.session("session_stop", json!({})).await.unwrap_err();
        assert!(e.to_string().contains("lance la session"), "{e}");
        let r = b.start_session().await.unwrap();
        assert_eq!(r["already"], true);
        assert!(lancement.await.unwrap().is_ok());
        let journal = vu.lock().unwrap().clone();
        assert_eq!(
            journal,
            ["GetSessionStatus", "StartSession", "fin StartSession"]
        );
        super::CALME_JUSQUA.store(0, std::sync::atomic::Ordering::SeqCst);
        // Session déjà connectée : StartSession n'est pas rappelé.
        let (url, vu) = faux_uefn(true).await;
        let r = mcp(&url).start_session().await.unwrap();
        assert_eq!(r["already"], true);
        assert_eq!(*vu.lock().unwrap(), ["GetSessionStatus"]);
        assert!(super::calme_restant().is_none());
    }

    #[test]
    fn paquets_marques() {
        let m = super::lire_marques("x\nSALE={\"count\": 3, \"unmarked\": [[\"/Game/M.M:PersistentLevel.Cube_1\", \"Sol\"]]}\n").unwrap();
        assert_eq!(m.count, 3);
        assert_eq!(
            m.unmarked,
            [(
                "/Game/M.M:PersistentLevel.Cube_1".to_string(),
                "Sol".to_string()
            )]
        );
        assert!(
            super::lire_marques("SALE=null").is_none(),
            "UEFN ne sait pas : on ne conclut rien"
        );
        assert!(super::lire_marques("Traceback").is_none());
        let msg = super::message_non_marques(&m.unmarked);
        assert!(
            msg.contains("1 acteur(s)")
                && msg.contains("(Sol)")
                && msg.contains("perdu à la fermeture"),
            "{msg}"
        );
        let beaucoup: Vec<(String, String)> = (0..7)
            .map(|i| (format!("/G/M.M:PersistentLevel.A_{i}"), String::new()))
            .collect();
        let msg = super::message_non_marques(&beaucoup);
        assert!(
            msg.contains("7 acteur(s)") && msg.contains("A_0") && msg.contains("et 2 autres"),
            "{msg}"
        );
        assert_eq!(
            super::en_attente_lore(r#"{"bHasChangesToCheckIn": true, "revision": "x"}"#),
            Some(true)
        );
        assert_eq!(
            super::en_attente_lore(r#"{"bHasChangesToCheckIn":false}"#),
            Some(false)
        );
        assert_eq!(
            super::en_attente_lore("CheckIn: no project is currently open."),
            None
        );
    }

    /// Faux UEFN dont Python répond `sortie` (#785).
    async fn faux_python(sortie: &'static str) -> super::Mcp {
        let app = axum::Router::new().route(
            "/mcp",
            axum::routing::post(move |axum::Json(b): axum::Json<Value>| async move {
                axum::Json(json!({ "jsonrpc": "2.0", "id": b["id"], "result": { "content": [{ "type": "text", "text": sortie }] } }))
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.ok() });
        let mut m = super::Mcp::new(url, Default::default());
        m.tools = vec![
            json!({ "name": "PythonScriptingTools.execute_python", "tool": "execute_python", "toolset": "editor_toolset.toolsets.python_scripting.PythonScriptingTools" }),
        ];
        m
    }

    #[tokio::test]
    async fn acteur_non_marque_par_uefn() {
        let _calme = CALME.lock().await;
        // Simule un script sans modify() : le paquet de l'acteur déplacé n'est pas dans les paquets modifiés.
        let mut m = faux_python(
            r#"SALE={"count": 0, "unmarked": [["/G/M.M:PersistentLevel.Mur_2", "Mur"]]}"#,
        )
        .await;
        let r = m
            .marques(&["/G/M.M:PersistentLevel.Mur_2".into()])
            .await
            .unwrap()
            .unwrap();
        assert_eq!(r.count, 0);
        assert_eq!(r.unmarked.len(), 1);
        let mut m = faux_python(r#"SALE={"count": 1, "unmarked": []}"#).await;
        let r = m
            .marques(&["/G/M.M:PersistentLevel.Mur_2".into()])
            .await
            .unwrap()
            .unwrap();
        assert_eq!((r.count, r.unmarked.len()), (1, 0));
        assert!(
            m.lore_en_attente().await.is_none(),
            "sans GetRevisionControlStatus : inconnu"
        );
    }

    #[test]
    fn statut_de_session() {
        assert!(super::session_connectee("Connected"));
        assert!(!super::session_connectee("Disconnected"));
        assert!(super::uefn_tombe(&anyhow::anyhow!("error sending request for url (http://127.0.0.1:8000/mcp): connection error (os error 10054)")));
        assert!(!super::uefn_tombe(&anyhow::anyhow!(
            "StartSession: no project is currently open."
        )));
    }

    #[test]
    fn diags() {
        let d = super::parse_diagnostics("C:/P/MyIsland/Content/vault.verse(12,5, 12,20): Script error 3512: This invocation calls a function that has the 'no_rollback' effect");
        assert_eq!(d[0]["path"], "Content/vault.verse");
        assert_eq!(d[0]["line"], 12);
        assert_eq!(d[0]["code"], "3512");
    }

    #[test]
    fn build_all() {
        let v: serde_json::Value = serde_json::from_str(r#"{"severity":"Warning","code":2009,"message":"deprecated","filePath":"/bb30-guid/ai/vault_npc_thief.verse","span":{"startLine":135,"startCharacter":53,"endLine":135,"endCharacter":64}}"#).unwrap();
        let d = super::build_diag(&v);
        assert_eq!(d["path"], "Content/ai/vault_npc_thief.verse");
        assert_eq!(d["line"], 136);
        assert_eq!(d["col"], 54);
        assert_eq!(d["severity"], "warning");
        assert_eq!(d["code"], "2009");
    }

    #[test]
    fn return_value() {
        assert_eq!(
            super::unwrap_return(r#"{"returnValue":"a\nb\n"}"#),
            "a\nb\n"
        );
        assert_eq!(super::unwrap_return(r#"{"returnValue":[1,2]}"#), "[1,2]");
        assert_eq!(super::unwrap_return("texte"), "texte");
    }

    #[test]
    fn toolsets() {
        let t = super::parse_toolsets("- A.B: un\nsuite\n- C.D: deux");
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].0, "A.B");
        assert_eq!(t[0].1, "un suite");
    }
}

#[cfg(test)]
mod tests_lot {
    use super::*;

    /// Sur le vrai UEFN (ignoré) : pose le lot `POP_BLOCS` (blockout du plan, #816), prend une capture vue de dessus
    /// dans `POP_CAPTURE`, puis retire tout et vérifie que le niveau est propre.
    #[tokio::test]
    #[ignore]
    async fn lot_de_meshes_vrai_uefn() {
        let mut m = Mcp::new(
            find_url(None, std::path::Path::new(".")),
            Default::default(),
        );
        m.connect_with(true).await.unwrap();
        let items: Value = serde_json::from_str(
            &std::fs::read_to_string(std::env::var("POP_BLOCS").unwrap()).unwrap(),
        )
        .unwrap();
        let (ids, fiches) = m.spawn_mesh_lot(&items).await.unwrap();
        println!("posés : {}, fiches : {}", ids.len(), fiches.len());
        assert_eq!(ids.len(), items.as_array().unwrap().len());
        if let Ok(f) = std::env::var("POP_CAPTURE") {
            match m
                .capture(
                    &json!([1000.0, -58000.0, 5200.0]),
                    &json!([-89.0, 0.0, 0.0]),
                    1280,
                    720,
                )
                .await
            {
                Ok(p) => std::fs::write(f, p).unwrap(),
                Err(e) => println!("capture impossible : {e:#}"),
            }
        }
        let out = m
            .python(&format!(
                "import unreal, json
sub = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
I = set(json.loads({}))
for a in sub.get_all_level_actors():
    if a.get_path_name() in I: sub.destroy_actor(a)
print('RESTE=' + str(sum(1 for a in sub.get_all_level_actors() if str(a.get_folder_path()).startswith('POP_Essai'))))",
                serde_json::to_string(&serde_json::to_string(&ids).unwrap()).unwrap()
            ))
            .await
            .unwrap();
        println!("{}", out.trim());
        assert!(out.contains("RESTE=0"));
    }
}
