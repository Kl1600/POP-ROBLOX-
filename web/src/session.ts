// Rester connecté dans POP Roblox (#536). La WebView de Forge peut perdre son cookie de session (fermeture brutale,
// mise à jour) : Forge garde sur le PC un jeton de reprise, chiffré pour l'utilisateur Windows, et la page le présente
// au lancement pour rouvrir la session sans redemander les identifiants.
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

/** Après une connexion « Rester connecté » dans Forge : demande et garde le jeton de reprise. */
export async function garderSessionForge() {
  const inv = forge()
  if (!inv) return
  try {
    const r = await api.post<{ jeton: string | null }>('/api/auth/forge-jeton')
    await inv('jeton_ecrire', { jeton: r.jeton })
  } catch { /* Forge ancien ou serveur ancien : rien à garder */ }
}

/** Session perdue dans Forge : la rouvre avec le jeton gardé. Rend vrai si la session est rouverte. */
export async function reprendreSessionForge(): Promise<boolean> {
  const inv = forge()
  if (!inv) return false
  try {
    const jeton = await inv<string | null>('jeton_lire')
    if (!jeton) return false
    const r = await api.post<{ jeton: string }>('/api/auth/forge-reprise', { jeton })
    await inv('jeton_ecrire', { jeton: r.jeton })
    return true
  } catch {
    // Jeton refusé (déconnexion ailleurs, session expirée) : on l'oublie.
    try { await inv('jeton_ecrire', { jeton: null }) } catch { /* rien */ }
    return false
  }
}

/** Se déconnecter : efface la session sur le serveur et, dans Forge, le jeton gardé sur le PC. */
export async function deconnecter() {
  const inv = forge()
  if (inv) { try { await inv('jeton_ecrire', { jeton: null }) } catch { /* Forge ancien */ } }
  await api.post('/api/auth/logout')
}

/** Connecté dans Forge sans jeton gardé (connexion d'avant #536) : on en garde un, une fois par lancement. */
let verifie = false
export async function assurerSessionForge() {
  const inv = forge()
  if (!inv || verifie) return
  verifie = true
  try { if (!(await inv<string | null>('jeton_lire'))) await garderSessionForge() } catch { /* Forge ancien */ }
}
