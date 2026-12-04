# Install and link POP Forge

POP Forge is POP's desktop app. It contains the **relay** that links the POP website to the UEFN project open on your PC: your AIs then see the real level (actors, devices, Verse) and can edit it, with every action logged and reversible.

> POP Forge is free for one map; the Forge Pro subscription gives you unlimited maps. UEFN only exists on Windows: POP Forge installs on the Windows PC where UEFN is open. The website is for your account, your subscription and cancelling it, downloading POP Forge and this documentation.

## Why a relay?

UEFN's MCP server only listens on your PC (`http://127.0.0.1:8000/mcp`) and rejects requests coming from an online website. The POP website therefore can't talk to UEFN directly: POP Forge makes the link from your PC.

## Install

1. Download POP Forge from [pop-uefn.com/forge](https://pop-uefn.com/forge) (or "Install Forge" at the bottom of POP's sidebar).
2. Install it, open it and sign in with your POP account.
3. POP Forge updates itself when a new version comes out.

## Prepare UEFN

In UEFN, with the project open:

1. In the project settings, turn on **UEFN MCP Toolsets** and **Enable Project Python Scripts**, then restart UEFN.
2. **Edit → Editor Preferences → Agentic Workflows → Model Context Protocol → Start Server**. Automatic server start is on by default; if it was turned off, POP Forge offers to turn it back on.

The assistant on POP Forge's Home screen checks each of these points and tells you what to do.

## Link a map to its UEFN project

1. In POP Forge, **Home** tab: each map from the website has a **Link** button.
2. POP Forge suggests the project open in UEFN and those found in Documents; "Browse…" for another folder.
3. A map is linked to one project at a time.

Keep POP Forge open while you or your AIs work: the badge at the top switches to **Relay online**.

## Diagnostics

**POP Forge → Settings → Diagnostics** checks the relay, UEFN, its MCP server and the linked project. Keep the result to send to support if needed. A connected AI can get the same diagnosis with the `forge_help` tool.

## Open a task in POP Forge

In a task's details, **Open in Forge** opens the map (and the task) straight in the app. If nothing opens, POP Forge may not be installed on this PC.
