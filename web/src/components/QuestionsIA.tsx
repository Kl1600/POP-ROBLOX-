import { useEffect, useState } from 'react'
import { api } from '../api'
import { useApp, useLive, useLoad } from '../state'
import { tr } from '../i18n/t'
import { CardHead } from './ui'
import { CheckCircle2, MessageCircle } from '../icons'

// Questions à boutons posées par une IA avec l'outil MCP `ask_user` (#135, #590). Elles s'affichent dans Forge (page
// Agents, en bas de la discussion de l'agent, #891) et sur le Dashboard du site ; les questions de cadrage de POP restent
// masquées (#372).

export type QuestionIA = { id: number; agent: string | null; agent_id: number | null; question: string; choices: string[]; other: boolean; answer?: string | null
  /** #966 : seul le propriétaire de l'agent répond à sa question (celles de POP : tout éditeur). */
  can_answer?: boolean }

/** Montrer une question (#891) : la page Agents ouvre la discussion de l'agent et y fait défiler jusqu'à la question. */
export const EVT_VOIR_QUESTION = 'pop:voir-question'
// Gardée jusqu'à ce que la page Agents la prenne : elle peut n'être pas encore montée (« Voir » depuis une autre section).
let attendue: { id: number; agent: number | null } | null = null
export function voirQuestion(q: { id: number; agent_id: number | null }) {
  attendue = { id: q.id, agent: q.agent_id }
  window.dispatchEvent(new CustomEvent(EVT_VOIR_QUESTION))
}
export function prendreQuestionAttendue() { const d = attendue; attendue = null; return d }
/** Fait venir une question à l'écran et la met en avant un instant. */
export function montrerQuestion(id: number) {
  requestAnimationFrame(() => requestAnimationFrame(() => {
    const el = document.getElementById(`question-${id}`)
    if (!el) return
    el.scrollIntoView({ block: 'nearest', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })
    el.classList.add('visee'); setTimeout(() => el.classList.remove('visee'), 2500)
  }))
}

/** Questions des IA de la map encore sans réponse, en direct. */
export function useQuestionsIA(mapId: number | null | undefined) {
  const { data, reload } = useLoad<{ questions: any[]; can_answer: boolean }>(mapId ? `/api/maps/${mapId}/questions` : null, [mapId])
  useLive(['questions'], reload)
  const ia: QuestionIA[] = (data?.questions ?? []).filter(q => q.author === 'ia')
  const enAttente = ia.filter(q => !q.answer)
  return { enAttente, toutes: ia, peut: !!data?.can_answer, reload }
}

/** Une question et ses boutons. `suggestion` : dernier message écrit à l'agent, proposé comme réponse ;
 * `apres` : appelé avec la réponse enregistrée (Forge la renvoie au terminal en direct). */
export function CarteQuestion({ mapId, q, peut, suggestion, apres, avecAgent, fil }: {
  mapId: number; q: QuestionIA; peut: boolean; suggestion?: string; apres?: (reponse: string) => void; avecAgent?: boolean
  /** Dans le fil d'une discussion (#891) : encadrée, avec une icône. */
  fil?: boolean
}) {
  const app = useApp()
  // Question de l'agent d'un autre membre (#966) : visible, sans boutons.
  const autrui = q.can_answer === false && peut
  peut = peut && q.can_answer !== false
  const [autre, setAutre] = useState('')
  const [occupe, setOccupe] = useState(false)
  const repondre = async (r: string) => {
    const t = r.trim()
    if (!t || occupe) return
    setOccupe(true)
    try {
      await api.post(`/api/maps/${mapId}/questions/${q.id}`, { answer: t })
      apres?.(t)
      app.toast(tr("Réponse envoyée à {0}.", [q.agent ?? tr("l'IA")]))
    } catch (e: any) { app.toast(e.message, true); setOccupe(false) }
  }
  return <div className={'forge-question' + (fil ? ' fil' : '')} role="group" aria-label={tr("Question n° {0}", [q.id])} id={`question-${q.id}`}>
    <div className="small muted forge-question-tete">{fil && <MessageCircle size={16} aria-hidden="true" />}{avecAgent && q.agent ? tr("Question de {0}", [q.agent]) : tr("Question n° {0}", [q.id])}</div>
    <div className="forge-question-texte">{q.question}</div>
    {peut ? <>
      <div className="row" style={{ gap: 6, flexWrap: 'wrap' }}>
        {q.choices.map(c => <button key={c} className="btn" disabled={occupe} onClick={() => repondre(c)}>{c}</button>)}
      </div>
      {q.other && <form className="row" style={{ gap: 6 }} onSubmit={e => { e.preventDefault(); repondre(autre) }}>
        <input className="field" style={{ flex: 1 }} value={autre} maxLength={200} placeholder={tr("Autre réponse…")} aria-label={tr("Autre réponse à la question n° {0}", [q.id])} onChange={e => setAutre(e.target.value)} />
        <button className="btn" disabled={occupe || !autre.trim()}>{tr("Répondre")}</button>
      </form>}
      {q.other && suggestion && suggestion.length <= 200 && <button className="linkbtn small" disabled={occupe} onClick={() => repondre(suggestion)}>{tr("Utiliser « {0} » comme réponse", [suggestion])}</button>}
    </> : <div className="small muted">{autrui ? tr("Seul le propriétaire de cet agent répond.") : tr("Seuls les membres qui peuvent modifier la map répondent.")}</div>}
  </div>
}

/** Une question répondue, repliée en une ligne dans le fil de la discussion (#891). */
export function QuestionRepondue({ q }: { q: QuestionIA }) {
  return <div className="forge-question-repondue" id={`question-${q.id}`} title={q.question}>
    <CheckCircle2 size={14} aria-hidden="true" />
    <span>{tr("Vous avez répondu : {0}", [q.answer ?? ''])}</span>
  </div>
}

/** Dashboard du site : les questions des IA en attente (rien s'il n'y en a pas). */
export function QuestionsEnAttente({ mapId }: { mapId: number }) {
  const { enAttente, peut } = useQuestionsIA(mapId)
  // Lien d'une notification (/map/N?question=Q) : la question est montrée et mise en avant.
  const visee = Number(new URLSearchParams(location.search).get('question')) || null
  useEffect(() => {
    const el = visee ? document.getElementById(`question-${visee}`) : null
    if (el) { el.scrollIntoView({ behavior: 'smooth', block: 'center' }); el.classList.add('visee') }
  }, [visee, enAttente.length])
  if (!enAttente.length) return null
  return <section className="card" aria-label={tr("Questions de vos IA")}>
    <CardHead icon={<MessageCircle size={22} strokeWidth={1.5} />} title={tr("Questions de vos IA")} sub={tr("Elles attendent votre réponse pour continuer.")} />
    <div className="stack" style={{ gap: 10 }}>{enAttente.map(q => <CarteQuestion key={q.id} mapId={mapId} q={q} peut={peut} avecAgent />)}</div>
  </section>
}
