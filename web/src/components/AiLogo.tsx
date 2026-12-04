// Logos des IA connectées (#260) : bibliothèque @lobehub/icons-static-svg (licence MIT), en couleur quand le
// logo officiel en a une ; Cursor, Windsurf et MCP n'existent qu'en une couleur et suivent le thème (currentColor).
import claudeCode from '@lobehub/icons-static-svg/icons/claudecode-color.svg?raw'
import claude from '@lobehub/icons-static-svg/icons/claude-color.svg?raw'
import cursor from '@lobehub/icons-static-svg/icons/cursor.svg?raw'
import codex from '@lobehub/icons-static-svg/icons/codex-color.svg?raw'
import windsurf from '@lobehub/icons-static-svg/icons/windsurf.svg?raw'
import copilot from '@lobehub/icons-static-svg/icons/copilot-color.svg?raw'
import geminiCli from '@lobehub/icons-static-svg/icons/geminicli-color.svg?raw'
import gemini from '@lobehub/icons-static-svg/icons/gemini-color.svg?raw'
import openai from '@lobehub/icons-static-svg/icons/openai.svg?raw'
import mistral from '@lobehub/icons-static-svg/icons/mistral-color.svg?raw'
import mcp from '@lobehub/icons-static-svg/icons/mcp.svg?raw'
import { useId } from 'react'

const SVG: Record<string, string> = {
  claude_code: claudeCode, claude_desktop: claude, cursor, codex, windsurf, vscode: copilot, gemini, gemini_cli: geminiCli, chatgpt: openai, lechat: mistral, autre: mcp,
}

/** SVG brut du logo d'une IA à la taille voulue, ses id suffixés par `uid`. Sert aussi dans la scène du studio (#656),
 *  où le logo est posé dans un `<g>` du dessin. */
export function logoSvg(kind: string, size: number, uid: string): string {
  return (SVG[kind] ?? mcp).replace(/height="1em"/, `height="${size}"`).replace(/width="1em"/, `width="${size}"`)
    .replace(/id="([^"]+)"/g, `id="$1-${uid}"`).replace(/url\(#([^)]+)\)/g, `url(#$1-${uid})`)
}

/** Logo d'une IA par son type de client ; un type inconnu prend le logo MCP. Les fichiers viennent du paquet, pas d'une saisie. */
export function AiLogo({ kind, size = 22 }: { kind: string; size?: number }) {
  // Les dégradés des logos ont un id fixe : sans suffixe propre à chaque logo, un logo caché (pastille masquée sur
  // petit écran, #134) emporte le dégradé des autres copies, qui deviennent invisibles.
  const uid = useId().replace(/[^a-zA-Z0-9_-]/g, '')
  const svg = logoSvg(kind, size, uid)
  return <span className="ailogo" role="img" aria-hidden="true" style={{ width: size, height: size }} dangerouslySetInnerHTML={{ __html: svg }} />
}
