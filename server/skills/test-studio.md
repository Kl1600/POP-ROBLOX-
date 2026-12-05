# Tester dans Roblox Studio et lire la sortie

Source : create.roblox.com/docs/studio/mcp (serveur MCP de Roblox Studio), vérifié le 05/12/2026.

Roblox Studio a un serveur MCP intégré. L'humain l'active : **Assistant › … › Manage MCP Servers › Enable Studio as
MCP server** ; un voyant vert confirme qu'un client est connecté. Il tourne en local (transport `stdio`). Si les outils
n'apparaissent pas : redémarrer Studio et le client MCP. Ses outils agissent sur la place ouverte : demandez une place
de test à l'humain avant tout essai qui modifie quelque chose.

1. **Trouver Studio** : `list_roblox_studios` (instances ouvertes, avec leur identifiant et le `PlaceId`), puis
   `set_active_studio` si plusieurs Studio sont ouverts.
2. **Lire avant d'écrire** : `search_game_tree` (arbre des instances, filtres et profondeur), `inspect_instance`
   (propriétés, attributs, enfants), `script_search` / `script_grep` (trouver un script), `script_read` (lire un script
   par son chemin à points, ex. `ServerScriptService.Jeu`).
3. **Écrire** : `multi_edit` applique plusieurs modifications à un script, et le crée si le chemin n'existe pas.
   Respectez le type de script et son emplacement (compétence `luau`).
4. **Exécuter du Luau** : `execute_luau`, dans le contexte choisi : `Edit`, `Client` ou `Server`.
5. **Test de jeu** : `get_studio_state` (état du test et contextes disponibles), `start_stop_play` pour lancer puis
   arrêter, `character_navigation`, `user_keyboard_input`, `user_mouse_input` pour jouer, `screen_capture` pour voir.
6. **Lire la sortie** : `get_console_output` rend le journal Output de Studio : c'est là qu'on lit les `print`, les
   `warn` et les erreurs (avec le script et la ligne). **Ne dites jamais qu'un test a réussi sans avoir lu la sortie du
   dernier test.**
7. **Boucle** : modifier → lancer le test → lire la sortie → corriger → recommencer. Arrêtez le test
   (`start_stop_play`) avant de modifier les scripts.
8. **Enregistrer** : `save_place` enregistre comme Fichier › Enregistrer, **sans publier** ; les joueurs ne voient
   rien tant que l'humain ne publie pas. Une place jamais enregistrée doit l'être une première fois à la main.
   Publier reste à l'humain.
9. Notez ce que vous avez vérifié dans la tâche POP (`comment_task`) avant de la passer en `done`.
