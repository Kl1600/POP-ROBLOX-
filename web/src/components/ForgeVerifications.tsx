import { useEffect } from 'react'
import { CircleCheck, OctagonX, ExternalLink, Circle } from '../icons'
import { ago, api } from '../api'
import { useApp, useLoad } from '../state'
import { tr } from '../i18n/t'

// Écran Vérifications de Forge (#97) : problèmes du niveau (#96), checklist de publication complétée par les
// contrôles automatiques, et « feu vert de publication ». La publication reste sur le Creator Portal d'Epic.
const PORTAIL = 'https://create.fortnite.com/'

// Dans Lancer et suivre → Vérification (#884) : la liste de modération est affichée à part (sansListe), sans doublon ici.
export function ForgeVerifications({ mapId, ouvrir, sansListe }: { mapId: number; ouvrir: (url: string) => void; sansListe?: boolean }) {
  const app = useApp()
  const { data: build, reload: relireBuild } = useLoad<any>(`/api/maps/${mapId}/build`, [mapId])
  const { data: liste, reload: relireListe } = useLoad<any[]>(`/api/maps/${mapId}/checks`, [mapId])
  const tout = () => { relireBuild(); relireListe() }
  useEffect(() => app.subscribe(m => { if (m?.t === 'uefn' || m?.t === 'verse' || (m?.t === 'refresh' && m?.what === 'launch')) tout() }), [mapId])

  const cocher = async (key: string, ok: boolean) => {
    try { await api.put(`/api/maps/${mapId}/checks/${key}`, { status: ok ? 'ok' : 'todo' }); relireListe() } catch (e: any) { app.toast(e.message, true) }
  }
  if (!build || !liste) return null

  const diags: any[] = Array.isArray(build.compile?.diagnostics) ? build.compile.diagnostics : []
  // Erreurs de la dernière compilation terminée ; null : aucune compilation terminée connue.
  const c = build.compile
  const erreurs = diags.filter(d => d.severity === 'error').length
  const compile = !c || c.status === 'queued' || c.status === 'running' ? null : c.status === 'done' ? erreurs : Math.max(1, erreurs)
  const auto: [string, boolean, string][] = [
    [tr("Compilation sans erreur"), compile === 0,
      compile === null ? tr("Aucune compilation connue : demandez à votre IA de compiler.") : compile > 0 ? tr("{0} erreur(s) à la dernière compilation.", [compile]) : tr("Dernière compilation propre.")],
  ]
  const manquants = [...auto.filter(a => !a[1]).map(a => a[0]), ...liste.filter(c => c.status !== 'ok').map(c => c.title)]
  const vert = manquants.length === 0

  return <div className="stack" style={{ gap: 18 }}>
    <div className={'card verif-feu ' + (vert ? 'ok' : 'non')} role="status">
      {vert ? <CircleCheck size={26} strokeWidth={1.5} /> : <OctagonX size={26} strokeWidth={1.5} />}
      <div style={{ flex: 1 }}>
        <b style={{ fontWeight: 500 }}>{vert ? tr("Feu vert : la map est prête à publier") : tr("Pas encore prête à publier")}</b>
        <div className="muted" style={{ fontSize: 13.5 }}>{vert ? tr("Publiez depuis le Creator Portal d'Epic.") : tr("Il manque : {0}.", [manquants.join(', ')])}</div>
      </div>
      <button className={'btn' + (vert ? ' pri' : '')} onClick={() => ouvrir(PORTAIL)}>{tr("Creator Portal")}<ExternalLink size={14} /></button>
    </div>

    <section className="stack" style={{ gap: 10 }}>
      <h3 style={{ margin: 0, fontWeight: 500, fontSize: 16 }}>{tr("Checklist de publication")}</h3>
      <div className="card" style={{ padding: 0 }}>
        {auto.map(([titre, ok, detail], i) => <div key={titre} className="verif-ligne">
          {ok ? <CircleCheck size={20} strokeWidth={1.5} className="verif-ok" aria-label={tr("Fait")} /> : <Circle size={20} strokeWidth={1.5} className="muted" aria-label={tr("À faire")} />}
          <div style={{ flex: 1, minWidth: 0 }}><div>{titre} <span className="badge">{tr("auto")}</span></div><small className="muted">{detail}</small>
            {/* Erreurs de la dernière compilation, qu'elle vienne d'une IA ou de vous (#395). */}
            {i === 0 && (compile ?? 0) > 0 && <ul className="verif-erreurs">
              {c?.error && !diags.length && <li>{c.error}</li>}
              {diags.filter(d => d.severity === 'error').slice(0, 30).map((d, k) => <li key={k}><code>{d.path}:{d.line}</code> {d.message}</li>)}
            </ul>}
            {i === 0 && c?.by && <small className="muted" style={{ display: 'block' }}>{tr("Compilé par {0}, {1}", [c.by, ago(c.at)])}</small>}
          </div>
        </div>)}
        {!sansListe && liste.map(c => <label key={c.key} className="verif-ligne" style={{ cursor: 'pointer' }}>
          <input type="checkbox" checked={c.status === 'ok'} onChange={e => cocher(c.key, e.target.checked)} />
          <div style={{ flex: 1 }}><div>{c.title}</div><small className="muted">{c.rule}</small></div>
        </label>)}
      </div>
    </section>
  </div>
}
