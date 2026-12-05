//! Pilote de Roblox Studio par son serveur MCP intégré (BRIEF §6, étape 2).
//!
//! Studio n'écoute pas sur un port comme UEFN : le client lance un petit programme local qui parle MCP en **stdio**
//! (une requête JSON-RPC par ligne sur l'entrée standard, une réponse par ligne sur la sortie). D'après la doc de
//! Roblox (create.roblox.com/docs/studio/mcp, lue le 05/12/2026) :
//! - Windows : `cmd.exe /c %LOCALAPPDATA%\Roblox\mcp.bat` ;
//! - macOS : `/Applications/RobloxStudio.app/Contents/MacOS/StudioMCP` ;
//! - à activer dans Studio : Assistant → … → Gérer les serveurs MCP → « Activer Studio comme serveur MCP ».
//!
//! Les outils (`list_roblox_studios`, `execute_luau`, `start_stop_play`, `get_console_output`, `save_place`…) sont
//! découverts à chaque connexion par `tools/list` ; chaque appel reçoit le `studio_id` du Studio choisi quand le
//! schéma de l'outil le demande (et `set_active_studio` est appelé s'il existe, pour les versions qui l'ont).
//!
//! Les actions de POP sur la place passent par `execute_luau` : un script Luau fixe (`LUA_*` plus bas) reçoit ses
//! paramètres en JSON et rend son résultat en JSON après le repère `POPJSON:`. Chaque modification est enregistrée
//! dans l'historique de Studio (ChangeHistoryService : Ctrl+Z marche aussi dans Studio) et, si elle échoue, est
//! défaite en entier. Une suppression ne détruit rien : l'instance part dans `ServerStorage.POP_Corbeille`, d'où
//! l'annulation la remet à sa place.
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Délai d'une requête ordinaire ; un test de jeu qui démarre peut être plus long.
const DELAI: Duration = Duration::from_secs(60);
const DELAI_LANCEMENT: Duration = Duration::from_secs(180);

/// Classes qu'un agent peut créer (`place_instance`) : pièces, conteneurs et effets simples. Les scripts passent par
/// `write_script` ([`CLASSES_SCRIPTS`]).
pub const CLASSES_POSABLES: &[&str] = &[
    "Part",
    "WedgePart",
    "CornerWedgePart",
    "TrussPart",
    "SpawnLocation",
    "Seat",
    "VehicleSeat",
    "Model",
    "Folder",
    "PointLight",
    "SpotLight",
    "SurfaceLight",
    "Attachment",
    "ParticleEmitter",
    "Fire",
    "Smoke",
    "Sparkles",
    "Sound",
    "Decal",
    "Texture",
];

/// Classes de scripts qu'un agent crée avec `write_script`.
pub const CLASSES_SCRIPTS: &[&str] = &["Script", "LocalScript", "ModuleScript"];

/// Taille maximale d'une source de script : 200 000 caractères, limite de la propriété `Source` citée sur le forum
/// des développeurs de Roblox (« the current 200,000 character limit on the Script.Source property ») ; comptée en
/// octets UTF-8 par prudence (un caractère accentué compte double).
pub const SOURCE_MAX: usize = 200_000;

/// Commande qui lance le serveur MCP de Studio sur ce système, ou la raison pour laquelle il n'y en a pas.
pub fn commande_par_defaut() -> Result<Vec<String>> {
    if cfg!(windows) {
        let base =
            std::env::var("LOCALAPPDATA").map_err(|_| anyhow!("%LOCALAPPDATA% introuvable"))?;
        let bat = std::path::PathBuf::from(base)
            .join("Roblox")
            .join("mcp.bat");
        if !bat.is_file() {
            bail!("Roblox Studio introuvable ({} absent) : installez Roblox Studio, puis activez « Activer Studio comme serveur MCP » (Assistant → … → Gérer les serveurs MCP).", bat.display());
        }
        Ok(vec![
            "cmd.exe".into(),
            "/c".into(),
            bat.to_string_lossy().into(),
        ])
    } else if cfg!(target_os = "macos") {
        let mut essais = vec![std::path::PathBuf::from(
            "/Applications/RobloxStudio.app/Contents/MacOS/StudioMCP",
        )];
        if let Ok(h) = std::env::var("HOME") {
            essais.push(
                std::path::PathBuf::from(h)
                    .join("Applications/RobloxStudio.app/Contents/MacOS/StudioMCP"),
            );
        }
        essais
            .into_iter()
            .find(|p| p.is_file())
            .map(|p| vec![p.to_string_lossy().into()])
            .ok_or_else(|| anyhow!("Roblox Studio introuvable (/Applications/RobloxStudio.app) : installez Roblox Studio, puis activez « Activer Studio comme serveur MCP » (Assistant → … → Gérer les serveurs MCP)."))
    } else {
        bail!("Roblox Studio n'existe pas sous Linux : POP Roblox pilote Studio sous Windows ou macOS.")
    }
}

/// Un Studio ouvert, tel que l'annonce `list_roblox_studios`.
#[derive(Clone, Debug, PartialEq)]
pub struct StudioOuvert {
    /// Valeur à rendre telle quelle dans `studio_id` (texte ou nombre, selon Studio).
    pub id: Value,
    pub nom: String,
    pub place_id: Option<String>,
}

struct Processus {
    _enfant: tokio::process::Child,
    entree: tokio::process::ChildStdin,
    sortie: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
}

pub struct Studio {
    /// Programme et arguments ; vide : commande par défaut du système.
    commande: Vec<String>,
    proc: Option<Processus>,
    next_id: u64,
    /// Outils annoncés par le serveur MCP de Studio (`tools/list`).
    pub tools: Vec<Value>,
    /// Studios ouverts lors de la dernière vérification.
    pub studios: Vec<StudioOuvert>,
    /// Nom de la place voulue (la liaison POP) ; vide : le seul Studio ouvert.
    pub place: String,
    /// Studio choisi pour cette place.
    pub choisi: Option<StudioOuvert>,
    actif_envoye: Option<Value>,
    /// Dernière erreur de connexion (diagnostic).
    pub erreur: Option<String>,
}

impl Studio {
    pub fn new(commande: Vec<String>, place: &str) -> Self {
        Studio {
            commande,
            proc: None,
            next_id: 0,
            tools: vec![],
            studios: vec![],
            place: place.trim().to_string(),
            choisi: None,
            actif_envoye: None,
            erreur: None,
        }
    }

    /// Ce que l'on montre comme « adresse » du serveur MCP (journal, page d'état).
    pub fn libelle(&self) -> String {
        match self.commande() {
            Ok(c) => format!("stdio : {}", c.join(" ")),
            Err(e) => format!("{e:#}"),
        }
    }

    fn commande(&self) -> Result<Vec<String>> {
        if self.commande.is_empty() {
            commande_par_defaut()
        } else {
            Ok(self.commande.clone())
        }
    }

    fn fermer(&mut self) {
        // `kill_on_drop` : le processus de Studio MCP s'arrête avec lui.
        self.proc = None;
        self.tools.clear();
        self.actif_envoye = None;
    }

    fn lancer(&mut self) -> Result<()> {
        let c = self.commande()?;
        let mut cmd = tokio::process::Command::new(&c[0]);
        cmd.args(&c[1..])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            // Pas de console noire à chaque lancement (#410).
            cmd.creation_flags(0x0800_0000);
        }
        let mut enfant = cmd
            .spawn()
            .with_context(|| format!("lancement du serveur MCP de Studio ({})", c.join(" ")))?;
        let entree = enfant
            .stdin
            .take()
            .ok_or_else(|| anyhow!("entrée standard indisponible"))?;
        let sortie = enfant
            .stdout
            .take()
            .ok_or_else(|| anyhow!("sortie standard indisponible"))?;
        self.proc = Some(Processus {
            _enfant: enfant,
            entree,
            sortie: BufReader::new(sortie).lines(),
        });
        Ok(())
    }

    async fn ecrire(&mut self, v: &Value) -> Result<()> {
        let p = self
            .proc
            .as_mut()
            .ok_or_else(|| anyhow!("serveur MCP de Studio arrêté"))?;
        let mut ligne = v.to_string();
        ligne.push('\n');
        let r = async {
            p.entree.write_all(ligne.as_bytes()).await?;
            p.entree.flush().await
        }
        .await;
        if let Err(e) = r {
            self.fermer();
            bail!("le serveur MCP de Studio s'est arrêté ({e})");
        }
        Ok(())
    }

    /// Requête JSON-RPC ; rend `result`. Les lignes qui ne sont pas du JSON et les réponses à d'anciennes requêtes
    /// sont ignorées ; une requête du serveur (ping…) reçoit une réponse.
    async fn rpc(&mut self, method: &str, params: Value, delai: Duration) -> Result<Value> {
        if self.proc.is_none() {
            self.lancer()?;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.ecrire(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .await?;
        let fin = tokio::time::Instant::now() + delai;
        loop {
            let p = self
                .proc
                .as_mut()
                .ok_or_else(|| anyhow!("serveur MCP de Studio arrêté"))?;
            let ligne = match tokio::time::timeout_at(fin, p.sortie.next_line()).await {
                Err(_) => bail!("Roblox Studio ne répond pas ({method}, délai dépassé)."),
                Ok(Err(e)) => {
                    self.fermer();
                    bail!("le serveur MCP de Studio s'est arrêté ({e})");
                }
                Ok(Ok(None)) => {
                    self.fermer();
                    bail!("le serveur MCP de Studio s'est arrêté : Studio est-il ouvert, avec « Activer Studio comme serveur MCP » ?");
                }
                Ok(Ok(Some(l))) => l,
            };
            let Ok(v) = serde_json::from_str::<Value>(ligne.trim()) else {
                continue;
            };
            if v.get("method").is_some() {
                if let Some(rid) = v.get("id") {
                    let rep = if v["method"] == "ping" {
                        json!({ "jsonrpc": "2.0", "id": rid, "result": {} })
                    } else {
                        json!({ "jsonrpc": "2.0", "id": rid, "error": { "code": -32601, "message": "non pris en charge" } })
                    };
                    self.ecrire(&rep).await?;
                }
                continue;
            }
            if v["id"].as_u64() != Some(id) {
                continue;
            }
            if let Some(e) = v.get("error") {
                bail!(
                    "{}",
                    e["message"].as_str().unwrap_or("erreur MCP de Studio")
                );
            }
            return Ok(v["result"].clone());
        }
    }

    /// (Re)connexion : lance le programme MCP, `initialize`, `tools/list`, puis choisit le Studio de la place.
    pub async fn connect(&mut self) -> Result<()> {
        self.fermer();
        let r = self.connect_interne().await;
        self.erreur = r.as_ref().err().map(|e| format!("{e:#}"));
        if r.is_err() {
            self.fermer();
        }
        r
    }

    async fn connect_interne(&mut self) -> Result<()> {
        self.rpc(
            "initialize",
            json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "pop-roblox", "version": "0.1.0" } }),
            Duration::from_secs(20),
        )
        .await?;
        self.ecrire(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await?;
        let mut tools = vec![];
        let mut curseur: Option<Value> = None;
        for _ in 0..20 {
            let params = match &curseur {
                Some(c) => json!({ "cursor": c }),
                None => json!({}),
            };
            let r = self.rpc("tools/list", params, DELAI).await?;
            tools.extend(r["tools"].as_array().cloned().unwrap_or_default());
            match r.get("nextCursor").filter(|c| !c.is_null()) {
                Some(c) => curseur = Some(c.clone()),
                None => break,
            }
        }
        if tools.is_empty() {
            bail!("le serveur MCP de Studio n'annonce aucun outil");
        }
        self.tools = tools;
        self.choisir_studio().await?;
        Ok(())
    }

    /// Le programme MCP répond, sinon une reconnexion ; puis relit les Studios ouverts.
    pub async fn alive(&mut self) -> bool {
        if self.tools.is_empty()
            || self
                .rpc("ping", json!({}), Duration::from_secs(10))
                .await
                .is_err()
        {
            return self.connect().await.is_ok();
        }
        match self.choisir_studio().await {
            Ok(()) => true,
            Err(e) => {
                self.erreur = Some(format!("{e:#}"));
                false
            }
        }
    }

    /// La place de la liaison est ouverte dans un Studio relié au MCP.
    pub fn place_ouverte(&self) -> bool {
        self.choisi.is_some()
    }

    pub fn a_outil(&self, nom: &str) -> bool {
        self.tools.iter().any(|t| t["name"] == nom)
    }

    fn outil(&self, nom: &str) -> Result<Value> {
        self.tools
            .iter()
            .find(|t| t["name"] == nom)
            .cloned()
            .ok_or_else(|| {
                anyhow!("Roblox Studio n'expose pas l'outil MCP « {nom} » : mettez Studio à jour.")
            })
    }

    /// Relit `list_roblox_studios` et choisit celui de la place voulue.
    async fn choisir_studio(&mut self) -> Result<()> {
        if !self.a_outil("list_roblox_studios") {
            // Serveur sans liste de Studios : un seul Studio, sans identifiant.
            self.studios.clear();
            self.choisi = Some(StudioOuvert {
                id: Value::Null,
                nom: self.place.clone(),
                place_id: None,
            });
            return Ok(());
        }
        let txt = self
            .appel_brut("list_roblox_studios", json!({}), DELAI)
            .await?;
        self.studios = lire_studios(&txt);
        // Liste illisible (format de Studio inconnu) mais Studio répond : on prend le Studio actif, et la place
        // ouverte se lit par execute_luau (nom, identifiant).
        if self.studios.is_empty() && !txt.trim().is_empty() && self.a_outil("execute_luau") {
            self.choisi = Some(StudioOuvert {
                id: Value::Null,
                nom: String::new(),
                place_id: None,
            });
            if let Ok((nom, place_id)) = self.identite().await {
                let actif = StudioOuvert {
                    id: Value::Null,
                    nom,
                    place_id,
                };
                self.studios = vec![actif];
            } else {
                self.studios.clear();
            }
        }
        self.choisi = choisir(&self.studios, &self.place);
        if let (Some(c), true) = (&self.choisi, self.a_outil("set_active_studio")) {
            if self.actif_envoye.as_ref() != Some(&c.id) {
                let id = c.id.clone();
                let t = self.outil("set_active_studio")?;
                let cle = cle_studio(&t).unwrap_or("studio_id").to_string();
                self.appel_brut("set_active_studio", json!({ cle: id.clone() }), DELAI)
                    .await?;
                self.actif_envoye = Some(id);
            }
        }
        Ok(())
    }

    /// `tools/call` sans rien ajouter ; rend le texte (erreur si `isError`).
    async fn appel_brut(&mut self, nom: &str, args: Value, delai: Duration) -> Result<String> {
        let r = self
            .rpc(
                "tools/call",
                json!({ "name": nom, "arguments": args }),
                delai,
            )
            .await?;
        let mut txt: String = r["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if txt.is_empty() {
            if let Some(s) = r.get("structuredContent").filter(|s| !s.is_null()) {
                txt = s.to_string();
            }
        }
        if r["isError"].as_bool() == Some(true) {
            bail!("{}", txt.trim());
        }
        Ok(txt)
    }

    /// Appelle un outil de Studio sur le Studio choisi (`studio_id` ajouté si le schéma le prévoit).
    pub async fn appel(&mut self, nom: &str, mut args: Value, delai: Duration) -> Result<String> {
        let t = self.outil(nom)?;
        if let Some(cle) = cle_studio(&t) {
            let c = self.choisi.as_ref().ok_or_else(|| self.pas_de_place())?;
            if !c.id.is_null() && args.get(cle).is_none() {
                args[cle] = c.id.clone();
            }
        }
        self.appel_brut(nom, args, delai).await
    }

    fn pas_de_place(&self) -> anyhow::Error {
        if self.studios.is_empty() {
            anyhow!("Aucun Roblox Studio relié au MCP : ouvrez Studio et activez « Activer Studio comme serveur MCP ».")
        } else {
            anyhow!(
                "La place « {} » n'est pas ouverte dans Roblox Studio (ouvertes : {}).",
                self.place,
                self.studios
                    .iter()
                    .map(|s| s.nom.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    }

    /// Nom et identifiant de la place ouverte dans le Studio choisi, lus dans Studio (`game.Name`, `game.PlaceId`).
    pub async fn identite(&mut self) -> Result<(String, Option<String>)> {
        let txt = self.luau(LUA_IDENTITE).await?;
        let v =
            extraire_json(&txt).ok_or_else(|| anyhow!("réponse de Studio illisible : {txt}"))?;
        let nom = v["nom"].as_str().unwrap_or("").to_string();
        let place_id = v["place_id"]
            .as_i64()
            .filter(|p| *p > 0)
            .map(|p| p.to_string());
        Ok((nom, place_id))
    }

    /// Exécute du Luau dans la place ouverte (modèle de données « Edit »), rend le texte de Studio.
    pub async fn luau(&mut self, code: &str) -> Result<String> {
        let t = self.outil("execute_luau")?;
        let props = t["inputSchema"]["properties"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let cle = ["code", "source", "script", "luau", "command"]
            .into_iter()
            .find(|k| props.contains_key(*k))
            .map(String::from)
            .or_else(|| {
                props
                    .iter()
                    .find(|(k, v)| {
                        v["type"] == "string" && !k.contains("studio") && !k.contains("datamodel")
                    })
                    .map(|(k, _)| k.clone())
            })
            .unwrap_or_else(|| "code".into());
        let mut args = json!({ cle: code });
        if props.contains_key("datamodel_type") {
            args["datamodel_type"] = json!("Edit");
        }
        self.appel("execute_luau", args, DELAI).await
    }

    /// Lance le script Luau de POP `op` avec ses paramètres ; rend son résultat JSON.
    pub async fn op(&mut self, op: &str, args: &Value) -> Result<Value> {
        let code = script(op, args)?;
        let txt = self.luau(&code).await?;
        extraire_json(&txt).ok_or_else(|| {
            anyhow!(
                "réponse de Studio illisible : {}",
                txt.chars().take(300).collect::<String>()
            )
        })
    }

    // ---------- Actions de POP ----------

    /// Toutes les instances utiles de la place (3 000 au plus).
    pub async fn lister(&mut self) -> Result<Vec<Value>> {
        let r = self.op("lister", &json!({})).await?;
        Ok(r["actors"].as_array().cloned().unwrap_or_default())
    }

    /// Fiches des instances `ids` et identifiants introuvables.
    pub async fn fiches(&mut self, ids: &[String]) -> Result<(Vec<Value>, Vec<String>)> {
        if ids.is_empty() {
            return Ok((vec![], vec![]));
        }
        let r = self.op("fiches", &json!({ "ids": ids })).await?;
        Ok((tableau(&r["actors"]), textes(&r["missing"])))
    }

    /// Applique les changements ; rend (fiches modifiées, identifiants disparus ou remplacés).
    pub async fn modifier(&mut self, patches: &Value) -> Result<(Vec<Value>, Vec<String>)> {
        let r = self.op("modifier", &json!({ "patches": patches })).await?;
        let echecs = textes(&r["echecs"]);
        if !echecs.is_empty() {
            bail!("Studio a refusé : {}", echecs.join(" ; "));
        }
        if !textes(&r["missing"]).is_empty() {
            bail!(
                "Instance introuvable dans la place : {}",
                textes(&r["missing"]).join(", ")
            );
        }
        // Une instance qui reçoit son `POP_Id` change d'identifiant : l'ancien (son chemin) disparaît chez POP.
        let partis = r["renames"]
            .as_object()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        Ok((tableau(&r["actors"]), partis))
    }

    /// Crée une instance ; rend son identifiant et sa fiche.
    pub async fn poser(&mut self, a: &Value) -> Result<(String, Vec<Value>)> {
        let r = self.op("poser", a).await?;
        let id = r["id"]
            .as_str()
            .ok_or_else(|| anyhow!("Studio n'a rien créé"))?;
        Ok((id.to_string(), tableau(&r["actors"])))
    }

    pub async fn dupliquer(&mut self, ids: &[String]) -> Result<(Vec<String>, Vec<Value>)> {
        let r = self.op("dupliquer", &json!({ "ids": ids })).await?;
        if !textes(&r["missing"]).is_empty() {
            bail!(
                "Instance introuvable dans la place : {}",
                textes(&r["missing"]).join(", ")
            );
        }
        Ok((textes(&r["ids"]), tableau(&r["actors"])))
    }

    /// Met les instances dans la corbeille de POP (`ServerStorage.POP_Corbeille`) ; rend la sauvegarde (texte JSON)
    /// qui permet de les remettre en place.
    pub async fn supprimer(&mut self, ids: &[String]) -> Result<String> {
        let r = self.op("supprimer", &json!({ "ids": ids })).await?;
        if !textes(&r["missing"]).is_empty() {
            bail!(
                "Instance introuvable dans la place : {}",
                textes(&r["missing"]).join(", ")
            );
        }
        Ok(r["saved"].to_string())
    }

    /// Remet en place des instances supprimées par POP ; rend leurs identifiants et leurs fiches.
    pub async fn restaurer(&mut self, saved: &str) -> Result<(Vec<String>, Vec<Value>)> {
        let s: Value =
            serde_json::from_str(saved).context("sauvegarde de la suppression illisible")?;
        let r = self.op("restaurer", &json!({ "saved": s })).await?;
        if !textes(&r["missing"]).is_empty() {
            bail!(
                "Introuvable dans ServerStorage.POP_Corbeille (vidée ?) : {}",
                textes(&r["missing"]).join(", ")
            );
        }
        Ok((textes(&r["ids"]), tableau(&r["actors"])))
    }

    /// Blender → Roblox : met l'asset `asset_id` dans la place (InsertService ; sinon l'outil `insert_asset` de Studio)
    /// ; rend son identifiant et sa fiche, et ce qui a été fait (échelle corrigée, textures posées, taille en studs).
    pub async fn inserer(&mut self, a: &Value) -> Result<(String, Vec<Value>, Value)> {
        let r = match self.op("inserer", a).await {
            Ok(r) => r,
            Err(e) if e.to_string().contains("POP_LOADASSET:") => {
                let raison = e.to_string().replace("POP_LOADASSET:", "");
                if !self.a_outil("insert_asset") {
                    bail!(
                        "InsertService:LoadAsset a refusé l'asset {} : {}",
                        a["asset_id"],
                        raison.trim()
                    );
                }
                // Repli : l'outil d'insertion de Studio, puis POP adopte le nouvel enfant de Workspace.
                let avant = self.op("compter", &json!({})).await?["n"]
                    .as_u64()
                    .unwrap_or(0);
                let t = self.outil("insert_asset")?;
                let props = t["inputSchema"]["properties"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                let cle = props
                    .keys()
                    .find(|k| k.to_lowercase().contains("asset"))
                    .cloned()
                    .unwrap_or_else(|| "asset_id".into());
                let id = &a["asset_id"];
                let v = if props.get(&cle).is_some_and(|p| p["type"] == "string") {
                    json!(id.to_string())
                } else {
                    id.clone()
                };
                self.appel("insert_asset", json!({ cle: v }), DELAI)
                    .await
                    .with_context(|| format!("InsertService a refusé l'asset ({}) et l'outil insert_asset de Studio aussi", raison.trim()))?;
                let mut b = a.clone();
                b["avant"] = json!(avant);
                self.op("adopter", &b).await?
            }
            Err(e) => return Err(e),
        };
        let id = r["id"]
            .as_str()
            .ok_or_else(|| anyhow!("Studio n'a rien inséré"))?
            .to_string();
        let infos = json!({ "echelle": r["echelle"], "textures_posees": r["textures"], "meshparts": r["meshparts"], "taille_studs": r["taille"] });
        Ok((id, tableau(&r["actors"]), infos))
    }

    pub async fn selectionner(&mut self, ids: &[String]) -> Result<usize> {
        let r = self.op("selectionner", &json!({ "ids": ids })).await?;
        Ok(r["n"].as_u64().unwrap_or(0) as usize)
    }

    /// Scripts de la place (Script, LocalScript, ModuleScript) : identifiant, chemin, classe, RunContext, lignes.
    pub async fn scripts(&mut self, query: &str) -> Result<Value> {
        let r = self.op("scripts", &json!({ "query": query })).await?;
        Ok(
            json!({ "scripts": tableau(&r["scripts"]), "tronque": r["tronque"].as_bool().unwrap_or(false) }),
        )
    }

    /// Source complète d'un script (identifiant POP ou chemin).
    pub async fn lire_script(&mut self, id: &str) -> Result<Value> {
        self.op("lire_script", &json!({ "id": id })).await
    }

    /// Crée ou remplace la source d'un script ; rend aussi l'ancienne source (`old_source`) pour l'annulation.
    pub async fn ecrire_script(&mut self, a: &Value) -> Result<Value> {
        self.op("ecrire_script", a).await
    }

    /// Extrait Luau de l'agent, exécuté tel quel en mode édition ; rend le texte de Studio (sortie, valeur ou
    /// erreur), coupé à 50 000 caractères.
    pub async fn executer(&mut self, code: &str) -> Result<String> {
        let txt = self.luau(code).await?;
        Ok(txt.chars().take(50_000).collect())
    }

    /// Démarre (`true`) ou arrête un test de jeu (Play) par `start_stop_play`.
    pub async fn jouer(&mut self, demarrer: bool) -> Result<Value> {
        let t = self.outil("start_stop_play")?;
        let args = args_jouer(&t, demarrer);
        let txt = self
            .appel(
                "start_stop_play",
                args,
                if demarrer { DELAI_LANCEMENT } else { DELAI },
            )
            .await?;
        Ok(json!({ "message": txt.trim() }))
    }

    /// Sortie (journal Output) de Studio.
    pub async fn sortie(&mut self, a: &Value) -> Result<Value> {
        let txt = self.appel("get_console_output", json!({}), DELAI).await?;
        let motif = a["pattern"].as_str().unwrap_or("").to_lowercase();
        let max = a["max_results"].as_u64().unwrap_or(100).clamp(1, 500) as usize;
        let lignes: Vec<&str> = txt
            .lines()
            .filter(|l| motif.is_empty() || l.to_lowercase().contains(&motif))
            .collect();
        let debut = lignes.len().saturating_sub(max);
        Ok(json!({ "lines": lignes[debut..], "total": lignes.len() }))
    }

    pub async fn etat_jeu(&mut self) -> Result<String> {
        self.appel("get_studio_state", json!({}), DELAI).await
    }

    pub async fn enregistrer(&mut self) -> Result<String> {
        self.appel("save_place", json!({}), DELAI).await
    }

    /// Noms des outils pour la page d'état et POP (le rôle de chacun est son nom chez Roblox).
    pub fn roles(&self) -> Value {
        let mut r = json!({});
        for (role, outil) in [
            ("luau", "execute_luau"),
            ("session_start", "start_stop_play"),
            ("session_stop", "start_stop_play"),
            ("session_output", "get_console_output"),
            ("session_status", "get_studio_state"),
            ("save", "save_place"),
            ("studios", "list_roblox_studios"),
        ] {
            r[role] = if self.a_outil(outil) {
                json!(outil)
            } else {
                Value::Null
            };
        }
        r
    }
}

/// Clé du Studio dans le schéma d'un outil (`studio_id`, ou une variante), si l'outil en a une.
fn cle_studio(t: &Value) -> Option<&'static str> {
    let props = t["inputSchema"]["properties"].as_object()?;
    ["studio_id", "studioId", "studio_instance_id"]
        .into_iter()
        .find(|k| props.contains_key(*k))
}

fn tableau(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn textes(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect()
}

/// Arguments de `start_stop_play` d'après son schéma : un booléen, ou un texte (avec ou sans valeurs permises).
pub fn args_jouer(t: &Value, demarrer: bool) -> Value {
    let mut a = json!({});
    let props = t["inputSchema"]["properties"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    for (k, p) in props {
        if k.contains("studio") {
            continue;
        }
        if p["type"] == "boolean" {
            // « stop », « is_stop » : vrai pour arrêter ; sinon vrai pour démarrer.
            let inverse = k.to_lowercase().contains("stop");
            a[&k] = json!(demarrer != inverse);
        } else if let Some(vals) = p["enum"].as_array() {
            let mots: &[&str] = if demarrer {
                &["start", "play", "run"]
            } else {
                &["stop", "end"]
            };
            if let Some(v) = vals.iter().find(|v| {
                v.as_str()
                    .map(|s| mots.iter().any(|m| s.to_lowercase().contains(m)))
                    .unwrap_or(false)
            }) {
                a[&k] = v.clone();
            }
        } else if p["type"] == "string"
            && ["action", "mode", "command", "state"]
                .iter()
                .any(|m| k.contains(m))
        {
            a[&k] = json!(if demarrer { "start" } else { "stop" });
        }
    }
    a
}

/// Lit la réponse de `list_roblox_studios` : JSON (tableau, ou objet qui en contient un), champs aux noms variés.
pub fn lire_studios(txt: &str) -> Vec<StudioOuvert> {
    let v = serde_json::from_str::<Value>(txt.trim())
        .ok()
        .or_else(|| {
            let i = txt.find(['[', '{'])?;
            let j = txt.rfind([']', '}'])?;
            serde_json::from_str(&txt[i..=j]).ok()
        })
        .unwrap_or(Value::Null);
    let liste = match &v {
        Value::Array(a) => a.clone(),
        Value::Object(o) => o
            .values()
            .find_map(|x| x.as_array().cloned())
            .unwrap_or_else(|| vec![v.clone()]),
        _ => vec![],
    };
    // Réponse en texte (une ligne par Studio, « clé : valeur ») : lue ligne à ligne.
    if liste.is_empty() {
        return lire_studios_texte(txt);
    }
    let champ = |o: &Value, cles: &[&str]| -> Option<Value> {
        cles.iter()
            .find_map(|k| o.get(*k).filter(|x| !x.is_null()).cloned())
    };
    liste
        .iter()
        .filter_map(|o| {
            let id = champ(
                o,
                &[
                    "studio_id",
                    "studioId",
                    "id",
                    "instance_id",
                    "studio_instance_id",
                ],
            )?;
            let nom = champ(
                o,
                &["name", "place_name", "placeName", "title", "studio_name"],
            )
            .and_then(|n| n.as_str().map(String::from))
            .unwrap_or_default();
            let place_id = champ(o, &["place_id", "placeId", "PlaceId"]).map(|p| match p {
                Value::String(s) => s,
                p => p.to_string(),
            });
            Some(StudioOuvert { id, nom, place_id })
        })
        .collect()
}

/// Studio de la place `place` (même nom, sans la casse ni l'extension `.rbxl`), sinon le seul ouvert si `place` est
/// vide.
/// `list_roblox_studios` rendu en texte : chaque ligne qui porte un identifiant de Studio donne un Studio. Clés
/// reconnues (casse, espaces et `_` ignorés) : `studio_id`/`id`/`instance_id`, `name`/`place_name`/`place`/`nom`,
/// `place_id`. Un nom sans clé avant une parenthèse (« Ma place (id: …) ») compte aussi.
pub fn lire_studios_texte(txt: &str) -> Vec<StudioOuvert> {
    let cle = |k: &str| {
        k.trim()
            .trim_start_matches(['-', '*', '•', ' '])
            .to_lowercase()
            .replace([' ', '_', '-'], "")
    };
    let propre = |v: &str| {
        v.trim()
            .trim_matches(['"', '\'', '`', '*', ' '])
            .to_string()
    };
    let mut out = vec![];
    for ligne in txt.lines() {
        let (mut id, mut nom, mut place_id) = (None::<String>, None::<String>, None::<String>);
        let mut tete = ligne;
        if let Some(i) = ligne.find('(') {
            let avant = &ligne[..i];
            if !avant.contains(':') && !avant.contains('=') && !propre(avant).is_empty() {
                nom = Some(propre(avant.trim_start_matches(['-', '*', '•', ' '])));
            }
            tete = &ligne[i + 1..];
        }
        for morceau in tete.split([',', ';', '|', ')', '(']) {
            let Some(i) = morceau.find([':', '=']) else {
                continue;
            };
            let (k, v) = (cle(&morceau[..i]), propre(&morceau[i + 1..]));
            if v.is_empty() {
                continue;
            }
            match k.as_str() {
                "studioid" | "id" | "instanceid" | "studioinstanceid" => id = Some(v),
                "name" | "placename" | "place" | "nom" | "title" | "studioname" => nom = Some(v),
                "placeid" => place_id = Some(v),
                _ => {}
            }
        }
        if let Some(id) = id {
            out.push(StudioOuvert {
                id: Value::String(id),
                nom: nom.unwrap_or_default(),
                place_id,
            });
        }
    }
    out
}

/// Script Luau qui rend le nom et les identifiants de la place ouverte (repère `POPJSON:`).
const LUA_IDENTITE: &str = r#"local H = game:GetService("HttpService")
local r = "POPJSON:" .. H:JSONEncode({ nom = game.Name, place_id = game.PlaceId, universe_id = game.GameId })
print(r)
return r"#;

pub fn choisir(studios: &[StudioOuvert], place: &str) -> Option<StudioOuvert> {
    let norm = |s: &str| {
        let s = s.trim().to_lowercase();
        s.strip_suffix(".rbxl")
            .or_else(|| s.strip_suffix(".rbxlx"))
            .map(String::from)
            .unwrap_or(s)
    };
    if place.trim().is_empty() {
        return (studios.len() == 1).then(|| studios[0].clone());
    }
    let p = norm(place);
    studios
        .iter()
        .find(|s| norm(&s.nom) == p || s.place_id.as_deref() == Some(place.trim()))
        .cloned()
}

/// JSON rendu par un script de POP : après le repère `POPJSON:`, même si Studio a mis la valeur rendue entre
/// guillemets (texte JSON) ou dans un objet.
pub fn extraire_json(txt: &str) -> Option<Value> {
    const REPERE: &str = "POPJSON:";
    if let Some(i) = txt.find(REPERE) {
        let reste = &txt[i + REPERE.len()..];
        // Valeur entière (la plus longue qui se lit), sans ce que Studio a pu ajouter après.
        let mut flux = serde_json::Deserializer::from_str(reste).into_iter::<Value>();
        if let Some(Ok(v)) = flux.next() {
            return Some(v);
        }
    }
    // Texte rendu sous forme de chaîne JSON (« "POPJSON:{\"a\":1}" ») ou dans un objet : on déballe.
    let v: Value = serde_json::from_str(txt.trim()).ok()?;
    match v {
        Value::String(s) if s.contains(REPERE) => extraire_json(&s),
        Value::Object(o) => o.values().find_map(|x| match x {
            Value::String(s) if s.contains(REPERE) => extraire_json(s),
            _ => None,
        }),
        Value::Array(a) => a.iter().find_map(|x| match x {
            Value::String(s) if s.contains(REPERE) => extraire_json(s),
            _ => None,
        }),
        _ => None,
    }
}

/// Script Luau complet d'une opération : repère `-- POP:op=…`, paramètres JSON, bibliothèque commune, opération.
pub fn script(op: &str, args: &Value) -> Result<String> {
    let corps = match op {
        "lister" => LUA_LISTER,
        "fiches" => LUA_FICHES,
        "modifier" => LUA_MODIFIER,
        "poser" => LUA_POSER,
        "dupliquer" => LUA_DUPLIQUER,
        "supprimer" => LUA_SUPPRIMER,
        "restaurer" => LUA_RESTAURER,
        "selectionner" => LUA_SELECTIONNER,
        "scripts" => LUA_SCRIPTS,
        "lire_script" => LUA_LIRE_SCRIPT,
        "ecrire_script" => LUA_ECRIRE_SCRIPT,
        "inserer" => LUA_INSERER,
        "compter" => LUA_COMPTER,
        "adopter" => LUA_ADOPTER,
        _ => bail!("opération inconnue : {op}"),
    };
    let j = args.to_string();
    // Chaîne longue de Luau `[==…==[ … ]==…==]` : un niveau (nombre de `=`) que le JSON ne contient pas, pour qu'une
    // source de script (qui peut contenir n'importe quoi) passe telle quelle.
    let niveau = (5..200)
        .map(|n| "=".repeat(n))
        .find(|e| !j.contains(&format!("]{e}]")))
        .ok_or_else(|| anyhow!("paramètres refusés (chaîne longue impossible)"))?;
    let finir = if matches!(op, "inserer" | "adopter") {
        LUA_FINIR
    } else {
        ""
    };
    Ok(format!(
        "-- POP:op={op}\nlocal ARGS = game:GetService(\"HttpService\"):JSONDecode([{niveau}[{j}]{niveau}])\n{LUA_COMMUN}\n{LUA_SOURCES}\n{finir}\n{corps}"
    ))
}

/// Bibliothèque commune : identifiants, recherche, fiche d'une instance, historique de Studio.
/// Identifiant d'une instance : `pop:<guid>` si POP lui a donné l'attribut `POP_Id`, sinon son chemin depuis `game`
/// (`Workspace.Maison.Porte`). Une instance que POP modifie reçoit un `POP_Id` (et garde son ancien chemin dans
/// `POP_Chemin`), pour que l'annulation la retrouve même renommée ou déplacée.
const LUA_COMMUN: &str = r##"
local HttpService = game:GetService("HttpService")
local CHS = game:GetService("ChangeHistoryService")
local CollectionService = game:GetService("CollectionService")
local ServerStorage = game:GetService("ServerStorage")
local SERVICES = {"Workspace", "Lighting", "ReplicatedStorage", "ReplicatedFirst", "ServerScriptService", "ServerStorage", "StarterGui", "StarterPack", "StarterPlayer", "SoundService", "Teams"}
local R = {}

local function service(nom)
	local ok, s = pcall(function() return game:GetService(nom) end)
	if ok then return s end
	return nil
end

local function corbeille(creer)
	local c = ServerStorage:FindFirstChild("POP_Corbeille")
	if not c and creer then
		c = Instance.new("Folder")
		c.Name = "POP_Corbeille"
		c.Parent = ServerStorage
	end
	return c
end

local function chemin(inst)
	local parts = {}
	local x = inst
	while x and x ~= game do
		table.insert(parts, 1, x.Name)
		x = x.Parent
	end
	return table.concat(parts, ".")
end

local function ident(inst)
	local g = inst:GetAttribute("POP_Id")
	if type(g) == "string" and g ~= "" then return "pop:" .. g end
	return chemin(inst)
end

local function parChemin(p)
	local x = game
	for nom in string.gmatch(p, "[^%.]+") do
		if x == game then
			x = service(nom) or game:FindFirstChild(nom)
		else
			x = x:FindFirstChild(nom)
		end
		if not x then return nil end
	end
	if x == game then return nil end
	return x
end

local INDEX = nil
local function indexer()
	INDEX = { id = {}, chemin = {} }
	local c = corbeille(false)
	for _, nom in ipairs(SERVICES) do
		local s = service(nom)
		if s then
			for _, d in ipairs(s:GetDescendants()) do
				if not (c and (d == c or d:IsDescendantOf(c))) then
					local g = d:GetAttribute("POP_Id")
					if type(g) == "string" then INDEX.id[g] = d end
					local ch = d:GetAttribute("POP_Chemin")
					if type(ch) == "string" then INDEX.chemin[ch] = d end
				end
			end
		end
	end
end

local function trouver(id)
	if type(id) ~= "string" or id == "" then return nil end
	if string.sub(id, 1, 4) == "pop:" then
		if not INDEX then indexer() end
		return INDEX.id[string.sub(id, 5)]
	end
	local x = parChemin(id)
	if x then return x end
	if not INDEX then indexer() end
	return INDEX.chemin[id]
end

-- Donne un POP_Id à une instance qui n'en a pas ; rend l'ancien identifiant s'il change.
local function marquer(inst)
	local g = inst:GetAttribute("POP_Id")
	if type(g) == "string" and g ~= "" then return nil end
	local avant = chemin(inst)
	inst:SetAttribute("POP_Id", HttpService:GenerateGUID(false))
	inst:SetAttribute("POP_Chemin", avant)
	return avant
end

local function nouvelId(inst)
	for _, d in ipairs(inst:GetDescendants()) do
		if d:GetAttribute("POP_Id") ~= nil then d:SetAttribute("POP_Id", nil) end
		if d:GetAttribute("POP_Chemin") ~= nil then d:SetAttribute("POP_Chemin", nil) end
	end
	inst:SetAttribute("POP_Chemin", nil)
	inst:SetAttribute("POP_Id", HttpService:GenerateGUID(false))
end

local function vec(v) return { v.X, v.Y, v.Z } end
local function hex(c)
	return string.format("#%02X%02X%02X", math.floor(c.R * 255 + 0.5), math.floor(c.G * 255 + 0.5), math.floor(c.B * 255 + 0.5))
end

local function genre(inst)
	if inst:IsA("BasePart") then return "part" end
	if inst:IsA("Model") then return "model" end
	if inst:IsA("LuaSourceContainer") then return "script" end
	if inst:IsA("Folder") then return "folder" end
	if inst.Parent == game then return "service" end
	return "other"
end

local function fiche(inst)
	local f = { id = ident(inst), name = inst.Name, type = genre(inst), class = inst.ClassName,
		folder = (inst.Parent and inst.Parent ~= game) and chemin(inst.Parent) or "",
		hidden = false, tags = CollectionService:GetTags(inst), options = {}, props = {}, events = {} }
	if inst:IsA("BasePart") then
		f.transform = { location = vec(inst.Position), rotation = vec(inst.Orientation), scale = vec(inst.Size) }
		f.bounds = { center = vec(inst.Position), extent = { inst.Size.X / 2, inst.Size.Y / 2, inst.Size.Z / 2 } }
		f.props = { Anchored = inst.Anchored, CanCollide = inst.CanCollide, Transparency = inst.Transparency,
			Material = inst.Material.Name, Color = hex(inst.Color) }
	elseif inst:IsA("Model") then
		local pv = inst:GetPivot()
		local rx, ry, rz = pv:ToOrientation()
		local s = inst:GetScale()
		f.transform = { location = vec(pv.Position), rotation = { math.deg(rx), math.deg(ry), math.deg(rz) }, scale = { s, s, s } }
		local ok, cf, taille = pcall(function() return inst:GetBoundingBox() end)
		if ok then f.bounds = { center = vec(cf.Position), extent = { taille.X / 2, taille.Y / 2, taille.Z / 2 } } end
	end
	return f
end

local function cadre(loc, rot)
	local r = rot or { 0, 0, 0 }
	return CFrame.new(loc[1], loc[2], loc[3]) * CFrame.fromOrientation(math.rad(r[1]), math.rad(r[2]), math.rad(r[3]))
end

-- Valeur JSON → valeur Roblox, d'après le type actuel de la propriété.
local function convertir(inst, k, v)
	local ok, cur = pcall(function() return inst[k] end)
	if not ok then error("propriété inconnue : " .. k, 0) end
	local t = typeof(cur)
	if t == "Color3" then
		if type(v) == "string" then return Color3.fromHex(v) end
		if type(v) == "table" then return Color3.fromRGB(v[1], v[2], v[3]) end
	elseif t == "EnumItem" then
		if type(v) == "string" then return cur.EnumType[v] end
	elseif t == "Vector3" then
		if type(v) == "table" then return Vector3.new(v[1], v[2], v[3]) end
	elseif t == "BrickColor" then
		if type(v) == "string" then return BrickColor.new(v) end
	end
	return v
end

local function regler(inst, props, echecs)
	for k, v in pairs(props or {}) do
		local ok, e = pcall(function() inst[k] = convertir(inst, k, v) end)
		if not ok then table.insert(echecs, inst.Name .. " · " .. k .. " : " .. tostring(e)) end
	end
end

-- Modifications dans une seule entrée de l'historique de Studio ; tout est défait si `f` échoue.
local function enregistrer(nom, f)
	local rec = nil
	pcall(function() rec = CHS:TryBeginRecording(nom) end)
	local ok, err = pcall(f)
	if rec then
		pcall(function()
			CHS:FinishRecording(rec, ok and Enum.FinishRecordingOperation.Commit or Enum.FinishRecordingOperation.Cancel)
		end)
	end
	if not ok then error(err, 0) end
end
"##;

/// Scripts (étape 3) : lecture et écriture de la source. D'après la doc de Roblox (classe ScriptEditorService, lue le
/// 05/12/2026) : `GetEditorSource` rend le texte que l'éditeur montre (même script fermé) et `UpdateSourceAsync`
/// (PluginSecurity, attend la fin de l'écriture) écrit la source en passant par l'éditeur si le script y est ouvert ;
/// `Source` reste le repli (« protected and discouraged for editing directly »). Que le contexte d'`execute_luau`
/// permette ces appels n'est pas documenté : chaque appel est essayé, puis le repli. À tester avec le vrai Studio.
const LUA_SOURCES: &str = r##"
local SES = service("ScriptEditorService")

local function lireSource(s)
	if SES then
		local ok, t = pcall(function() return SES:GetEditorSource(s) end)
		if ok and type(t) == "string" then return t end
	end
	local ok, t = pcall(function() return s.Source end)
	if ok and type(t) == "string" then return t end
	return ""
end

local function ecrireSource(s, src)
	if SES then
		local ok = pcall(function()
			SES:UpdateSourceAsync(s, function() return src end)
		end)
		if ok and lireSource(s) == src then return "UpdateSourceAsync" end
	end
	s.Source = src
	return "Source"
end

local function nbLignes(src)
	if src == "" then return 0 end
	local _, n = string.gsub(src, "\n", "")
	if string.sub(src, -1) ~= "\n" then n = n + 1 end
	return n
end

local function contexte(s)
	if s.ClassName ~= "Script" then return nil end
	local ok, rc = pcall(function() return s.RunContext.Name end)
	if ok then return rc end
	return nil
end

local function infoScript(s, src)
	return { id = ident(s), path = chemin(s), class = s.ClassName, run_context = contexte(s), lines = nbLignes(src), chars = #src }
end
"##;

const LUA_SCRIPTS: &str = r##"
local liste, c, q = {}, corbeille(false), string.lower(ARGS.query or "")
for _, nom in ipairs(SERVICES) do
	local s = service(nom)
	if s then
		for _, d in ipairs(s:GetDescendants()) do
			if #liste >= 1000 then R.tronque = true break end
			if d:IsA("LuaSourceContainer") and not (c and d:IsDescendantOf(c)) then
				local ok, info = pcall(function() return infoScript(d, lireSource(d)) end)
				if ok and (q == "" or string.find(string.lower(info.path .. " " .. info.class), q, 1, true)) then
					table.insert(liste, info)
				end
			end
		end
	end
end
R.scripts = liste
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

const LUA_LIRE_SCRIPT: &str = r##"
local x = trouver(ARGS.id)
if not x then error("script introuvable : " .. tostring(ARGS.id), 0) end
if not x:IsA("LuaSourceContainer") then error(chemin(x) .. " n'est pas un script (" .. x.ClassName .. ")", 0) end
local src = lireSource(x)
R = infoScript(x, src)
R.source = src
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

const LUA_ECRIRE_SCRIPT: &str = r##"
local x, parent = nil, nil
if ARGS.id and ARGS.id ~= "" then
	x = trouver(ARGS.id)
	if not x then error("script introuvable : " .. ARGS.id, 0) end
else
	parent = trouver(ARGS.parent)
	if not parent then error("parent introuvable : " .. tostring(ARGS.parent), 0) end
	local e = parent:FindFirstChild(ARGS.name)
	if e then
		if not e:IsA("LuaSourceContainer") then error(chemin(e) .. " existe déjà et n'est pas un script (" .. e.ClassName .. ")", 0) end
		if e.ClassName ~= ARGS.class then error(chemin(e) .. " existe déjà, en " .. e.ClassName .. " (pas " .. ARGS.class .. ")", 0) end
		x = e
	end
end
if x and not x:IsA("LuaSourceContainer") then error(chemin(x) .. " n'est pas un script (" .. x.ClassName .. ")", 0) end
R.created = (x == nil)
R.removed = {}
enregistrer("POP : script", function()
	if x then
		R.old_source = lireSource(x)
		R.old_run_context = contexte(x)
		local ancien = marquer(x)
		if ancien then table.insert(R.removed, ancien) end
	else
		x = Instance.new(ARGS.class)
		nouvelId(x)
		x.Name = ARGS.name
		x.Parent = parent
	end
	if ARGS.run_context and x.ClassName == "Script" then x.RunContext = Enum.RunContext[ARGS.run_context] end
	R.methode = ecrireSource(x, ARGS.source)
end)
local info = infoScript(x, lireSource(x))
R.id, R.path, R.class, R.run_context, R.lines = info.id, info.path, info.class, info.run_context, info.lines
R.actors = { fiche(x) }
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

const LUA_LISTER: &str = r##"
local liste, c = {}, corbeille(false)
for _, nom in ipairs(SERVICES) do
	local s = service(nom)
	if s then
		for _, d in ipairs(s:GetDescendants()) do
			if #liste >= 3000 then R.tronque = true break end
			if not (d:IsA("Camera") or d:IsA("Terrain") or (c and (d == c or d:IsDescendantOf(c)))) then
				table.insert(liste, fiche(d))
			end
		end
	end
end
R.actors = liste
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

const LUA_FICHES: &str = r##"
R.actors, R.missing = {}, {}
for _, id in ipairs(ARGS.ids) do
	local x = trouver(id)
	if x then table.insert(R.actors, fiche(x)) else table.insert(R.missing, id) end
end
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

const LUA_MODIFIER: &str = r##"
R.actors, R.missing, R.echecs, R.renames = {}, {}, {}, {}
local cibles = {}
for _, p in ipairs(ARGS.patches) do
	local x = trouver(p.id)
	if x then table.insert(cibles, { x, p.changes or {} }) else table.insert(R.missing, p.id) end
end
if #R.missing == 0 then
	local ok, e = pcall(enregistrer, "POP : modification", function()
		for _, c in ipairs(cibles) do
			local x, ch = c[1], c[2]
			local avant = marquer(x)
			if avant then R.renames[avant] = ident(x) end
			if ch.name ~= nil then x.Name = ch.name end
			if ch.folder ~= nil then
				local p = trouver(ch.folder)
				if p then x.Parent = p else table.insert(R.echecs, x.Name .. " · dossier introuvable : " .. tostring(ch.folder)) end
			end
			if ch.hidden ~= nil then table.insert(R.echecs, x.Name .. " · masquer : réglez props.Transparency") end
			if ch.transform ~= nil then
				local t = ch.transform
				if x:IsA("BasePart") then
					if t.scale then x.Size = Vector3.new(t.scale[1], t.scale[2], t.scale[3]) end
					if t.location then x.CFrame = cadre(t.location, t.rotation) end
				elseif x:IsA("Model") then
					if t.location then x:PivotTo(cadre(t.location, t.rotation)) end
					if t.scale and math.abs(t.scale[1] - x:GetScale()) > 1e-6 then x:ScaleTo(t.scale[1]) end
				else
					table.insert(R.echecs, x.Name .. " · " .. x.ClassName .. " n'a pas de position")
				end
			end
			regler(x, ch.props, R.echecs)
			regler(x, ch.options, R.echecs)
			if ch.tags ~= nil then
				for _, t in ipairs(CollectionService:GetTags(x)) do CollectionService:RemoveTag(x, t) end
				for _, t in ipairs(ch.tags) do CollectionService:AddTag(x, t) end
			end
			if ch.events ~= nil then table.insert(R.echecs, x.Name .. " · liens d'événements : sans objet dans Roblox") end
		end
		if #R.echecs > 0 then error("POP_ECHECS", 0) end
	end)
	-- Un refus défait toute la modification (historique annulé) ; Studio dit pourquoi dans `echecs`.
	if not ok and e ~= "POP_ECHECS" then table.insert(R.echecs, tostring(e)) end
	if ok then
		for _, c in ipairs(cibles) do table.insert(R.actors, fiche(c[1])) end
	end
end
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

const LUA_POSER: &str = r##"
local x
enregistrer("POP : création", function()
	if ARGS.like and ARGS.like ~= "" then
		local src = trouver(ARGS.like)
		if not src then error("instance modèle introuvable : " .. ARGS.like, 0) end
		x = src:Clone()
		if not x then error("cette instance ne peut pas être copiée (Archivable désactivé)", 0) end
		nouvelId(x)
		x.Parent = src.Parent
	else
		x = Instance.new(ARGS.class or "Part")
		nouvelId(x)
		if x:IsA("BasePart") then x.Anchored = true end
	end
	if ARGS.name and ARGS.name ~= "" then x.Name = ARGS.name end
	if ARGS.folder and ARGS.folder ~= "" then
		local p = trouver(ARGS.folder)
		if not p then error("dossier introuvable : " .. ARGS.folder, 0) end
		x.Parent = p
	elseif not x.Parent then
		x.Parent = workspace
	end
	if x:IsA("BasePart") then
		if ARGS.size then x.Size = Vector3.new(ARGS.size[1], ARGS.size[2], ARGS.size[3]) end
		if ARGS.location then x.CFrame = cadre(ARGS.location, ARGS.rotation) end
		if ARGS.anchored ~= nil then x.Anchored = ARGS.anchored end
		if ARGS.color then x.Color = Color3.fromHex(ARGS.color) end
		if ARGS.material then x.Material = Enum.Material[ARGS.material] end
	elseif x:IsA("Model") and ARGS.location then
		x:PivotTo(cadre(ARGS.location, ARGS.rotation))
	end
	local echecs = {}
	regler(x, ARGS.props, echecs)
	if #echecs > 0 then error(table.concat(echecs, " ; "), 0) end
end)
R.id = ident(x)
R.actors = { fiche(x) }
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

const LUA_DUPLIQUER: &str = r##"
R.ids, R.actors, R.missing = {}, {}, {}
local src = {}
for _, id in ipairs(ARGS.ids) do
	local x = trouver(id)
	if x then table.insert(src, x) else table.insert(R.missing, id) end
end
if #R.missing == 0 then
	enregistrer("POP : duplication", function()
		for _, s in ipairs(src) do
			local x = s:Clone()
			if not x then error(s.Name .. " ne peut pas être copiée (Archivable désactivé)", 0) end
			nouvelId(x)
			x.Parent = s.Parent
			table.insert(R.ids, ident(x))
			table.insert(R.actors, fiche(x))
		end
	end)
end
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

const LUA_SUPPRIMER: &str = r##"
R.saved, R.missing = {}, {}
local cibles = {}
for _, id in ipairs(ARGS.ids) do
	local x = trouver(id)
	if x then table.insert(cibles, { id, x }) else table.insert(R.missing, id) end
end
if #R.missing == 0 then
	enregistrer("POP : suppression", function()
		local c = corbeille(true)
		for _, e in ipairs(cibles) do
			local x = e[2]
			marquer(x)
			local parent = x.Parent
			x:SetAttribute("POP_Parent", ident(parent))
			table.insert(R.saved, { id = e[1], pop = x:GetAttribute("POP_Id"), parent = ident(parent), parent_chemin = chemin(parent) })
			x.Parent = c
		end
	end)
end
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

const LUA_RESTAURER: &str = r##"
R.ids, R.actors, R.missing = {}, {}, {}
local c = corbeille(false)
local cibles = {}
for _, s in ipairs(ARGS.saved) do
	local x = nil
	if c then
		for _, d in ipairs(c:GetChildren()) do
			if d:GetAttribute("POP_Id") == s.pop then x = d break end
		end
	end
	if x then table.insert(cibles, { x, s }) else table.insert(R.missing, s.id) end
end
if #R.missing == 0 then
	enregistrer("POP : restauration", function()
		for _, e in ipairs(cibles) do
			local x, s = e[1], e[2]
			local p = trouver(s.parent) or parChemin(s.parent_chemin or "") or workspace
			x:SetAttribute("POP_Parent", nil)
			x.Parent = p
			table.insert(R.ids, ident(x))
			table.insert(R.actors, fiche(x))
		end
	end)
end
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

/// Blender → Roblox : remise en forme d'un asset inséré (`x`) dans l'enregistrement en cours. Ancré, nommé, rangé ;
/// remis à la taille attendue (`ARGS.attendu`, studs) si Roblox l'a importé à une autre échelle ; texture de couleur
/// posée sur les `MeshPart` qui n'en ont pas ; posé au sol en `ARGS.location` (ou devant la caméra).
const LUA_FINIR: &str = r##"
local function taille(x)
	if x:IsA("Model") then local _, t = x:GetBoundingBox() return t end
	return x.Size
end
local function finir(x)
	nouvelId(x)
	if ARGS.name and ARGS.name ~= "" then x.Name = ARGS.name end
	local parent = workspace
	if ARGS.folder and ARGS.folder ~= "" then
		parent = trouver(ARGS.folder)
		if not parent then error("dossier introuvable : " .. ARGS.folder, 0) end
	end
	x.Parent = parent
	local parts = x:GetDescendants()
	table.insert(parts, x)
	R.meshparts = 0
	R.textures = 0
	for _, d in ipairs(parts) do
		if d:IsA("BasePart") then d.Anchored = true end
		if d:IsA("MeshPart") then
			R.meshparts = R.meshparts + 1
			if ARGS.texture and ARGS.texture ~= "" and d.TextureID == "" and not d:FindFirstChildOfClass("SurfaceAppearance") then
				d.TextureID = ARGS.texture
				R.textures = R.textures + 1
			end
		end
	end
	if ARGS.attendu then
		local t = taille(x)
		local plus = math.max(t.X, t.Y, t.Z)
		local voulu = math.max(ARGS.attendu[1], ARGS.attendu[2], ARGS.attendu[3])
		if plus > 0 and voulu > 0 then
			local f = voulu / plus
			if math.abs(f - 1) > 0.05 then
				if x:IsA("Model") then x:ScaleTo(x:GetScale() * f) else x.Size = x.Size * f end
				R.echelle = f
			end
		end
	end
	local pos
	if ARGS.location then
		pos = Vector3.new(ARGS.location[1], ARGS.location[2], ARGS.location[3])
	else
		local cam = workspace.CurrentCamera
		pos = cam and (cam.CFrame.Position + cam.CFrame.LookVector * 20) or Vector3.new(0, 0, 0)
	end
	if x:IsA("Model") then
		local cf, t = x:GetBoundingBox()
		local bas = cf.Position - Vector3.new(0, t.Y / 2, 0)
		x:PivotTo(x:GetPivot() + (pos - bas))
	elseif x:IsA("BasePart") then
		x.Position = pos + Vector3.new(0, x.Size.Y / 2, 0)
	end
	R.id = ident(x)
	R.actors = { fiche(x) }
	R.taille = vec(taille(x))
end
"##;

/// Charge l'asset par `InsertService:LoadAsset` (assets du créateur de la place) ; rend un `Model` qui le contient.
const LUA_INSERER: &str = r##"
local x
enregistrer("POP : insertion d'un asset", function()
	local ok, m = pcall(function() return game:GetService("InsertService"):LoadAsset(ARGS.asset_id) end)
	if not ok or not m then error("POP_LOADASSET:" .. tostring(m), 0) end
	local enfants = m:GetChildren()
	if #enfants == 1 and (enfants[1]:IsA("Model") or enfants[1]:IsA("BasePart")) then
		x = enfants[1]
		x.Parent = nil
		m:Destroy()
	else
		x = m
	end
	finir(x)
end)
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

/// Nombre d'enfants de Workspace (avant l'outil `insert_asset` de Studio).
const LUA_COMPTER: &str = r##"
R.n = #workspace:GetChildren()
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

/// Après l'outil `insert_asset` de Studio : prend le nouvel enfant de Workspace (après les `ARGS.avant` premiers) et le
/// remet en forme comme une insertion de POP.
const LUA_ADOPTER: &str = r##"
local enfants = workspace:GetChildren()
local x
for i = #enfants, (ARGS.avant or 0) + 1, -1 do
	local c = enfants[i]
	if c:GetAttribute("POP_Id") == nil and (c:IsA("Model") or c:IsA("BasePart")) then x = c break end
end
if not x then error("Studio n'a rien inséré dans Workspace", 0) end
enregistrer("POP : insertion d'un asset", function() finir(x) end)
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

const LUA_SELECTIONNER: &str = r##"
local l = {}
for _, id in ipairs(ARGS.ids) do
	local x = trouver(id)
	if x then table.insert(l, x) end
end
game:GetService("Selection"):Set(l)
R.n = #l
return "POPJSON:" .. HttpService:JSONEncode(R)
"##;

/// Diagnostic pour l'écran « Diagnostic » de l'application : système, Studio installé, MCP qui répond, Studios et
/// place ouverts. `place` : la place d'une liaison (vide : n'importe laquelle).
pub async fn diagnostic(commande: Vec<String>, place: &str) -> Value {
    let systeme = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let mut s = Studio::new(commande, place);
    let cmd = s.commande();
    let mut d = json!({
        "systeme": systeme,
        "pris_en_charge": systeme != "linux",
        "commande": cmd.as_ref().ok(),
        "studio_installe": cmd.is_ok(),
        "mcp": false,
        "outils": [],
        "studios": [],
        "place_ouverte": false,
        "places": [],
        "erreur": cmd.as_ref().err().map(|e| format!("{e:#}")),
    });
    if cmd.is_err() {
        return d;
    }
    let r = s.connect().await;
    d["mcp"] = json!(!s.tools.is_empty());
    d["outils"] = json!(s
        .tools
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect::<Vec<_>>());
    d["studios"] = json!(s
        .studios
        .iter()
        .map(|x| json!({ "id": x.id, "nom": x.nom, "place_id": x.place_id }))
        .collect::<Vec<_>>());
    d["places"] = json!(s.studios.iter().map(|x| x.nom.clone()).collect::<Vec<_>>());
    if let Err(e) = r {
        d["erreur"] = json!(format!("{e:#}"));
        return d;
    }
    // Une place est ouverte si un Studio est relié au MCP (celle de la liaison si on la demande).
    let ouverte = if place.trim().is_empty() {
        !s.studios.is_empty() || s.choisi.is_some()
    } else {
        s.choisi.is_some()
    };
    d["place_ouverte"] = json!(ouverte);
    if ouverte && s.a_outil("get_studio_state") {
        if let Ok(e) = s.etat_jeu().await {
            d["etat"] = json!(e.chars().take(500).collect::<String>());
        }
    }
    d
}

/// Places ouvertes dans Roblox Studio (noms), pour relier une map. Vide si Studio est fermé ou introuvable.
pub async fn places_ouvertes(commande: Vec<String>) -> Vec<String> {
    let mut s = Studio::new(commande, "");
    if s.connect().await.is_err() {
        return vec![];
    }
    s.studios
        .iter()
        .filter_map(|x| {
            Some(x.nom.clone())
                .filter(|n| !n.is_empty())
                .or_else(|| x.place_id.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studios_lus_en_texte() {
        let l = lire_studios(
            "Connected Studio instances:\n- 12052026_1 (studio_id: abc-123, place_id: 93015743479529, active: true)\n- Studio ID: def-456 | Name: Lobby | Place ID: 42",
        );
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].id, json!("abc-123"));
        assert_eq!(l[0].nom, "12052026_1");
        assert_eq!(l[0].place_id.as_deref(), Some("93015743479529"));
        assert_eq!(l[1].nom, "Lobby");
        assert_eq!(choisir(&l, "93015743479529").unwrap().id, json!("abc-123"));
        assert!(lire_studios("Aucun Studio connecté.").is_empty());
    }

    #[test]
    fn studios_lus_et_choisis() {
        let l = lire_studios(
            r#"{"studios":[{"studio_id":"a1","name":"Ma Place","place_id":123},{"studio_id":"b2","name":"Autre.rbxl"}]}"#,
        );
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].id, json!("a1"));
        assert_eq!(l[0].place_id.as_deref(), Some("123"));
        assert_eq!(choisir(&l, "ma place").unwrap().id, json!("a1"));
        assert_eq!(choisir(&l, "Autre").unwrap().id, json!("b2"), "sans .rbxl");
        assert_eq!(
            choisir(&l, "123").unwrap().id,
            json!("a1"),
            "par identifiant de place"
        );
        assert!(choisir(&l, "Absente").is_none());
        assert!(choisir(&l, "").is_none(), "deux Studios : on ne devine pas");
        assert_eq!(choisir(&l[..1], "").unwrap().nom, "Ma Place");
        // Texte autour du JSON, tableau à la racine.
        let l = lire_studios("Studios :\n[{\"id\": 7, \"place_name\": \"P\"}]\n");
        assert_eq!(l[0].id, json!(7));
        assert_eq!(l[0].nom, "P");
        assert!(lire_studios("aucun studio").is_empty());
    }

    #[test]
    fn json_extrait_meme_emballe() {
        assert_eq!(extraire_json("POPJSON:{\"a\":1}").unwrap()["a"], 1);
        assert_eq!(
            extraire_json("Résultat : POPJSON:[1,2] fin").unwrap(),
            json!([1, 2])
        );
        assert_eq!(extraire_json("\"POPJSON:{\\\"a\\\":2}\"").unwrap()["a"], 2);
        assert_eq!(
            extraire_json("{\"result\":\"POPJSON:{\\\"a\\\":3}\"}").unwrap()["a"],
            3
        );
        assert!(extraire_json("erreur").is_none());
    }

    #[test]
    fn scripts_complets() {
        let s = script("poser", &json!({ "class": "Part" })).unwrap();
        assert!(s.starts_with("-- POP:op=poser\n"));
        assert!(s.contains("[=====[{\"class\":\"Part\"}]=====]"));
        assert!(s.contains("local function trouver") && s.contains("POPJSON:"));
        // Une source qui contient la fin de chaîne habituelle passe avec un niveau de plus.
        let s = script("ecrire_script", &json!({ "source": "x = [[a]=====]b]]" })).unwrap();
        assert!(s.contains("JSONDecode([======[{"), "{}", &s[..120]);
        assert!(s.contains("]======])"));
        assert!(script("inconnue", &json!({})).is_err());
        // Blender → Roblox : insertion avec la remise en forme commune.
        let s = script("inserer", &json!({ "asset_id": 12 })).unwrap();
        assert!(
            s.contains("InsertService")
                && s.contains("local function finir")
                && s.contains("ScaleTo")
        );
        assert!(script("adopter", &json!({ "avant": 3 }))
            .unwrap()
            .contains("local function finir"));
        assert!(!script("poser", &json!({}))
            .unwrap()
            .contains("local function finir"));
    }

    #[test]
    fn jouer_selon_le_schema() {
        let t = |p: Value| json!({ "inputSchema": { "properties": p } });
        let b = t(json!({ "studio_id": { "type": "string" }, "start": { "type": "boolean" } }));
        assert_eq!(args_jouer(&b, true), json!({ "start": true }));
        assert_eq!(args_jouer(&b, false), json!({ "start": false }));
        let s = t(json!({ "is_stop": { "type": "boolean" } }));
        assert_eq!(args_jouer(&s, true), json!({ "is_stop": false }));
        let e = t(
            json!({ "mode": { "type": "string", "enum": ["start_play", "run_server", "stop"] } }),
        );
        assert_eq!(args_jouer(&e, true), json!({ "mode": "start_play" }));
        assert_eq!(args_jouer(&e, false), json!({ "mode": "stop" }));
    }

    #[test]
    fn sous_linux_studio_n_existe_pas() {
        if cfg!(target_os = "linux") {
            let e = commande_par_defaut().unwrap_err();
            assert!(format!("{e}").contains("n'existe pas sous Linux"));
        }
    }
}
