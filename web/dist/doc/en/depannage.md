# Troubleshooting

The most common problems and how to fix them. A connected AI can also use `forge_help` (POP Forge and UEFN diagnosis) and `uefn_status`.

## POP Forge and UEFN

### The relay is offline
The relay is offline when POP Forge isn't running, or UEFN or its MCP server isn't started.
1. Check that POP Forge is open on the PC.
2. In UEFN: **Edit → Editor Preferences → Agentic Workflows → Model Context Protocol → Start Server**.
3. Still nothing: **POP Forge → Settings → Diagnostics**, and keep the result.

### POP Forge says the relay needs an update
POP Forge updates itself: close it and open it again. Otherwise, reinstall it from [pop-uefn.com/forge](https://pop-uefn.com/forge).

### No UEFN project linked
In POP Forge, **Home** tab, click **Link** next to the map and choose the project. See [Install and link POP Forge](/docs/en/forge).

### Python scripts or UEFN tools are refused
In the UEFN project settings, turn on **Enable Project Python Scripts** and **UEFN MCP Toolsets**, then restart UEFN. The assistant on POP Forge's Home screen shows which setting is missing.

### A Verse compile error points to the wrong line
UEFN's compiler counts lines and columns **from 0**: add 1 to find the line in the editor.

### An actor deletion can't be undone with Ctrl+Z in UEFN
That's how UEFN behaves: a deletion made by script doesn't go into its history. POP keeps a copy before every deletion: undo it from POP's history (or `undo_action` for an AI).

### An agent stopped responding
An agent with no news for more than 30 minutes is flagged. Check its last progress (`save_progress`), then restart it or release its task so someone else can pick it up.

## Tasks

### I can't start a task
A task only moves to "In progress" once all the tasks it depends on are done. Open it: the dependencies section shows what it's waiting for.

### A UEFN task stays "In progress" although it's finished
A UEFN task is closed by a **Lore check-in** whose description starts with `#number`. Without a check-in it stays in progress.

## Connected AIs

### My AI can't change anything
Its access is read-only. In **Settings → Connected AIs**, reconnect it and choose **Can edit**.

### My AI can't find POP
Check the address `https://pop-uefn.com/mcp`, then redo the 3 steps of [Connect an AI](/docs/en/connecter-une-ia). A revoked API key no longer works: create a new one.

### A deletion requested by the AI doesn't happen
It's waiting for a human to approve it. A studio admin can turn on "AIs can delete on their own" (the deletion stays logged and restorable).

## Account

### My account is locked
After 5 wrong passwords, the account is locked for 15 minutes. Wait, or use "Forgot password" on the sign-in page.

### Sign out a device
**Settings → Connected devices**: sign out the unknown device (or all the others), then change your password.

## Pay out

### No earnings estimate
Enter the island code (Launch and track → Discover). The island must be public and discoverable in Fortnite; figures update every 3 hours.

### The estimate doesn't match Epic's payout
That's expected: it's an estimate based on minutes played. Import the actual amount in **Pay out → Monthly import**: it replaces the estimate, and shares are calculated on the actual amount only.

## Still stuck?

Write to us on the [POP Discord](https://discord.gg/UVhrZKMUE) with POP Forge's diagnostics result if the problem involves UEFN.
