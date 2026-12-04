import { api } from '../api'
import { useApp } from '../state'
import { tr } from '../i18n/t'

// Mode d'un agent IA (#723) : Agit, Lecture seule ou Coupé. Le même réglage partout où l'agent apparaît dans Forge
// (son terminal, sa fiche dans la Salle du studio, la ligne d'un agent hors de Forge) ; la route n'accepte que ses
// propres agents et le changement vaut au prochain appel de l'IA, sans la reconnecter.
export const MODES: [string, string][] = [['write', tr("Agit")], ['read', tr("Lecture seule")], ['off', tr("Coupé")]]

export const modeAgent = (scope?: string) => scope === 'off' ? 'off' : scope === 'read' ? 'read' : 'write'

export function ModeAgent({ mapId, a, apres, agir, sombre }: {
  mapId: number
  a: { id: number; name?: string; scope?: string }
  /** Après un changement réussi (relire la liste des agents). */
  apres?: () => void
  /** Ou l'action de la page Agents, qui affiche le résultat et relit tout. */
  agir?: (f: () => Promise<any>, ok: string) => void
  /** Dans la barre noire d'un terminal. */
  sombre?: boolean
}) {
  const app = useApp()
  const mode = modeAgent(a.scope)
  const changer = async (k: string) => {
    if (mode === k) return
    if (k === 'off' && !confirm(tr("Couper « {0} » ? Il ne pourra plus rien faire tant qu’un humain ne l’aura pas réactivé.", [a.name ?? '']))) return
    const f = () => api.post(`/api/maps/${mapId}/agents/${a.id}/mode`, { mode: k })
    if (agir) return agir(f, tr("Mode changé"))
    try {
      const r = await f()
      app.toast(r?.message ?? tr("Mode changé"))
      apres?.()
    } catch (e: any) { app.toast(e.message, true) }
  }
  return <div className={sombre ? 'term-modes' : 'seg seg-mini'} role="group" aria-label={tr("Mode de l’agent {0}", [a.name ?? ''])}
    title={app.canEdit ? tr("Le changement s’applique au prochain appel de l’IA, sans la reconnecter.") : tr("Seul un membre qui peut modifier la map change le mode d’un agent.")}>
    {MODES.map(([k, l]) => <button key={k} type="button" aria-pressed={mode === k} disabled={!app.canEdit}
      className={(mode === k ? 'on' : '') + (sombre && mode === 'read' && k === 'write' ? ' conseil' : '')}
      onClick={() => changer(k)}>{l}</button>)}
  </div>
}
