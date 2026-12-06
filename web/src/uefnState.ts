import { useEffect, useState } from 'react'
import { api } from './api'
import { useApp } from './state'
import { tr } from './i18n/t'

/** Un relais connecté à la map (#603) : son PC, son propriétaire, l'état d'UEFN chez lui. */
/** `mine` : relais de la personne connectée ; ceux des autres membres ne reçoivent jamais ses actions (#795). */
export type Relais = { name: string; owner: string; uefn: string; project: string; app: string; mine?: boolean }
/** Votre PC et votre relais pour la map (#603, #795), `null` si votre POP Roblox n'y est pas connecté. */
export type Appareil = { name: string; owner: string } | null

/** Changements non enregistrés ou pas archivés dans Lore dans votre UEFN (#785) ; durées en secondes, comptées par le
 *  serveur au moment de la lecture (`lu` : heure locale de cette lecture). `null` sans relais ou tant qu'il ne l'a pas dit. */
export type NonEnregistre = { count: number; pending_checkin: boolean | null; age_s: number | null; saved_s: number | null; checkin_s: number | null; threshold_min: number; lu: number } | null

/** Dernière modification de la place par un agent IA : secondes au moment de la lecture (`lu` : heure locale). */
export type ModifAgent = { age_s: number; lu: number } | null

/** État du relais POP Roblox pour la map courante, tenu à jour par le WebSocket. */
export function useUefnStatus() {
  const { map, subscribe } = useApp()
  const [s, setS] = useState<{ status: string; pending: number; project: string; stale: boolean; device: Appareil; relays: Relais[]; unsaved: NonEnregistre; agentModif: ModifAgent }>({ status: 'offline', pending: 0, project: '', stale: false, device: null, relays: [], unsaved: null, agentModif: null })
  useEffect(() => {
    if (!map) return
    const load = () => api.get(`/api/maps/${map.id}/uefn`).then(d => setS({ status: d.status, pending: d.pending, project: d.project, stale: !!d.stale, device: d.device ?? null, relays: d.relays ?? [], unsaved: d.unsaved ? { ...d.unsaved, lu: Date.now() } : null, agentModif: d.agent_modif_s != null ? { age_s: d.agent_modif_s, lu: Date.now() } : null })).catch(() => {})
    load()
    return subscribe(m => { if (m.t === 'uefn' && (m.what === 'status' || m.what === 'journal')) load() })
  }, [map?.id])
  return s
}

export const STATUS_LABEL: Record<string, string> = { connected: tr("Studio connecté"), closed: tr("Studio fermé"), offline: tr("Relais hors ligne"), unlinked: tr("Aucune place Roblox reliée") }

/** « PC-A (Alice) » : sur quel PC et pour quel membre la map est reliée (#603). */
export const chezQui = (d: { name?: string; owner?: string } | null | undefined) =>
  !d ? '' : d.owner ? `${d.name || tr("PC inconnu")} (${d.owner})` : (d.name || tr("PC inconnu"))

/** Les relais connectés, un par ligne, pour une bulle d'aide. */
export const listeRelais = (relays: Relais[]) =>
  relays.map(r => `${chezQui(r)} · ${r.uefn === 'connected' ? tr("place ouverte dans Studio") : tr("Studio fermé")}${r.mine === false ? ` · ${tr("pas votre PC")}` : ''}`).join('\n')
