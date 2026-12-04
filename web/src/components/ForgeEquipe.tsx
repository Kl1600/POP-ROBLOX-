import { useEffect } from 'react'
import { ago, api } from '../api'
import { useApp, useLive, useLoad } from '../state'
import { tr, txAction } from '../i18n/t'
import StudioScene, { activiteHumaine, activiteIA, iaActive, nomAgent } from './StudioScene'
import { AiLogo } from './AiLogo'

// Section Équipe de Forge (#609) : qui est connecté à la map, humains (présence du WebSocket) et IA (dernier outil
// MCP), sur quelle tâche chacun travaille et ce qu'il fait. Même correspondance d'activités que la scène du studio
// (#176), en liste sobre, sous la scène du studio (#624). Aucune donnée inventée : seulement les vraies présences et les vrais agents de la map.

const LIBELLE: Record<string, string> = {
  code: tr("code"), compile: tr("compile"), teste: tr("teste en jeu"), construit: tr("construit le niveau"), envoie: tr("envoie dans Lore"),
  planifie: tr("planifie"), dessine: tr("au tableau"), pilote: tr("pilote le lancement"), pause: tr("en pause"), studio: tr("au studio"),
}
/** Heure SQLite UTC (« 2026-11-28 10:00:00 ») → date. */
const date = (s: string) => new Date(s.replace(' ', 'T') + 'Z')
const initiales = (n: string) => n.split(/\s+/).map(x => x[0] ?? '').join('').slice(0, 2).toUpperCase()
const JOUR = 24 * 3600_000

type Tache = { number: number; title: string }

export function ForgeEquipe({ mapId, ouvrir }: { mapId: number; ouvrir: (chemin: string) => void }) {
  const app = useApp()
  const { data: agents, reload: relireAgents } = useLoad<any[]>(`/api/maps/${mapId}/agents`, [mapId])
  const { data: taches, reload: relireTaches } = useLoad<any[]>(`/api/maps/${mapId}/tasks`, [mapId])
  useLive(['agent', 'ai'], relireAgents)
  useLive(['tasks'], relireTaches)
  // Le dernier outil d'une IA n'est pas poussé en direct : on relit les agents toutes les 10 s (comme #176).
  useEffect(() => { const i = setInterval(relireAgents, 10_000); return () => clearInterval(i) }, [relireAgents])

  const moi = app.me?.user.id
  const enCours = (uid: number): Tache[] => (taches ?? []).filter(t => t.status === 'doing' && t.assignee_id === uid)
  const vus = new Set<number>()
  const humains = (app.presence ?? []).filter(p => !vus.has(p.uid) && vus.add(p.uid))
  if (app.me && !humains.some(h => h.uid === moi)) humains.unshift({ uid: app.me.user.id, name: app.me.user.name, place: '', page: '' })
  humains.sort((a, b) => (a.uid === moi ? -1 : b.uid === moi ? 1 : a.name.localeCompare(b.name)))
  // Actives : appel MCP depuis moins de 10 min ; « actives récemment » : de 10 min à 24 h, à part et grisées (#645).
  const recentes = (agents ?? []).filter(a => a.last_used && Date.now() - date(a.last_used).getTime() < JOUR)
  const ias = recentes.filter(a => iaActive(a.last_used, a.fini))
  const passees = recentes.filter(a => !iaActive(a.last_used, a.fini))
  // Tâches que mes agents tiennent (#660) : réservées (claim_task) ou attribuées, pas encore faites. /agents ne renvoie
  // que mes agents : les IA des autres membres restent invisibles.
  const reservee = (a: any): Tache | null => a.task && a.task.status !== 'done' ? a.task : null
  const deMesAgents: { t: Tache; agent: any }[] = []
  for (const a of agents ?? []) for (const t of [reservee(a), ...(a.attribuees ?? [])]) {
    if (t && !deMesAgents.some(x => x.t.number === t.number)) deMesAgents.push({ t, agent: a })
  }

  const signe = async (uid: number) => {
    try { await api.post(`/api/maps/${mapId}/ping`, { uid }); app.toast(tr("Signe envoyé")) } catch (e: any) { app.toast(e.message, true) }
  }
  const lienTache = (t: Tache) => (
    <button key={t.number} className="linkbtn small" onClick={() => ouvrir(`/taches?q=%23${t.number}`)}>#{t.number} {t.title}</button>
  )

  const ligneIA = (a: any, passee: boolean) => {
    const act = activiteIA(a.last_tool, a.last_used)
    return (
      <div key={'a' + a.id} className={'equipe-ligne' + (passee ? ' passee' : '')}>
        <span className={'equipe-avatar' + (passee ? ' pause' : '')}><AiLogo kind={a.kind} size={20} />{!passee && <i className="equipe-point" title={tr("en ligne")} />}</span>
        <div className="equipe-corps">
          <div>
            <b style={{ fontWeight: 500 }}>{nomAgent(a.owner, a.id)}</b> <span className="equipe-pastille">{tr("IA")}</span>
            <span className="small muted"> · {a.name}</span>
          </div>
          <div className="small muted">
            {passee ? (a.last_action ? txAction(a.last_action) : tr("Aucune action UEFN")) : LIBELLE[act] + (a.last_action ? ` · ${txAction(a.last_action)}` : '')} · {tr("dernier appel {0}", [ago(a.last_used)])}
          </div>
          <div className="equipe-taches">
            {reservee(a) ? lienTache(reservee(a)!)
              : a.attribuees?.length ? <><span className="small muted">{tr("Attribuée :")}</span> {a.attribuees.map(lienTache)}</>
              : <span className="small muted">{tr("Aucune tâche réservée")}</span>}
          </div>
        </div>
      </div>
    )
  }

  if (!agents || !taches) return null
  const nH = humains.length, nIA = ias.length
  return (
    <div className="stack" style={{ gap: 18 }}>
      <StudioScene mapId={mapId} ouvrir={ouvrir} />
      <section className="card equipe">
        <h3 className="equipe-titre">{tr("Membres")}</h3>
        {humains.map(h => {
          const ts = enCours(h.uid)
          const parAgents = h.uid === moi ? deMesAgents.filter(x => !ts.some(t => t.number === x.t.number)) : []
          const forge = h.page?.startsWith('forge-')
          return (
            <div key={'u' + h.uid} className="equipe-ligne">
              <span className="equipe-avatar">{initiales(h.name)}<i className="equipe-point" title={tr("en ligne")} /></span>
              <div className="equipe-corps">
                <div><b style={{ fontWeight: 500 }}>{h.name}</b>{h.uid === moi && <span className="small muted"> · {tr("vous")}</span>}</div>
                <div className="small muted">
                  {forge ? h.place : LIBELLE[activiteHumaine(h.page)] + (h.place ? ` · ${h.place}` : '')}
                </div>
                <div className="equipe-taches">
                  {ts.map(lienTache)}
                  {/* Agent hors ligne qui tient encore la tâche (#670) : grisé, avec depuis quand. */}
                  {parAgents.map(({ t, agent }) => {
                    const absent = !iaActive(agent.last_used, agent.fini)
                    return <span key={'g' + t.number} style={absent ? { opacity: 0.55 } : undefined}>{lienTache(t)}<span className="small muted"> · {tr("Agent #{0}", [agent.id])}{absent && ' · ' + (agent.last_used ? tr("agent hors ligne · dernier appel {0}", [ago(agent.last_used)]) : tr("agent jamais connecté"))}</span></span>
                  })}
                  {!ts.length && !parAgents.length && <span className="small muted">{tr("Aucune tâche en cours")}</span>}
                </div>
              </div>
              {h.uid !== moi && <button className="btn" onClick={() => signe(h.uid)}>{tr("Faire signe")}</button>}
            </div>
          )
        })}
        {nH === 1 && <p className="small muted" style={{ margin: '6px 0 0' }}>{tr("Personne d'autre n'est connecté à cette map pour l'instant.")}</p>}
      </section>
      <section className="card equipe">
        <h3 className="equipe-titre">{tr("IA")}</h3>
        {ias.map(a => ligneIA(a, false))}
        {nIA === 0 && <p className="small muted" style={{ margin: 0 }}>{passees.length ? tr("Aucune IA ne travaille sur cette map en ce moment.") : tr("Aucune IA n'a travaillé sur cette map depuis 24 h.")}</p>}
        {passees.length > 0 && <>
          <h4 className="equipe-sous-titre">{tr("Actives récemment")}</h4>
          {passees.map(a => ligneIA(a, true))}
        </>}
      </section>
    </div>
  )
}
