// Fenêtre de POP Roblox (Tauri) ou navigateur. La session vient de l'application elle-même : à chaque lancement, elle
// entre sur le compte local par `/api/local/entrer` avec un jeton à usage unique ; il n'y a plus de jeton de reprise
// gardé sur le PC.
import { api } from './api'

type Invoke = <T = any>(cmd: string, args?: Record<string, unknown>) => Promise<T>
const forge = (): Invoke | null => {
  const w = window as any
  return w.__TAURI__?.core?.invoke ?? w.__TAURI_INTERNALS__?.invoke ?? null
}
/** Dans POP Roblox (fenêtre Tauri) plutôt que dans un navigateur (#848 : les écrans de gestion ne s'ouvrent que dans Forge). */
export const estForge = () => !!forge()
/** Commandes de Forge (Tauri), ou null dans un navigateur. */
export const invokeForge = forge

/** Se déconnecter : efface la session sur le serveur. */
export async function deconnecter() {
  await api.post('/api/auth/logout')
}
