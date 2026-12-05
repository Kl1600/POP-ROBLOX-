//! Vérifications automatiques des scripts Luau (#96, converti pour Roblox à l'étape 3), sur le dernier état connu de
//! la place : les instances `Script`, `LocalScript` et `ModuleScript` que le pilote de Roblox Studio remonte (étape 2),
//! avec leur chemin, leur classe, leur `RunContext` et leur source. Chaque problème a une gravité (« bloquant » ou
//! « à vérifier »), le script concerné et une explication en français.
//!
//! Règles vérifiées le 05/12/2026 dans create.roblox.com/docs : Script types and locations ; Data stores ; Developer
//! Products ; Remote events and callbacks ; Teleport between places ; Text filtering. Ce sont des recherches de texte
//! dans le code (commentaires retirés) : elles signalent, elles ne prouvent pas.
use crate::{
    access::map_ctx,
    auth::AuthUser,
    error::{ApiResult, AppError},
    uefn::snapshot,
    AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use regex::Regex;
use serde_json::{json, Value};

/// Un script de la place, lu avec souplesse dans une instance du dernier état connu.
#[derive(Debug, Clone)]
pub struct Script {
    /// Chemin à points (`ServerScriptService.Boutique`), sinon l'identifiant ou le nom.
    pub chemin: String,
    /// `Script`, `LocalScript` ou `ModuleScript`.
    pub classe: String,
    /// `Legacy` (défaut d'un `Script`), `Server` ou `Client`.
    pub run_context: String,
    pub source: String,
}

impl Script {
    /// Lit une instance : `path` ou `id`, `class`, `source`, `RunContext` dans `props` ou `run_context`. `None` si ce
    /// n'est pas un script.
    pub fn depuis(a: &Value) -> Option<Script> {
        let classe = a["class"].as_str().or(a["type"].as_str())?.to_string();
        if !matches!(classe.as_str(), "Script" | "LocalScript" | "ModuleScript") {
            return None;
        }
        let texte = |v: &Value| v.as_str().map(str::to_string);
        let chemin = texte(&a["path"])
            .or(texte(&a["id"]))
            .or(texte(&a["name"]))
            .unwrap_or_else(|| "?".into());
        let rc = texte(&a["run_context"])
            .or(texte(&a["props"]["RunContext"]))
            .or(texte(&a["RunContext"]))
            .unwrap_or_else(|| "Legacy".into());
        // « Enum.RunContext.Client » ou « Client ».
        let rc = rc.rsplit('.').next().unwrap_or("Legacy").to_string();
        let source = texte(&a["source"])
            .or(texte(&a["Source"]))
            .or(texte(&a["props"]["Source"]))
            .unwrap_or_default();
        Some(Script {
            chemin,
            classe,
            run_context: rc,
            source,
        })
    }

    /// Tourne sur le client : `LocalScript`, ou `Script` en `RunContext = Client`.
    fn client(&self) -> bool {
        self.classe == "LocalScript" || (self.classe == "Script" && self.run_context == "Client")
    }

    /// Premier élément du chemin (le service) : `ServerScriptService`, `ReplicatedStorage`…
    fn service(&self) -> &str {
        self.chemin
            .trim_start_matches("game.")
            .split(['.', '/'])
            .next()
            .unwrap_or("")
    }
}

/// Le code sans ses commentaires Luau (`--[[ … ]]`, `--[=[ … ]=]` et `-- …`). Les chaînes ne sont pas analysées : un
/// `--` dans une chaîne coupe la ligne, ce qui ne fait que masquer un problème, jamais en inventer.
pub fn sans_commentaires(code: &str) -> String {
    // Le moteur de regex n'a pas de référence arrière : on traite les niveaux 0 à 4 un par un.
    let mut t = code.to_string();
    for n in 0..=4 {
        let eg = "=".repeat(n);
        let re = Regex::new(&format!(r"(?s)--\[{eg}\[.*?\]{eg}\]")).unwrap();
        t = re.replace_all(&t, " ").into_owned();
    }
    Regex::new(r"--[^\n]*")
        .unwrap()
        .replace_all(&t, "")
        .into_owned()
}

fn probleme(gravite: &str, regle: &str, s: &Script, message: String) -> Value {
    json!({ "gravite": gravite, "regle": regle, "acteur": s.chemin, "nom": s.chemin, "message": message })
}

/// Les vérifications, des plus graves aux moins graves.
pub fn verifier(scripts: &[Script]) -> Vec<Value> {
    let mut out = vec![];
    let re = |p: &str| Regex::new(p).unwrap();
    let process_receipt = re(r"\.ProcessReceipt\s*=");
    let datastore = re(r#"DataStoreService"#);
    let appel_ds = re(r":(GetAsync|SetAsync|UpdateAsync|IncrementAsync|RemoveAsync)\s*\(");
    let teleport_vieux = re(r":(Teleport|TeleportPartyAsync)\s*\(");
    let teleport_async = re(r":TeleportAsync\s*\(");
    let texte_affiche = re(r"\.Text\s*=[^=]");
    let mut avec_receipt = vec![];
    for s in scripts {
        let code = sans_commentaires(&s.source);
        let client = s.client();
        // 1. Data stores côté client : erreur à l'exécution (Data stores).
        if client && datastore.is_match(&code) {
            out.push(probleme("bloquant", "datastore_client", s, format!(
                "« {} » tourne sur le client et utilise DataStoreService : seuls les scripts serveur y ont accès (erreur à l'exécution).", s.chemin
            )));
        }
        // 2. ProcessReceipt : un seul rappel, dans un script serveur (Developer Products).
        if process_receipt.is_match(&code) {
            if client {
                out.push(probleme("bloquant", "process_receipt_client", s, format!(
                    "« {} » définit MarketplaceService.ProcessReceipt sur le client : ce rappel se définit dans un Script de ServerScriptService.", s.chemin
                )));
            } else {
                avec_receipt.push(s);
            }
        }
        // 3. TeleportAsync : seulement depuis le serveur (Teleport between places).
        if client && teleport_async.is_match(&code) {
            out.push(probleme("bloquant", "teleport_client", s, format!(
                "« {} » appelle TeleportAsync sur le client : il ne s'appelle que depuis un script serveur (le client envoie un RemoteEvent, le serveur vérifie puis téléporte).", s.chemin
            )));
        }
        // 4. Script qui ne tourne pas à cet endroit (Script types and locations).
        let lieu = s.service();
        if s.classe == "LocalScript"
            && matches!(
                lieu,
                "ServerScriptService" | "ServerStorage" | "ReplicatedStorage"
            )
        {
            out.push(probleme("bloquant", "localscript_inactif", s, format!(
                "« {} » est un LocalScript dans {lieu} : il n'y tourne pas. Mettez-le dans StarterPlayerScripts, StarterCharacterScripts ou StarterGui, ou faites-en un Script en RunContext = Client dans ReplicatedStorage.", s.chemin
            )));
        }
        if s.classe == "Script"
            && s.run_context == "Legacy"
            && matches!(
                lieu,
                "ReplicatedStorage" | "ServerStorage" | "StarterPlayer"
            )
        {
            out.push(probleme("bloquant", "script_inactif", s, format!(
                "« {} » est un Script en RunContext = Legacy dans {lieu} : il n'y tourne pas. Mettez-le dans ServerScriptService, ou réglez son RunContext.", s.chemin
            )));
        }
        // 5. Achat donné sur un signal du client (Developer Products).
        if code.contains("PromptProductPurchaseFinished") {
            out.push(probleme("a_verifier", "achat_sur_signal", s, format!(
                "« {} » utilise PromptProductPurchaseFinished : il ne prouve pas l'achat. Donnez le produit seulement dans ProcessReceipt.", s.chemin
            )));
        }
        // 6. InvokeClient (Remote events and callbacks).
        if code.contains(":InvokeClient(") {
            out.push(probleme("a_verifier", "invoke_client", s, format!(
                "« {} » appelle InvokeClient : une erreur ou une déconnexion du client fait échouer le serveur, et un client qui ne répond pas le bloque. Préférez un RemoteEvent.", s.chemin
            )));
        }
        // 7. Méthodes de téléportation obsolètes (Teleport between places).
        if teleport_vieux.is_match(&code) {
            out.push(probleme("a_verifier", "teleport_obsolete", s, format!(
                "« {} » utilise une méthode de téléportation obsolète (Teleport, TeleportPartyAsync…) : utilisez TeleportAsync depuis le serveur.", s.chemin
            )));
        }
        // 8. Appels de data store sans pcall (Data stores).
        if datastore.is_match(&code) && appel_ds.is_match(&code) && !code.contains("pcall") {
            out.push(probleme("a_verifier", "datastore_sans_pcall", s, format!(
                "« {} » appelle un data store sans pcall : la requête peut échouer et arrêter le script.", s.chemin
            )));
        }
        // 9. Texte reçu d'un client et affiché sans filtrage (Text filtering).
        if code.contains("OnServerEvent")
            && texte_affiche.is_match(&code)
            && !code.contains("FilterStringAsync")
        {
            out.push(probleme("a_verifier", "texte_non_filtre", s, format!(
                "« {} » reçoit des données d'un client et affiche du texte sans TextService:FilterStringAsync : un texte écrit par un joueur doit être filtré.", s.chemin
            )));
        }
    }
    if avec_receipt.len() > 1 {
        let noms = avec_receipt
            .iter()
            .map(|s| s.chemin.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        for s in &avec_receipt {
            out.push(probleme("bloquant", "process_receipt_multiple", s, format!(
                "MarketplaceService.ProcessReceipt est défini dans plusieurs scripts ({noms}) : il ne se définit qu'une fois, par un seul script serveur."
            )));
        }
    }
    out.sort_by_key(|p| p["gravite"] != "bloquant");
    out
}

/// Vérifications de la map, avec le nombre de problèmes par gravité.
pub async fn rapport(st: &AppState, mid: i64) -> Result<Value, AppError> {
    let snap = snapshot(st, mid).await?;
    let scripts: Vec<Script> = snap.actors.iter().filter_map(Script::depuis).collect();
    let maj: Option<String> =
        sqlx::query_scalar("SELECT updated_at FROM uefn_state WHERE map_id = ?")
            .bind(mid)
            .fetch_optional(&st.db)
            .await?;
    let p = verifier(&scripts);
    let bloquants = p.iter().filter(|x| x["gravite"] == "bloquant").count();
    Ok(json!({
        "problemes": p, "bloquants": bloquants, "a_verifier": p.len() - bloquants,
        // « fichiers_verse » : nom lu par l'écran de vérification ; c'est le nombre de scripts Luau.
        "acteurs": snap.actors.len(), "fichiers_verse": scripts.len(), "scripts": scripts.len(), "etat_du": maj,
        "note": "Sur le dernier état connu de la place : les scripts que le pilote de Roblox Studio a remontés, avec leur source. Ce sont des recherches dans le code : elles signalent un risque, elles ne le prouvent pas.",
    }))
}

pub async fn get(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?;
    Ok(Json(rapport(&st, mid).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(chemin: &str, classe: &str, rc: &str, source: &str) -> Script {
        Script {
            chemin: chemin.into(),
            classe: classe.into(),
            run_context: rc.into(),
            source: source.into(),
        }
    }

    fn regles(p: &[Value]) -> Vec<String> {
        p.iter()
            .map(|x| x["regle"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn commentaires_retires() {
        let c = "local a = 1 -- DataStoreService\n--[[ DataStoreService\n]] --[==[ :InvokeClient( ]==] local b = 2";
        let t = sans_commentaires(c);
        assert!(
            !t.contains("DataStoreService") && !t.contains("InvokeClient"),
            "{t}"
        );
        assert!(t.contains("local a = 1") && t.contains("local b = 2"));
        // Rien n'est signalé pour du code en commentaire.
        let p = verifier(&[s(
            "StarterPlayer.StarterPlayerScripts.Ui",
            "LocalScript",
            "",
            c,
        )]);
        assert!(p.is_empty(), "{p:?}");
    }

    #[test]
    fn regles_bloquantes() {
        let ds = "local DataStoreService = game:GetService(\"DataStoreService\")\nlocal ok = pcall(function() return DataStoreService:GetDataStore(\"J\"):GetAsync(\"k\") end)";
        let p = verifier(&[
            s(
                "StarterPlayer.StarterPlayerScripts.Ui",
                "LocalScript",
                "",
                ds,
            ),
            s(
                "ReplicatedStorage.Client",
                "Script",
                "Client",
                "MarketplaceService.ProcessReceipt = function() end",
            ),
            s(
                "StarterGui.Portail",
                "LocalScript",
                "",
                "TeleportService:TeleportAsync(1, {p})",
            ),
            s("ServerStorage.Vieux", "LocalScript", "", "print(1)"),
            s("ReplicatedStorage.Serveur", "Script", "Legacy", "print(1)"),
        ]);
        let r = regles(&p);
        for x in [
            "datastore_client",
            "process_receipt_client",
            "teleport_client",
            "localscript_inactif",
            "script_inactif",
        ] {
            assert!(r.contains(&x.to_string()), "{x} manquant : {r:?}");
        }
        assert!(p.iter().all(|x| x["gravite"] == "bloquant"), "{p:?}");
        assert_eq!(p[0]["acteur"], "StarterPlayer.StarterPlayerScripts.Ui");
    }

    #[test]
    fn process_receipt_dans_plusieurs_scripts() {
        let c = "MarketplaceService.ProcessReceipt = function(r) return Enum.ProductPurchaseDecision.PurchaseGranted end";
        let un = verifier(&[s("ServerScriptService.Boutique", "Script", "Legacy", c)]);
        assert!(un.is_empty(), "{un:?}");
        let deux = verifier(&[
            s("ServerScriptService.Boutique", "Script", "Legacy", c),
            s("ServerScriptService.Autre", "Script", "Server", c),
        ]);
        assert_eq!(
            regles(&deux),
            ["process_receipt_multiple", "process_receipt_multiple"]
        );
        assert!(deux[0]["message"]
            .as_str()
            .unwrap()
            .contains("ServerScriptService.Autre"));
    }

    #[test]
    fn regles_a_verifier() {
        let p = verifier(&[
            s("ServerScriptService.A", "Script", "Legacy", "MarketplaceService.PromptProductPurchaseFinished:Connect(donner)"),
            s("ServerScriptService.B", "Script", "Legacy", "local r = Remote:InvokeClient(player)"),
            s("ServerScriptService.C", "Script", "Legacy", "TeleportService:Teleport(123, player)"),
            s("ServerScriptService.D", "Script", "Legacy", "local DataStoreService = game:GetService(\"DataStoreService\")\nlocal v = DataStoreService:GetDataStore(\"J\"):SetAsync(\"k\", 1)"),
            s("ServerScriptService.E", "Script", "Legacy", "Ev.OnServerEvent:Connect(function(p, t) panneau.Text = t end)"),
        ]);
        let r = regles(&p);
        assert_eq!(
            r,
            [
                "achat_sur_signal",
                "invoke_client",
                "teleport_obsolete",
                "datastore_sans_pcall",
                "texte_non_filtre"
            ]
        );
        assert!(p.iter().all(|x| x["gravite"] == "a_verifier"));
        // Corrigés : rien.
        let propre = verifier(&[
            s("ServerScriptService.C", "Script", "Legacy", "TeleportService:TeleportAsync(123, {player})"),
            s("ServerScriptService.E", "Script", "Legacy", "Ev.OnServerEvent:Connect(function(p, t) local f = TextService:FilterStringAsync(t, p.UserId) panneau.Text = f:GetNonChatStringForBroadcastAsync() end)"),
            s("ReplicatedStorage.Client", "Script", "Client", "print(1)"),
            s("ServerScriptService.Jeu", "Script", "Legacy", "if a == b then end"),
        ]);
        assert!(propre.is_empty(), "{propre:?}");
    }

    #[test]
    fn lecture_souple_des_instances() {
        let a = json!({ "path": "StarterGui.Menu", "class": "LocalScript", "source": "print(1)" });
        let x = Script::depuis(&a).unwrap();
        assert_eq!(
            (x.chemin.as_str(), x.classe.as_str(), x.run_context.as_str()),
            ("StarterGui.Menu", "LocalScript", "Legacy")
        );
        let b = json!({ "id": "ReplicatedStorage.Client", "class": "Script", "props": { "RunContext": "Enum.RunContext.Client", "Source": "x" } });
        let y = Script::depuis(&b).unwrap();
        assert_eq!((y.run_context.as_str(), y.source.as_str()), ("Client", "x"));
        assert!(Script::depuis(&json!({ "id": "Workspace.Part", "class": "Part" })).is_none());
    }

    #[tokio::test]
    async fn rapport_de_la_map() {
        let st = crate::test_state().await;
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
        crate::uefn::snapshot(&st, mid).await.unwrap();
        let instances = json!([
            { "path": "StarterPlayer.StarterPlayerScripts.Sauver", "class": "LocalScript", "source": "game:GetService(\"DataStoreService\")" },
            { "path": "Workspace.Sol", "class": "Part" }
        ]);
        sqlx::query("UPDATE uefn_state SET actors = ? WHERE map_id = ?")
            .bind(instances.to_string())
            .bind(mid)
            .execute(&st.db)
            .await
            .unwrap();
        let r = rapport(&st, mid).await.unwrap();
        assert_eq!(r["bloquants"], 1);
        assert_eq!(r["acteurs"], 2);
        assert_eq!(r["scripts"], 1);
        assert_eq!(r["fichiers_verse"], 1);
        assert_eq!(
            r["problemes"][0]["acteur"],
            "StarterPlayer.StarterPlayerScripts.Sauver"
        );
        assert_eq!(r["problemes"][0]["regle"], "datastore_client");
    }
}
