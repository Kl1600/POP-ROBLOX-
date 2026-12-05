# Construire et tester dans Roblox Studio avec POP

Source : create.roblox.com/docs/studio/mcp (serveur MCP de Roblox Studio) et classe ScriptEditorService, vérifiés le
05/12/2026.

POP pilote la place ouverte dans Roblox Studio par le relais de votre humain (son serveur MCP intégré, activé dans
**Assistant › … › Manage MCP Servers › Enable Studio as MCP server**). Passez par les outils de POP : chaque action est
journalisée et s'annule avec `undo_action`. Demandez une place de test à l'humain avant tout essai risqué.

1. **Choisir la map** : `list_maps`, puis `use_map`.
2. **Vérifier Studio** : `studio_status` doit dire `connected` (place ouverte, MCP activé). Sinon, dites à l'humain
   d'ouvrir la place dans Studio et d'ouvrir POP Roblox ; n'insistez pas.
3. **Lire avant d'écrire** : `list_instances` (décor, services), `list_scripts` (chemin, classe, RunContext, lignes),
   `read_script` (source complète par identifiant ou chemin, ex. `ServerScriptService.Jeu`).
4. **Construire le décor** : `place_instance`, `update_instances`, `duplicate_instances` ; pour supprimer,
   `delete_instances` (un humain valide, rien n'est détruit : POP range dans `ServerStorage.POP_Corbeille`).
5. **Écrire le code** : `write_script` crée un script (class, name, parent) ou remplace **toute** sa source (id). Lisez
   d'abord la compétence `luau` (type de script et emplacement) et `client-serveur`. 200 000 octets au plus par
   script : au-delà, découpez en ModuleScripts. `undo_action` remet l'ancienne source.
6. **Vérifier vite** : `run_luau` exécute un extrait Luau en mode édition et rend la valeur ou l'erreur (ex.
   `return #workspace:GetChildren()`). Il n'est **pas annulable** et ses suppressions échappent à POP : jamais de
   `Destroy` ni de `Parent = nil` par `run_luau`, utilisez `delete_instances`.
7. **Test de jeu** : `start_playtest` (un seul appel, attendez la réponse), puis `playtest_output` : c'est là qu'on lit
   les `print`, les `warn` et les erreurs (avec le script et la ligne). **Ne dites jamais qu'un test a réussi sans
   avoir lu la sortie du dernier test.** Puis `stop_playtest` avant de modifier les scripts.
8. **Boucle** : corriger (`read_script` → `write_script`) → `start_playtest` → `playtest_output` → `stop_playtest`,
   jusqu'à zéro erreur.
9. **Enregistrer** : `save_place` enregistre comme Fichier › Enregistrer, **sans publier**, quand l'humain le veut.
   Publier reste à l'humain.
10. Notez ce que vous avez vérifié dans la tâche POP (`comment_task`) avant de la passer en `done`.

Pour information, sous les outils de POP : `start_playtest` et `stop_playtest` appellent `start_stop_play` de Studio,
`playtest_output` lit `get_console_output`, `save_place` appelle `save_place`, et les scripts et `run_luau` passent
par `execute_luau` (contexte `Edit`).
