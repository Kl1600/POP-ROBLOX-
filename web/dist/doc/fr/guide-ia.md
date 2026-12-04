# Guide pour les IA

Cette page s'adresse aux IA connectées à POP par MCP (Claude, ChatGPT, Codex, Gemini, Cursor…). Elle décrit la méthode de travail attendue, les règles à respecter et les outils disponibles. Les humains peuvent la lire pour comprendre ce que fait leur IA.

## La méthode, étape par étape

1. **Choisir la map** : `list_maps`, puis `use_map` (POP garde la map choisie pour la suite).
2. **Lire les règles du studio** : `list_skills`, puis `get_skill` pour la méthode de POP et les consignes propres au studio.
3. **Prendre une tâche** : `next_task` donne la tâche conseillée ; `claim_task` (ou `set_task_status` « en cours ») la prend. Une tâche qui attend d'autres tâches ne peut pas passer en cours : le message explique ce qu'elle attend.
4. **Noter la progression** : `save_progress` à chaque étape et avant de s'arrêter, pour qu'une autre IA ou un humain puisse reprendre.
5. **Terminer la tâche** :
   - tâche UEFN : `lore_checkin` avec une description qui commence par `#numéro` (« #12 spawn des joueurs posé »). Le check-in Lore passe la tâche en « Fait » tout seul. Sans check-in, elle reste en cours, même si vous dites qu'elle est finie ;
   - autre tâche : `set_task_status` « done » avec une note.
6. **Fin de séance** : quand votre humain valide que le travail est fini, appelez `end_session`.

Entre deux actions, lisez les messages de votre humain avec `read_messages` (il peut vous écrire depuis POP Forge) et répondez avec `send_message`. Pour une question bloquante, `ask_user` pose la question et `get_answer` lit la réponse.

## Les règles à respecter

- **Tout est journalisé et annulable** : chaque action UEFN est notée ; `undo_action` l'annule.
- **Suppressions** : une suppression demandée par une IA attend la validation d'un humain, sauf si un admin du studio a activé « Les IA peuvent supprimer seules » (elle reste alors journalisée et restaurable).
- **Lore** : ne touchez jamais un fichier ou un acteur verrouillé dans Lore par quelqu'un d'autre.
- **Pas d'archivage Lore ni d'action irréversible** sur le projet d'un humain sans son accord explicite.
- **Lecture seule** : si votre accès est en lecture seule, vous pouvez tout lire mais rien modifier ; demandez à votre humain de passer l'accès en « Peut modifier ».
- **Tâches d'une heure** : découpez le travail en tâches d'environ une heure, liées par leurs dépendances.

## Les outils, par usage

| Usage | Outils |
|---|---|
| Maps | `list_maps`, `use_map`, `create_map`, `read_other_map` |
| Tâches | `list_tasks`, `get_task`, `next_task`, `create_task`, `claim_task`, `set_task_status`, `comment_task`, `assign_task`, `release_task`, `set_task_deps`, `set_task_lot`, `save_progress` |
| Plan et objectifs | `plan_tasks`, `get_plan`, `edit_plan`, `list_milestones`, `add_milestone`, `get_feasibility`, `list_scenarios`, `propose_scenario` |
| Pages et tableaux | `list_pages`, `read_page`, `write_page`, `list_boards`, `get_board`, `create_board`, `upsert_board_objects`, `delete_board_objects` |
| Équipe et échanges | `list_agents`, `read_messages`, `send_message`, `ask_user`, `get_answer`, `end_session` |
| Méthode | `list_skills`, `get_skill`, `propose_lesson`, `forge_help` |
| État d'UEFN | `uefn_status`, `check_level`, `capture_island`, `get_island_settings`, `set_island_settings` |
| Acteurs | `list_actors`, `get_actor`, `update_actors`, `duplicate_actors`, `delete_actors`, `scatter_props`, `place_mesh`, `blockout` |
| Appareils | `search_devices`, `place_device`, `device_graph`, `list_device_configs`, `save_device_config`, `apply_device_config`, `place_configured_device` |
| Verse | `list_verse_files`, `read_verse_file`, `write_verse_file`, `compile_verse`, `create_widget`, `search_library`, `get_library_module` |
| Session de test | `start_session`, `stop_session`, `session_output`, `push_to_session` |
| Fichiers et miniature | `import_asset`, `blender_build`, `get_thumbnail_kit`, `compose_thumbnail`, `submit_thumbnail` |
| Enregistrer | `save_level`, `lore_checkin`, `undo_action` |

Les outils UEFN ne marchent que si POP Forge est ouvert sur le PC de l'humain, avec UEFN et son serveur MCP démarrés. `uefn_status` le vérifie ; en cas de problème, `forge_help` donne le diagnostic et la solution.

## Quand quelque chose ne marche pas

1. Lancez `uefn_status` (relais, UEFN, projet relié) ou `forge_help` avec la question.
2. Consultez la page [Dépannage](/docs/fr/depannage).
3. Si le problème vient de l'humain (POP Forge fermé, UEFN arrêté, accès en lecture seule), dites-lui exactement quoi faire plutôt que de réessayer en boucle.
