// Barre de titre de l'application (retour de Kl1600 du 24/11) : remplace le cadre de la fenêtre. Glisser déplace la
// fenêtre, un double-clic l'agrandit. Windows et Linux : boutons réduire, agrandir et fermer à droite. macOS (issue #3) :
// les boutons natifs restent à gauche, par-dessus la barre, qui leur laisse la place et n'en dessine pas d'autres.
import { Minus, Square, X } from '../icons'
import { tr } from '../i18n/t'
import { usePlateforme } from '../plateforme'

type Invoke = <T = any>(cmd: string, args?: Record<string, unknown>) => Promise<T>

export function BarreTitre({ invoke }: { invoke: Invoke }) {
  const plateforme = usePlateforme()
  const mac = plateforme === 'macos'
  const fen = (action: string) => { invoke('fenetre', { action }).catch(() => {}) }
  return <div className={'forge-titlebar' + (mac ? ' forge-titlebar-mac' : '')} onMouseDown={e => { if (e.button === 0 && e.detail === 1 && !(e.target as HTMLElement).closest('button')) fen('deplacer') }}
    onDoubleClick={e => { if (!(e.target as HTMLElement).closest('button')) fen('agrandir') }}>
    <span className="forge-titlebar-nom">POP Roblox</span>
    <div style={{ flex: 1 }} />
    {plateforme && !mac && <>
      <button aria-label={tr("Réduire")} title={tr("Réduire")} onClick={() => fen('reduire')}><Minus size={16} strokeWidth={1.5} /></button>
      <button aria-label={tr("Agrandir")} title={tr("Agrandir")} onClick={() => fen('agrandir')}><Square size={13} strokeWidth={1.5} /></button>
      <button className="fermer" aria-label={tr("Fermer")} title={tr("Fermer")} onClick={() => fen('fermer')}><X size={17} strokeWidth={1.5} /></button>
    </>}
  </div>
}
