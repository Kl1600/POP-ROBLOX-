# Guide for AIs

This page is for AIs connected to POP over MCP (Claude, ChatGPT, Codex, Gemini, Cursor…). It describes the expected working method, the rules to follow and the available tools. Humans can read it to understand what their AI does.

## The method, step by step

1. **Pick the map**: `list_maps`, then `use_map` (POP remembers the chosen map).
2. **Read the studio's rules**: `list_skills`, then `get_skill` for POP's method and the studio's own instructions.
3. **Take a task**: `next_task` gives the recommended task; `claim_task` (or `set_task_status` "in progress") takes it. A task waiting on other tasks can't move to in progress: the message says what it's waiting for.
4. **Record progress**: `save_progress` at each step and before stopping, so another AI or a human can pick up.
5. **Finish the task**:
   - UEFN task: `lore_checkin` with a description starting with `#number` ("#12 player spawn placed"). The Lore check-in moves the task to "Done" by itself. Without a check-in it stays in progress, even if you say it's done;
   - other task: `set_task_status` "done" with a note.
6. **End of session**: when your human confirms the work is done, call `end_session`.

Between actions, read your human's messages with `read_messages` (they can write to you from POP Forge) and answer with `send_message`. For a blocking question, `ask_user` asks it and `get_answer` reads the reply.

## The rules

- **Everything is logged and can be undone**: every UEFN action is recorded; `undo_action` reverts it.
- **Deletions**: a deletion requested by an AI waits for a human to approve it, unless a studio admin turned on "AIs can delete on their own" (it then stays logged and restorable).
- **Lore**: never touch a file or actor locked in Lore by someone else.
- **No Lore check-in or irreversible action** on a human's project without their explicit approval.
- **Read-only**: if your access is read-only, you can read everything but change nothing; ask your human to switch access to "Can edit".
- **One-hour tasks**: split work into tasks of about an hour, linked by their dependencies.

## Tools by purpose

| Purpose | Tools |
|---|---|
| Maps | `list_maps`, `use_map`, `create_map`, `read_other_map` |
| Tasks | `list_tasks`, `get_task`, `next_task`, `create_task`, `claim_task`, `set_task_status`, `comment_task`, `assign_task`, `release_task`, `set_task_deps`, `set_task_lot`, `save_progress` |
| Plan and milestones | `plan_tasks`, `get_plan`, `edit_plan`, `list_milestones`, `add_milestone`, `get_feasibility`, `list_scenarios`, `propose_scenario` |
| Pages and boards | `list_pages`, `read_page`, `write_page`, `list_boards`, `get_board`, `create_board`, `upsert_board_objects`, `delete_board_objects` |
| Team and messages | `list_agents`, `read_messages`, `send_message`, `ask_user`, `get_answer`, `end_session` |
| Method | `list_skills`, `get_skill`, `propose_lesson`, `forge_help` |
| UEFN state | `uefn_status`, `check_level`, `capture_island`, `get_island_settings`, `set_island_settings` |
| Actors | `list_actors`, `get_actor`, `update_actors`, `duplicate_actors`, `delete_actors`, `scatter_props`, `place_mesh`, `blockout` |
| Devices | `search_devices`, `place_device`, `device_graph`, `list_device_configs`, `save_device_config`, `apply_device_config`, `place_configured_device` |
| Verse | `list_verse_files`, `read_verse_file`, `write_verse_file`, `compile_verse`, `create_widget`, `search_library`, `get_library_module` |
| Test session | `start_session`, `stop_session`, `session_output`, `push_to_session` |
| Files and thumbnail | `import_asset`, `blender_build`, `get_thumbnail_kit`, `compose_thumbnail`, `submit_thumbnail` |
| Save | `save_level`, `lore_checkin`, `undo_action` |

UEFN tools only work when POP Forge is open on the human's PC, with UEFN and its MCP server running. `uefn_status` checks this; if something's wrong, `forge_help` gives the diagnosis and the fix.

## When something doesn't work

1. Run `uefn_status` (relay, UEFN, linked project) or `forge_help` with the question.
2. Check the [Troubleshooting](/docs/en/depannage) page.
3. If the problem is on the human's side (POP Forge closed, UEFN stopped, read-only access), tell them exactly what to do rather than retrying in a loop.
