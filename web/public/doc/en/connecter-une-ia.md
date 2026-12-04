# Connect an AI

Your AI (Claude, ChatGPT, Codex, Gemini, Cursor, VS Code…) connects to POP through the **MCP** protocol. Once connected, it reads and edits tasks, pages, boards and, with POP Forge, the real UEFN project.

> POP's own AI (Léo, the planning engine) stays local and free. An external AI is **your** AI, which you choose to connect: nothing in POP depends on it.

## The address to use

```
https://pop-uefn.com/mcp
```

One address for every AI (MCP over HTTP, with an SSE fallback for older clients).

## Connect in 3 steps (recommended)

1. In POP: **Settings → Connected AIs**, then pick your AI.
2. Add POP's address to your AI as a connector or MCP server (for Cursor and VS Code, a button installs it in one click).
3. A POP page opens: choose **Can edit** or **Read-only**, then **Allow**.

No key to copy. The list of connected AIs (Settings → Connected AIs) lets you revoke an AI at any time.

## With an API key (AIs without automatic sign-in)

For an AI that can't sign in by itself, create a key in **Settings → Connected AIs** and send it in the `Authorization: Bearer <key>` header. Example for Cursor (`~/.cursor/mcp.json`):

```json
{
  "mcpServers": {
    "pop": {
      "url": "https://pop-uefn.com/mcp",
      "headers": { "Authorization": "Bearer YOUR_KEY" }
    }
  }
}
```

> Never put a key in a shared file, an issue or a Git repository.

## Read-only or edits

- **Read-only**: the AI reads everything but changes nothing.
- **Can edit**: the AI creates and updates tasks, pages and boards, and drives UEFN. Every action is marked "AI" in the history and can be undone. A deletion requested by an AI waits for a human to approve it, unless a studio admin turned on "AIs can delete on their own".

## First test

Ask your AI:

> "List my maps with list_maps, pick the working map with use_map, then take the next task with next_task and tell me what needs doing."

If the AI has to work in UEFN, POP Forge must be open on the PC (see [POP Forge](/docs/en/forge)). The full method for the AI is in the [Guide for AIs](/docs/en/guide-ia).
