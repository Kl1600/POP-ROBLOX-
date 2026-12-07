//! Faux serveur MCP de Roblox Studio, pour les tests (aucun lien avec Roblox) : il parle MCP en stdio comme le vrai
//! (`StudioMCP` / `mcp.bat`), annonce les outils documentés par Roblox et simule une place en mémoire.
//!
//! `execute_luau` n'exécute pas de Luau : il reconnaît les scripts de POP par leur repère `-- POP:op=…`, lit leurs
//! paramètres JSON et applique l'opération à la place simulée, puis répond `POPJSON:{…}` comme le ferait le script.
//! Ce faux serveur prouve donc le chemin côté POP (protocole, `studio_id`, identifiants, annulation), pas le Luau
//! lui-même, qui reste à tester avec le vrai Roblox Studio.
//!
//! Variables : `FAUX_STUDIO_PLACE` (nom de la place, « Place de test » par défaut), `FAUX_STUDIO_SANS_STUDIO=1`
//! (aucun Studio ouvert).
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};

const STUDIO_ID: &str = "studio-1";

#[derive(Clone)]
struct Inst {
    nom: String,
    classe: String,
    /// Chemin du parent (`Workspace`, `ServerStorage.POP_Corbeille`…).
    parent: String,
    pop: Option<String>,
    pos: [f64; 3],
    rot: [f64; 3],
    taille: [f64; 3],
    props: serde_json::Map<String, Value>,
    /// Source d'un script (Script, LocalScript, ModuleScript).
    source: String,
    run_context: Option<String>,
}

fn est_script(classe: &str) -> bool {
    matches!(classe, "Script" | "LocalScript" | "ModuleScript")
}

fn lignes(src: &str) -> usize {
    src.lines().count()
}

struct Place {
    /// Clé : numéro de création (ordre stable).
    inst: BTreeMap<u64, Inst>,
    n: u64,
    guid: u64,
    sortie: Vec<String>,
    en_jeu: bool,
}

impl Place {
    fn chemin(&self, i: &Inst) -> String {
        format!("{}.{}", i.parent, i.nom)
    }
    fn ident(&self, i: &Inst) -> String {
        match &i.pop {
            Some(g) => format!("pop:{g}"),
            None => self.chemin(i),
        }
    }
    fn dans_corbeille(i: &Inst) -> bool {
        i.parent.starts_with("ServerStorage.POP_Corbeille")
    }
    fn trouver(&self, id: &str) -> Option<u64> {
        self.inst
            .iter()
            .find(|(_, i)| {
                !Self::dans_corbeille(i) && (self.ident(i) == id || self.chemin(i) == id)
            })
            .map(|(k, _)| *k)
    }
    fn nouveau_guid(&mut self) -> String {
        self.guid += 1;
        format!("g{}", self.guid)
    }
    fn fiche(&self, i: &Inst) -> Value {
        let part = i.classe != "Model" && i.classe != "Folder" && !est_script(&i.classe);
        let genre = if est_script(&i.classe) {
            "script"
        } else if part {
            "part"
        } else {
            "model"
        };
        let mut f = json!({ "id": self.ident(i), "name": i.nom, "type": genre, "class": i.classe,
            "folder": i.parent, "hidden": false, "tags": [], "options": [], "props": i.props, "events": [] });
        if part {
            f["transform"] = json!({ "location": i.pos, "rotation": i.rot, "scale": i.taille });
        }
        f
    }
    fn info_script(&self, i: &Inst) -> Value {
        json!({ "id": self.ident(i), "path": self.chemin(i), "class": i.classe, "run_context": i.run_context,
            "lines": lignes(&i.source), "chars": i.source.len() })
    }
    /// Scripts sous l'instance `chemin` (descendants).
    fn scripts_sous(&self, chemin: &str) -> Vec<Value> {
        self.inst
            .values()
            .filter(|i| {
                est_script(&i.classe)
                    && (i.parent == chemin || i.parent.starts_with(&format!("{chemin}.")))
            })
            .map(|i| self.info_script(i))
            .collect()
    }
    /// Enfants directs de Workspace, dans l'ordre de création.
    fn enfants_workspace(&self) -> Vec<u64> {
        self.inst
            .iter()
            .filter(|(_, i)| i.parent == "Workspace")
            .map(|(k, _)| *k)
            .collect()
    }
    fn ajouter(&mut self, i: Inst) -> u64 {
        self.n += 1;
        self.inst.insert(self.n, i);
        self.n
    }
}

/// Script caché dans un asset inséré.
fn script_cache(parent: &str) -> Inst {
    Inst {
        nom: "Script".into(),
        classe: "Script".into(),
        parent: parent.into(),
        pop: None,
        pos: [0.0; 3],
        rot: [0.0; 3],
        taille: [0.0; 3],
        props: Default::default(),
        source: "print('script de l\'asset')".into(),
        run_context: Some("Legacy".into()),
    }
}

/// Image PNG de 1 × 1 pixel, rendue par le faux `screen_capture`.
const PNG_1PX: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

fn vec3(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ])
}

fn op(place: &mut Place, op: &str, a: &Value) -> Result<Value, String> {
    let ids: Vec<String> = a["ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect();
    let mut r = json!({});
    match op {
        "lister" => {
            r["actors"] = json!(place
                .inst
                .values()
                .filter(|i| !Place::dans_corbeille(i))
                .map(|i| place.fiche(i))
                .collect::<Vec<_>>());
        }
        "fiches" => {
            let (mut f, mut m) = (vec![], vec![]);
            for id in &ids {
                match place.trouver(id) {
                    Some(k) => f.push(place.fiche(&place.inst[&k])),
                    None => m.push(id.clone()),
                }
            }
            r = json!({ "actors": f, "missing": m });
        }
        "modifier" => {
            let (mut f, mut m, mut renames) = (vec![], vec![], serde_json::Map::new());
            let mut echecs: Vec<String> = vec![];
            for p in a["patches"].as_array().into_iter().flatten() {
                let id = p["id"].as_str().unwrap_or("");
                let Some(k) = place.trouver(id) else {
                    m.push(id.to_string());
                    continue;
                };
                if place.inst[&k].pop.is_none() {
                    let avant = place.chemin(&place.inst[&k]);
                    let g = place.nouveau_guid();
                    place.inst.get_mut(&k).unwrap().pop = Some(g.clone());
                    renames.insert(avant, json!(format!("pop:{g}")));
                }
                let ch = &p["changes"];
                let i = place.inst.get_mut(&k).unwrap();
                if let Some(n) = ch["name"].as_str() {
                    i.nom = n.into();
                }
                if let Some(t) = ch["transform"].as_object() {
                    if let Some(v) = t.get("location").and_then(vec3) {
                        i.pos = v;
                    }
                    if let Some(v) = t.get("rotation").and_then(vec3) {
                        i.rot = v;
                    }
                    if let Some(v) = t.get("scale").and_then(vec3) {
                        i.taille = v;
                    }
                }
                for (k2, v) in ch["props"].as_object().into_iter().flatten() {
                    if k2 == "Inconnue" {
                        echecs.push(format!("{} · {k2} : propriété inconnue", i.nom));
                    } else {
                        i.props.insert(k2.clone(), v.clone());
                    }
                }
                f.push(k);
            }
            let fiches: Vec<Value> = if echecs.is_empty() {
                f.iter().map(|k| place.fiche(&place.inst[k])).collect()
            } else {
                vec![]
            };
            r = json!({ "actors": fiches, "missing": m, "echecs": echecs, "renames": renames });
        }
        // Blender → Roblox : InsertService:LoadAsset simulé ; l'asset 404 n'appartient pas au créateur.
        "inserer" => {
            let id = a["asset_id"].as_i64().unwrap_or(0);
            if id == 404 || id == 405 {
                return Err(format!(
                    "POP_LOADASSET:User is not authorized to access Asset {id}"
                ));
            }
            let attendu = vec3(&a["attendu"]).unwrap_or([4.0, 4.0, 4.0]);
            let mut props = serde_json::Map::from_iter([("Anchored".to_string(), json!(true))]);
            if let Some(t) = a["texture"].as_str() {
                props.insert("TextureID".into(), json!(t));
            }
            let i = Inst {
                nom: a["name"].as_str().unwrap_or("Model").into(),
                classe: "Model".into(),
                parent: a["folder"]
                    .as_str()
                    .filter(|f| !f.is_empty())
                    .unwrap_or("Workspace")
                    .into(),
                pop: Some(place.nouveau_guid()),
                pos: vec3(&a["location"]).unwrap_or([0.0; 3]),
                rot: [0.0; 3],
                taille: attendu,
                props,
                source: String::new(),
                run_context: None,
            };
            let ident = place.ident(&i);
            let f = place.fiche(&i);
            let chemin = place.chemin(&i);
            place.ajouter(i);
            // L'asset 556 cache un script (comme un modèle du Creator Store).
            if id == 556 {
                place.ajouter(script_cache(&chemin));
            }
            // Importé 3,57 fois trop grand (mètres lus comme studs), remis à la taille attendue.
            r = json!({ "id": ident, "actors": [f], "echelle": 0.28, "textures": if a["texture"].is_null() { 0 } else { 1 }, "meshparts": 1, "taille": attendu, "scripts": place.scripts_sous(&chemin) });
        }
        "compter" => {
            r["n"] = json!(place.enfants_workspace().len());
        }
        // Après l'outil insert_asset : le nouvel enfant de Workspace, sans identifiant de POP, est adopté.
        "adopter" => {
            let avant = a["avant"].as_u64().unwrap_or(0) as usize;
            let enfants = place.enfants_workspace();
            let k = enfants
                .iter()
                .skip(avant)
                .rev()
                .find(|k| {
                    let i = &place.inst[k];
                    i.pop.is_none() && matches!(i.classe.as_str(), "Model" | "Part")
                })
                .copied()
                .ok_or("Studio n'a rien inséré dans Workspace")?;
            let ancien = place.chemin(&place.inst[&k]);
            let g = place.nouveau_guid();
            let i = place.inst.get_mut(&k).unwrap();
            i.pop = Some(g);
            if let Some(n) = a["name"].as_str().filter(|n| !n.is_empty()) {
                i.nom = n.into();
            }
            if let Some(v) = vec3(&a["location"]) {
                i.pos = v;
            }
            let nouveau = place.chemin(&place.inst[&k]);
            for j in place.inst.values_mut() {
                if j.parent == ancien || j.parent.starts_with(&format!("{ancien}.")) {
                    j.parent = format!("{nouveau}{}", &j.parent[ancien.len()..]);
                }
            }
            let i = place.inst[&k].clone();
            r = json!({ "id": place.ident(&i), "actors": [place.fiche(&i)], "textures": 0, "meshparts": 0, "taille": [4.0, 4.0, 4.0], "scripts": place.scripts_sous(&nouveau) });
        }
        "poser" => {
            let mut i = if let Some(like) = a["like"].as_str().filter(|l| !l.is_empty()) {
                let k = place
                    .trouver(like)
                    .ok_or_else(|| format!("instance modèle introuvable : {like}"))?;
                place.inst[&k].clone()
            } else {
                Inst {
                    nom: a["class"].as_str().unwrap_or("Part").into(),
                    classe: a["class"].as_str().unwrap_or("Part").into(),
                    parent: "Workspace".into(),
                    pop: None,
                    pos: [0.0; 3],
                    rot: [0.0; 3],
                    taille: [4.0, 1.0, 2.0],
                    props: serde_json::Map::from_iter([("Anchored".to_string(), json!(true))]),
                    source: String::new(),
                    run_context: None,
                }
            };
            i.pop = Some(place.nouveau_guid());
            if let Some(n) = a["name"].as_str() {
                i.nom = n.into();
            }
            if let Some(f) = a["folder"].as_str().filter(|f| !f.is_empty()) {
                i.parent = f.into();
            }
            if let Some(v) = vec3(&a["location"]) {
                i.pos = v;
            }
            if let Some(v) = vec3(&a["rotation"]) {
                i.rot = v;
            }
            if let Some(v) = vec3(&a["size"]) {
                i.taille = v;
            }
            let id = place.ident(&i);
            let f = place.fiche(&i);
            place.ajouter(i);
            r = json!({ "id": id, "actors": [f] });
        }
        "dupliquer" => {
            let (mut nouveaux, mut fiches, mut m) = (vec![], vec![], vec![]);
            for id in &ids {
                match place.trouver(id) {
                    Some(k) => {
                        let mut i = place.inst[&k].clone();
                        i.pop = Some(place.nouveau_guid());
                        nouveaux.push(place.ident(&i));
                        fiches.push(place.fiche(&i));
                        place.ajouter(i);
                    }
                    None => m.push(id.clone()),
                }
            }
            r = json!({ "ids": nouveaux, "actors": fiches, "missing": m });
        }
        "supprimer" => {
            let (mut saved, mut m) = (vec![], vec![]);
            for id in &ids {
                match place.trouver(id) {
                    Some(k) => {
                        if place.inst[&k].pop.is_none() {
                            let g = place.nouveau_guid();
                            place.inst.get_mut(&k).unwrap().pop = Some(g);
                        }
                        let i = place.inst.get_mut(&k).unwrap();
                        saved.push(json!({ "id": id, "pop": i.pop, "parent": i.parent, "parent_chemin": i.parent }));
                        i.parent = "ServerStorage.POP_Corbeille".into();
                    }
                    None => m.push(id.clone()),
                }
            }
            r = json!({ "saved": saved, "missing": m });
        }
        "restaurer" => {
            let (mut ids2, mut fiches, mut m) = (vec![], vec![], vec![]);
            for s in a["saved"].as_array().into_iter().flatten() {
                let k = place
                    .inst
                    .iter()
                    .find(|(_, i)| {
                        Place::dans_corbeille(i) && i.pop.as_deref() == s["pop"].as_str()
                    })
                    .map(|(k, _)| *k);
                match k {
                    Some(k) => {
                        let i = place.inst.get_mut(&k).unwrap();
                        i.parent = s["parent"].as_str().unwrap_or("Workspace").into();
                        let i = place.inst[&k].clone();
                        ids2.push(place.ident(&i));
                        fiches.push(place.fiche(&i));
                    }
                    None => m.push(s["id"].clone()),
                }
            }
            r = json!({ "ids": ids2, "actors": fiches, "missing": m });
        }
        "selectionner" => {
            r["n"] = json!(ids.iter().filter(|i| place.trouver(i).is_some()).count());
        }
        "scripts" => {
            let q = a["query"].as_str().unwrap_or("").to_lowercase();
            r["scripts"] = json!(place
                .inst
                .values()
                .filter(|i| !Place::dans_corbeille(i) && est_script(&i.classe))
                .map(|i| place.info_script(i))
                .filter(|s| q.is_empty()
                    || format!("{} {}", s["path"], s["class"])
                        .to_lowercase()
                        .contains(&q))
                .collect::<Vec<_>>());
        }
        "lire_script" => {
            let id = a["id"].as_str().unwrap_or("");
            let k = place
                .trouver(id)
                .ok_or_else(|| format!("script introuvable : {id}"))?;
            let i = &place.inst[&k];
            if !est_script(&i.classe) {
                return Err(format!("{} n'est pas un script", place.chemin(i)));
            }
            r = place.info_script(i);
            r["source"] = json!(i.source);
        }
        "ecrire_script" => {
            let src = a["source"].as_str().unwrap_or("").to_string();
            let k = if let Some(id) = a["id"].as_str().filter(|x| !x.is_empty()) {
                Some(
                    place
                        .trouver(id)
                        .ok_or_else(|| format!("script introuvable : {id}"))?,
                )
            } else {
                // Parent : identifiant d'une instance, sinon un chemin (service).
                let p = a["parent"].as_str().unwrap_or("");
                let parent = place
                    .trouver(p)
                    .map(|k| place.chemin(&place.inst[&k]))
                    .unwrap_or_else(|| p.to_string());
                let nom = a["name"].as_str().unwrap_or("");
                let k = place.trouver(&format!("{parent}.{nom}"));
                if let Some(k) = k {
                    if place.inst[&k].classe != a["class"].as_str().unwrap_or("") {
                        return Err(format!(
                            "{parent}.{nom} existe déjà, en {}",
                            place.inst[&k].classe
                        ));
                    }
                }
                k.or_else(|| {
                    let mut i = Inst {
                        nom: nom.into(),
                        classe: a["class"].as_str().unwrap_or("Script").into(),
                        parent,
                        pop: None,
                        pos: [0.0; 3],
                        rot: [0.0; 3],
                        taille: [0.0; 3],
                        props: Default::default(),
                        source: String::new(),
                        run_context: None,
                    };
                    if i.classe == "Script" {
                        i.run_context = Some("Legacy".into());
                    }
                    i.pop = Some(place.nouveau_guid());
                    r["created"] = json!(true);
                    Some(place.ajouter(i))
                })
            };
            let k = k.unwrap();
            if !est_script(&place.inst[&k].classe) {
                return Err(format!(
                    "{} n'est pas un script",
                    place.chemin(&place.inst[&k])
                ));
            }
            let mut removed = vec![];
            if r["created"] != true {
                r["created"] = json!(false);
                r["old_source"] = json!(place.inst[&k].source);
                r["old_run_context"] = json!(place.inst[&k].run_context);
                if place.inst[&k].pop.is_none() {
                    removed.push(place.chemin(&place.inst[&k]));
                    let g = place.nouveau_guid();
                    place.inst.get_mut(&k).unwrap().pop = Some(g);
                }
            }
            let i = place.inst.get_mut(&k).unwrap();
            i.source = src;
            if let Some(rc) = a["run_context"].as_str() {
                if i.classe == "Script" {
                    i.run_context = Some(rc.into());
                }
            }
            let i = place.inst[&k].clone();
            let info = place.info_script(&i);
            for c in ["id", "path", "class", "run_context", "lines"] {
                r[c] = info[c].clone();
            }
            r["removed"] = json!(removed);
            r["methode"] = json!("UpdateSourceAsync");
            r["actors"] = json!([place.fiche(&i)]);
        }
        // Vérification de syntaxe (loadstring simulé) : « @@ » est l'erreur de syntaxe du faux Studio.
        "verifier" => {
            if std::env::var("FAUX_STUDIO_SANS_LOADSTRING").as_deref() == Ok("1") {
                r["dispo"] = json!(false);
            } else {
                let code = a["code"].as_str().unwrap_or("");
                r["dispo"] = json!(true);
                match code.lines().position(|l| l.contains("@@")) {
                    Some(n) => {
                        r["ok"] = json!(false);
                        r["erreur"] = json!(format!(
                            "POP:{}: Expected identifier when parsing expression, got '@'",
                            n + 1
                        ));
                    }
                    None => r["ok"] = json!(true),
                }
            }
        }
        "corbeille" => {
            let dedans: Vec<&Inst> = place
                .inst
                .values()
                .filter(|i| i.parent == "ServerStorage.POP_Corbeille")
                .collect();
            r = json!({ "n": dedans.len(), "descendants": dedans.len() });
        }
        "vider_corbeille" => {
            let avant = place.inst.len();
            place.inst.retain(|_, i| !Place::dans_corbeille(i));
            r["n"] = json!(avant - place.inst.len());
        }
        _ => return Err(format!("script inconnu : {op}")),
    }
    Ok(r)
}

fn outil(nom: &str, desc: &str, props: Value) -> Value {
    json!({ "name": nom, "description": desc, "inputSchema": { "type": "object", "properties": props } })
}

fn outils() -> Vec<Value> {
    let sid = json!({ "type": "string", "description": "Studio instance ID" });
    vec![
        outil(
            "list_roblox_studios",
            "Lists connected Studio instances",
            json!({}),
        ),
        outil(
            "execute_luau",
            "Runs Luau code",
            json!({ "studio_id": sid, "datamodel_type": { "type": "string", "enum": ["Edit", "Client", "Server"] }, "code": { "type": "string" } }),
        ),
        outil(
            "script_read",
            "Reads a script",
            json!({ "studio_id": sid, "path": { "type": "string" } }),
        ),
        outil(
            "start_stop_play",
            "Starts or stops a playtest",
            json!({ "studio_id": sid, "mode": { "type": "string", "enum": ["start_play", "run_server", "stop"] } }),
        ),
        outil(
            "get_console_output",
            "Output log",
            json!({ "studio_id": sid }),
        ),
        outil(
            "get_studio_state",
            "Play state",
            json!({ "studio_id": sid }),
        ),
        outil("save_place", "Saves the place", json!({ "studio_id": sid })),
        outil(
            "search_game_tree",
            "Instance hierarchy",
            json!({ "studio_id": sid }),
        ),
        // Schémas repris de ceux qu'annonce Roblox Studio (noms et types), raccourcis.
        outil(
            "screen_capture",
            "Capture current edit-time screen, return the image data.",
            json!({ "studio_id": sid, "capture_id": { "type": "string" }, "camera_position": { "type": "array", "items": { "type": "number" } }, "look_at_position": { "type": "array", "items": { "type": "number" } } }),
        ),
        outil(
            "character_navigation",
            "Navigate the character to the given position, or instance.",
            json!({ "studio_id": sid, "datamodel_type": { "type": "string", "enum": ["Client"] }, "instance_path": { "type": "string" }, "x": { "type": "number" }, "y": { "type": "number" }, "z": { "type": "number" }, "speed_multiplier": { "type": "number" } }),
        ),
        outil(
            "user_keyboard_input",
            "Send one or more keyboard inputs to the game in order.",
            json!({ "studio_id": sid, "datamodel_type": { "type": "string", "enum": ["Client"] }, "actions": { "type": "array", "items": { "type": "object", "properties": {
                "action": { "type": "string", "enum": ["keyDown", "keyUp", "keyPress", "textInput", "wait"] },
                "key_code": { "type": "string", "enum": ["Space", "W", "A", "S", "D", "E", "Return"] },
                "text_inputs": { "type": "string" }, "wait_time_ms": { "type": "number" } } } } }),
        ),
        outil(
            "user_mouse_input",
            "Send one or more mouse actions in order.",
            json!({ "studio_id": sid, "datamodel_type": { "type": "string", "enum": ["Client"] }, "actions": { "type": "array", "items": { "type": "object", "properties": {
                "action": { "type": "string", "enum": ["moveTo", "mouseButtonDown", "mouseButtonUp", "mouseButtonClick", "scrollUp", "scrollDown", "wait"] },
                "mouse_button": { "type": "string", "enum": ["left", "right"] },
                "x": { "type": "number" }, "y": { "type": "number" }, "instance_path": { "type": "string" }, "wait_time_ms": { "type": "number" } } } } }),
        ),
        outil(
            "search_asset",
            "Searches for assets across Creator Store and Creator Inventory.",
            json!({ "studio_id": sid, "query": { "type": "string" }, "assetType": { "type": "string", "enum": ["Model", "Audio", "Mesh", "MeshPart", "Image", "Decal", "Video", "Package"] }, "maxResults": { "type": "number" }, "scope": { "type": "string", "enum": ["auto", "creator_store", "user", "group", "universe"] }, "priceFilter": { "type": "string", "enum": ["free", "paid", "all"] } }),
        ),
        outil(
            "insert_asset",
            "Inserts an asset into the game by its numeric Roblox asset ID.",
            json!({ "studio_id": sid, "assetId": { "type": "string" }, "assetName": { "type": "string" }, "assetType": { "type": "string" }, "parentPath": { "type": "string" } }),
        ),
    ]
}

fn texte(t: impl Into<String>, erreur: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": t.into() }], "isError": erreur })
}

fn appel(place: &mut Place, nom: &str, a: &Value) -> Value {
    if nom != "list_roblox_studios" && a["studio_id"] != STUDIO_ID {
        return texte(
            format!("studio_id manquant ou inconnu : {}", a["studio_id"]),
            true,
        );
    }
    match nom {
        "list_roblox_studios" => {
            if std::env::var("FAUX_STUDIO_SANS_STUDIO").as_deref() == Ok("1") {
                return texte("[]", false);
            }
            let p = std::env::var("FAUX_STUDIO_PLACE").unwrap_or_else(|_| "Place de test".into());
            if std::env::var("FAUX_STUDIO_DEUX").as_deref() == Ok("1") {
                return texte(
                    &json!({ "studios": [
                        { "studio_id": STUDIO_ID, "name": p, "place_id": 0 },
                        { "studio_id": "studio-2", "name": "Deuxième place", "place_id": 0 }
                    ] })
                    .to_string(),
                    false,
                );
            }
            texte(
                json!({ "studios": [{ "studio_id": STUDIO_ID, "name": p, "place_id": 0 }] })
                    .to_string(),
                false,
            )
        }
        "execute_luau" => {
            if a["datamodel_type"] != "Edit" {
                return texte("datamodel_type requis", true);
            }
            // Comme le vrai Studio (vu par l'agent de Kl1600) : pas de modèle « Edit » pendant un test.
            if place.en_jeu {
                return texte("Edit datamodel is not available in Play mode", true);
            }
            let code = a["code"].as_str().unwrap_or("");
            let Some(o) = code
                .lines()
                .next()
                .and_then(|l| l.strip_prefix("-- POP:op="))
            else {
                // Luau de l'agent (`run_luau`) : pas exécuté ; `error(` simule une erreur, le reste un succès.
                if code.contains("@@") {
                    return texte("Failed to parse command code", true);
                }
                if code.contains("error(") {
                    return texte("Erreur Luau simulée", true);
                }
                place
                    .sortie
                    .push(format!("Luau exécuté ({} caractères)", code.len()));
                return texte(format!("Luau simulé : {} caractères", code.len()), false);
            };
            // Paramètres dans une chaîne longue `[==…==[ … ]==…==]`, de niveau variable.
            let args = code
                .split_once("JSONDecode([")
                .and_then(|(_, r)| {
                    let n = r.chars().take_while(|c| *c == '=').count();
                    let e = "=".repeat(n);
                    r.strip_prefix(&format!("{e}["))?
                        .split_once(&format!("]{e}]"))
                        .map(|(j, _)| j.to_string())
                })
                .and_then(|j| serde_json::from_str::<Value>(&j).ok())
                .unwrap_or(Value::Null);
            match op(place, o, &args) {
                Ok(r) => texte(format!("POPJSON:{r}"), false),
                Err(e) => texte(e, true),
            }
        }
        "start_stop_play" => {
            let start = a["mode"] == "start_play";
            place.en_jeu = start;
            place.sortie.push(if start {
                "Partie lancée".into()
            } else {
                "Partie arrêtée".to_string()
            });
            texte(
                if start {
                    "Playtest started"
                } else {
                    "Playtest stopped"
                },
                false,
            )
        }
        "get_console_output" => texte(place.sortie.join("\n"), false),
        // Format du vrai Studio en édition (lu le 06/12/2026) ; en test, le texte exact reste à vérifier.
        "get_studio_state" => {
            if std::env::var("FAUX_STUDIO_SANS_ETAT").as_deref() == Ok("1") {
                return texte("outil non simulé", true);
            }
            texte(
                if place.en_jeu {
                    "- Current Studio Mode: Play\n- Available DataModels: Client, Server\n- Focused DataModel in the viewport: Client"
                } else {
                    "- Current Studio Mode: Edit\n- Available DataModels: Edit\n- Focused DataModel in the viewport: Edit"
                },
                false,
            )
        }
        "save_place" => texte("Place saved", false),
        "screen_capture" => {
            if a["capture_id"].as_str().unwrap_or("").is_empty() {
                return texte("capture_id is required", true);
            }
            let quoi = format!(
                "Captured {} camera={} look_at={}",
                a["capture_id"].as_str().unwrap_or(""),
                a["camera_position"],
                a["look_at_position"]
            );
            // Variante : Studio écrit l'image dans un fichier et en donne le chemin.
            if let Ok(f) = std::env::var("FAUX_STUDIO_CAPTURE_FICHIER") {
                use base64::Engine;
                let o = base64::engine::general_purpose::STANDARD
                    .decode(PNG_1PX)
                    .unwrap();
                std::fs::write(&f, o).ok();
                return texte(format!("{quoi}. Saved to \"{f}\""), false);
            }
            json!({ "content": [{ "type": "text", "text": quoi }, { "type": "image", "data": PNG_1PX, "mimeType": "image/png" }], "isError": false })
        }
        "character_navigation" | "user_keyboard_input" | "user_mouse_input" => {
            if !place.en_jeu || a["datamodel_type"] != "Client" {
                return texte("Client datamodel is not available: start play first", true);
            }
            let quoi = if nom == "character_navigation" {
                format!(
                    "Personnage → {}",
                    a["instance_path"]
                        .as_str()
                        .map(String::from)
                        .unwrap_or_else(|| format!("{},{},{}", a["x"], a["y"], a["z"]))
                )
            } else {
                format!(
                    "{nom} : {} actions",
                    a["actions"].as_array().map(|v| v.len()).unwrap_or(0)
                )
            };
            place.sortie.push(quoi.clone());
            texte(quoi, false)
        }
        "search_asset" => {
            if a["query"].as_str().unwrap_or("") == "erreur" {
                return texte("Search failed", true);
            }
            texte(
                json!({ "results": [
                    { "assetId": "111", "name": "Arbre", "assetType": "Model", "source": "creator_store", "price": 0,
                      "thumbnailUrl": "https://thumbnails.roblox.com/v1/assets?assetIds=111&size=420x420&format=Png" },
                    { "assetId": 222, "name": "Porte", "assetType": "Model", "source": "creator_store", "price": 0, "hasScripts": true },
                    { "assetId": "333", "name": "Banc", "assetType": "Model", "source": "creator_store", "price": 0 }
                ], "context": { "scope": a["scope"], "query": a["query"] } })
                .to_string(),
                false,
            )
        }
        "insert_asset" => {
            let id = a["assetId"].as_str().unwrap_or("");
            if id == "404" {
                return texte(format!("User is not authorized to access Asset {id}"), true);
            }
            let nom = a["assetName"]
                .as_str()
                .map(String::from)
                .unwrap_or_else(|| format!("Asset{id}"));
            place.ajouter(Inst {
                nom: nom.clone(),
                classe: "Model".into(),
                parent: "Workspace".into(),
                pop: None,
                pos: [0.0; 3],
                rot: [0.0; 3],
                taille: [4.0; 3],
                props: Default::default(),
                source: String::new(),
                run_context: None,
            });
            place.ajouter(script_cache(&format!("Workspace.{nom}")));
            texte(format!("Inserted asset {id} as {nom}"), false)
        }
        _ => texte("outil non simulé", true),
    }
}

fn main() {
    let mut place = Place {
        inst: BTreeMap::new(),
        n: 0,
        guid: 0,
        sortie: vec![],
        en_jeu: false,
    };
    place.ajouter(Inst {
        nom: "Baseplate".into(),
        classe: "Part".into(),
        parent: "Workspace".into(),
        pop: None,
        pos: [0.0, -10.0, 0.0],
        rot: [0.0; 3],
        taille: [512.0, 20.0, 512.0],
        props: serde_json::Map::from_iter([("Anchored".to_string(), json!(true))]),
        source: String::new(),
        run_context: None,
    });
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    // Comme un vrai programme, il peut écrire autre chose que du JSON : le client doit l'ignorer.
    writeln!(out, "Faux Studio MCP prêt").ok();
    out.flush().ok();
    let mut ping_envoye = false;
    for ligne in stdin.lock().lines() {
        let Ok(ligne) = ligne else { break };
        let Ok(v) = serde_json::from_str::<Value>(&ligne) else {
            continue;
        };
        let Some(id) = v.get("id").cloned() else {
            continue; // notification
        };
        if v.get("method").is_none() {
            continue; // réponse du client (à notre ping)
        }
        let p = &v["params"];
        let res = match v["method"].as_str().unwrap_or("") {
            "initialize" => {
                json!({ "protocolVersion": "2025-06-18", "capabilities": { "tools": {} }, "serverInfo": { "name": "faux-studio", "version": "0" } })
            }
            "ping" => json!({}),
            "tools/list" => {
                // Une requête du serveur au client avant la réponse : le client doit y répondre et continuer.
                if !ping_envoye {
                    ping_envoye = true;
                    writeln!(
                        out,
                        "{}",
                        json!({ "jsonrpc": "2.0", "id": "srv-1", "method": "ping" })
                    )
                    .ok();
                }
                // Deux pages : le client doit suivre `nextCursor`.
                let t = outils();
                if p["cursor"] == "2" {
                    json!({ "tools": t[4..] })
                } else {
                    json!({ "tools": t[..4], "nextCursor": "2" })
                }
            }
            "tools/call" => appel(
                &mut place,
                p["name"].as_str().unwrap_or(""),
                &p["arguments"],
            ),
            m => {
                writeln!(out, "{}", json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("méthode inconnue : {m}") } })).ok();
                out.flush().ok();
                continue;
            }
        };
        writeln!(
            out,
            "{}",
            json!({ "jsonrpc": "2.0", "id": id, "result": res })
        )
        .ok();
        out.flush().ok();
    }
}
