import { Fragment, useEffect, useMemo, useRef, useState } from 'react'
import { ago, api } from '../api'
import { useApp, useLive, useLoad } from '../state'
import { LOCALE, tr, txPhrase } from '../i18n/t'
import { CONSO_VIDE, type Conso, detail, jetonsDe, resume, suivreConso } from './jetons'
import { Selecteur } from './Selecteur'
import { CarteQuestion, EVT_VOIR_QUESTION, QuestionRepondue, montrerQuestion, prendreQuestionAttendue, useQuestionsIA } from './QuestionsIA'
import { oublierBrouillon } from './Retour'
import { iaActive, nomAgent } from './StudioScene'
import { ExternalLink, Loader2, LogOut, Pencil, Plus, Square, X } from '../icons'
import { TexteRiche } from './TexteRiche'
import { ConnectAiButton, useAccountAI } from './ConnectAI'
import { ClientLogo, clientName } from './AiTokens'
import { ModeAgent, modeAgent } from './ModeAgent'

// Écran Agents de Forge (#94) : les IA connectées à la map, leur tâche et son étape, leur résumé en français (#321),
// leur journal d'appels MCP en direct ; attribuer une tâche, passer en lecture seule ou couper un agent.
const ETAPES: Record<string, string> = { ecrit: tr("écrit"), compile: tr("compilé"), teste: tr("testé"), relu: tr("relu") }
const ROLES: Record<string, string> = { orchestrateur: tr("Orchestrateur"), codeur_verse: tr("Codeur Verse"), level_designer: tr("Level designer"), ui: tr("Interface"), testeur: tr("Testeur"), relecteur: tr("Relecteur"), analyste: tr("Analyste") }
/** Nom de l'IA, sans le nom technique de sa clé (#481) : Claude, Codex, ChatGPT, Cursor. */
export function famille(a: { kind?: string; name?: string }): string {
  const t = `${a.kind ?? ''} ${a.name ?? ''}`.toLowerCase()
  return t.includes('claude') ? 'Claude' : t.includes('codex') ? 'Codex' : t.includes('chatgpt') || t.includes('openai') ? 'ChatGPT' : t.includes('cursor') ? 'Cursor' : t.includes('gemini') || t.includes('antigravity') ? 'Gemini' : (a.name ?? 'IA')
}
const actif = (d?: string | null) => !!d && Date.now() - new Date(d.replace(' ', 'T') + 'Z').getTime() < 5 * 60 * 1000

type Invoke = (cmd: string, args?: Record<string, unknown>) => Promise<any>

/** Terminaux ouverts sur la page Agents (#451), retenus par map sur ce PC ; `null` = jamais choisi (tous ouverts). */
const cleOuverts = (mapId: number) => `pop-roblox-terminaux-${mapId}`
const lireOuverts = (mapId: number): number[] | null => { try { const v = JSON.parse(localStorage.getItem(cleOuverts(mapId)) ?? 'null'); return Array.isArray(v) ? v : null } catch { return null } }
const garderOuverts = (mapId: number, v: number[]) => { try { localStorage.setItem(cleOuverts(mapId), JSON.stringify(v)) } catch { /* stockage indisponible */ } }

/** Consigne envoyée à l'IA quand on clique sur « Prendre » (#570), la même que celle des agents lancés par Forge. */
export const consigneTache = (map: string, t: { number: number; title: string }) =>
  tr("Tu travailles sur POP Roblox, map {0}. Prends la tâche #{1} ({2}) : lis-la avec get_task, passe-la en cours, avance en notant ta progression avec save_progress, puis termine-la. Une fois finie, résume en deux phrases ce que tu as fait et demande si tu dois continuer : ne prends pas d'autre tâche de toi-même. Réponds en français.", [map, t.number, t.title])

/** IA qu'on fait parler en direct sur le PC (#607, #621) : outil de Forge, commandes d'installation et de connexion. */
export const IA_DIRECTES: Record<string, { outil: string; installer: string; connecter: string; compte: string; kind?: string }> = {
  Claude: { outil: 'claude_code', installer: 'claude_installer', connecter: 'connexion_claude', compte: 'Claude' },
  Codex: { outil: 'codex', installer: 'codex_installer', connecter: 'connexion_codex', compte: 'ChatGPT' },
  Cursor: { outil: 'cursor_agent', installer: 'cursor_installer', connecter: 'connexion_cursor', compte: 'Cursor', kind: 'cursor' },
  // Gemini passe par Antigravity CLI, qui remplace Gemini CLI (#640).
  Gemini: { outil: 'antigravity', installer: 'gemini_installer', connecter: 'connexion_gemini', compte: 'Google', kind: 'gemini' },
}
/** Autorisations des terminaux Claude (#663) : « Mode auto » (par défaut depuis #691) ou « Demander à chaque fois »,
 * gardé sur ce PC pour les prochains terminaux. Seul un « Demander » choisi par l'humain ('0') coupe le mode auto. */
const CLE_MODE_AUTO = 'pop.forge.claude.auto'
const lireModeAuto = () => { try { return localStorage.getItem(CLE_MODE_AUTO) !== '0' } catch { return true } }
const garderModeAuto = (v: boolean) => { try { localStorage.setItem(CLE_MODE_AUTO, v ? '1' : '0') } catch { /* stockage indisponible */ } }
const PHRASE_MODE_AUTO = "Claude modifie les fichiers et lance les commandes sans vous demander ; il ne vous demande que ce qui lui paraît risqué. Les suppressions dans UEFN attendent toujours votre validation."
const PHRASE_DEMANDER = "Claude vous demande avant de modifier un fichier ou de lancer une commande."

/** Ouvre une IA en direct sur le PC (#466, #501, #621) avec sa clé d'agent de Forge ; renvoie l'agent. */
export async function ouvrirClaudeDirect(mapId: number, map: string, invoke: Invoke, nom = 'Claude', outil = 'claude_code', kind = outil): Promise<number> {
  const cle = await api.post<{ id: number; token: string }>('/api/me/tokens', { name: nom, kind, scope: 'write', map: mapId, forge: true })
  try { await invoke('direct_ouvrir', { outil, token: cle.token, map, agent: cle.id, ...(outil === 'claude_code' ? { auto: lireModeAuto() } : {}) }); return cle.id }
  catch (e) { await api.del(`/api/tokens/${cle.id}`).catch(() => {}); throw e }
}

/** Numéro du nouvel agent d'une IA (#769) : le plus petit libre parmi les agents encore présents (affichés ou en
 *  direct) ; un agent supprimé libère le sien. « Claude · agent 2 » si « Claude · agent 1 » est là, etc. */
/** Nom affiché d'un agent (#796) : celui donné dans Forge (« Claude · agent 2 » ou renommé), sinon le nom de son IA. */
export function nomAffiche(a: { kind?: string; name?: string; forge?: boolean }): string {
  return a.forge || / · agent \d+$/.test(a.name ?? '') ? (a.name ?? famille(a)) : famille(a)
}

export function numeroLibre(agents: any[], ia: string, presents: number[]): number {
  const pris = new Set(agents.filter(a => presents.includes(a.id))
    .map(a => new RegExp(`^${ia.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')} · agent (\\d+)$`).exec(a.name ?? '')?.[1]).filter(Boolean).map(Number))
  let n = 1
  while (pris.has(n)) n++
  return n
}

/** Par défaut, un terminal par IA connectée (#481) : la plus récemment active de chaque famille (Claude, Codex…). */
const idsParDefaut = (agents: any[]) => agents.filter(a => a.last_used && !a.forge)
  .sort((x, y) => String(y.last_used).localeCompare(String(x.last_used)))
  .filter((a, i, l) => l.findIndex(b => famille(b) === famille(a)) === i).map(a => a.id)

/** Dernière mission et dernière demande déjà envoyées (#668). Hors du composant : changer d'onglet dans Forge le démonte,
 * et Forge lui repasse la même mission au retour ; un `useRef` repartirait de zéro et renverrait la consigne. */
let missionEnvoyee: number | undefined
let demandeEnvoyee: number | undefined

type Depart = { etat: 'cours' | 'ok' | 'attente' | 'aucune' | 'erreur'; texte: string }
/** Consigne libre pour une IA (#592), sans tâche : par exemple un retour à formaliser. `n` change à chaque envoi. */
export type Mission = { n: number; titre: string; consigne: string }

/** `demande` change à chaque clic sur « Prendre » (#570) : l'IA démarre la tâche `tache` sans autre clic.
 * `mission` (#592) : une consigne libre, envoyée de la même façon à une IA. */
export function ForgeAgents({ mapId, tache, demande, mission, invoke }: { mapId: number; tache?: number | null; demande?: number; mission?: Mission | null; invoke?: Invoke }) {
  const app = useApp()
  const { data, reload } = useLoad<any[]>(`/api/maps/${mapId}/agents`, [mapId])
  const { data: res, reload: relireRes } = useLoad<any>(`/api/maps/${mapId}/resumes`, [mapId])
  const { data: taches, reload: relireTaches } = useLoad<any>(`/api/maps/${mapId}/tasks`, [mapId])
  const tout = () => { reload(); relireRes() }
  useLive(['ai', 'agents', 'fil'], tout)
  useLive(['tasks'], () => { reload(); relireTaches() })
  // Chaque appel d'outil d'un agent arrive sur le WebSocket de la map (#298) : l'écran suit en direct.
  useEffect(() => app.subscribe(m => { if (m?.t === 'agent') tout() }), [mapId])
  const [choisis, setChoisis] = useState<number[] | null>(() => lireOuverts(mapId))
  const cleOrdre = `pop.forge.ordre.${mapId}`
  const [ordre, setOrdre] = useState<number[]>(() => { try { return JSON.parse(localStorage.getItem(cleOrdre) ?? '[]') } catch { return [] } })
  useEffect(() => { try { setOrdre(JSON.parse(localStorage.getItem(cleOrdre) ?? '[]')) } catch { setOrdre([]) } }, [mapId])
  const changerOrdre = (l: number[]) => { setOrdre(l); try { if (l.length) localStorage.setItem(cleOrdre, JSON.stringify(l)); else localStorage.removeItem(cleOrdre) } catch { /* stockage indisponible */ } }
  const [glisse, setGlisse] = useState<number | null>(null)
  // Terminaux en direct (#466) : agents dont Forge fait tourner l'outil.
  const [directs, setDirects] = useState<number[]>([])
  // Une seule lecture à la fois (#809) : Forge occupé ne doit pas empiler les appels.
  const lectureDirects = useRef(false)
  const relireDirects = () => {
    if (!invoke || lectureDirects.current) return
    lectureDirects.current = true
    invoke('direct_actifs').then((l: number[]) => setDirects(d => { const n = l ?? []; return n.join(',') === d.join(',') ? d : n }))
      .catch(() => setDirects([])).finally(() => { lectureDirects.current = false })
  }
  useEffect(() => { relireDirects(); const t = setInterval(relireDirects, 3000); return () => clearInterval(t) }, [invoke])
  useEffect(() => setChoisis(lireOuverts(mapId)), [mapId])
  // Agents interrompus (#776) : Forge s'est fermé (plantage) sans les arrêter ; on peut les reprendre.
  const [interrompus, setInterrompus] = useState<{ agent: number; outil: string; map: string }[]>([])
  const relireInterrompus = () => { invoke?.('direct_interrompus').then((l: any[]) => setInterrompus(l ?? [])).catch(() => setInterrompus([])) }
  useEffect(() => { relireInterrompus() }, [invoke])
  const [reprise, setReprise] = useState<number | null>(null)
  const reprendre = async (agent: number) => {
    setReprise(agent)
    try {
      const { token } = await api.post<{ token: string }>(`/api/tokens/${agent}/secret`)
      await invoke!('direct_reprendre', { agent, token })
      relireDirects(); relireInterrompus(); changer([...affiches.map(a => a.id).filter(x => x !== agent), agent]); basculer(agent, true); reload()
      app.toast(tr("Agent repris : il retrouve sa conversation et sa tâche."))
    } catch (e: any) {
      if (/introuvable|not found|404/i.test(String(e?.message ?? e))) { await invoke!('direct_oublier', { agent }).catch(() => {}); relireInterrompus(); app.toast(tr("Cet agent n’existe plus : il a été retiré."), true) }
      else app.toast(String(e?.message ?? e), true)
    } finally { setReprise(null) }
  }
  const oublier = (agent: number) => { invoke?.('direct_oublier', { agent }).then(relireInterrompus).catch(() => {}) }
  // IA connectées au compte (#600) : « + Terminal » en crée un nouvel agent ; sans IA, on propose d'en connecter une.
  const ia = useAccountAI(false)
  const [connecter, setConnecter] = useState(false)
  useEffect(() => { if (connecter && ia.live.length) setConnecter(false) }, [connecter, ia.live.length])
  const liste: any[] = Array.isArray(taches) ? taches : taches?.tasks ?? []
  const ouvertes = liste.filter(t => t.status !== 'done')
  const agir = async (f: () => Promise<any>, ok: string) => { try { const r = await f(); app.toast(r?.message ?? ok); reload(); relireTaches() } catch (e: any) { app.toast(e.message, true) } }
  // Tâche ouverte depuis le site (« Ouvrir dans Forge », #297) : montrée par l'agent qui l'a prise, s'il y en a un.
  const cible = tache ? liste.find(t => t.number === tache) : null
  const porteur = cible ? data?.find(a => a.task?.number === tache) ?? data?.find(a => a.attribuees?.some((x: any) => x.number === tache)) : null
  // #738 : « Prise par » seulement pour l'agent qui tient la tâche ; attribuée seulement, on dit ce qu'il fait d'abord.
  const attendues: number[] = (cible?.deps ?? []).filter((n: number) => liste.find(t => t.number === n)?.status !== 'done')
  const phrasePorteur = !porteur ? ''
    : porteur.task?.number === tache ? tr("Prise par {0} : sa conversation est ci-dessous.", [porteur.name])
    : porteur.task?.number && attendues.length ? tr("#{0} attend {1} : {2} fait d'abord #{3}, puis la reprendra. Sa conversation est ci-dessous.", [tache, attendues.map(n => '#' + n).join(', '), porteur.name, porteur.task.number])
    : porteur.task?.number ? tr("Attribuée à {0}, qui finit d'abord #{1}. Sa conversation est ci-dessous.", [porteur.name, porteur.task.number])
    : attendues.length ? tr("Attribuée à {0}. #{1} attend {2} : elle sera prise ensuite.", [porteur.name, tache, attendues.map(n => '#' + n).join(', ')])
    : tr("Attribuée à {0}, qui la prendra à sa prochaine action. Sa conversation est ci-dessous.", [porteur.name])
  const [depart, setDepart] = useState<Depart | null>(null)
  // Bulles de dialogue ouvertes (#739) : un agent qui reçoit une consigne ou pose une question ouvre la sienne.
  const [bulles, setBulles] = useState<number[]>([])
  const basculer = (id: number, v: boolean) => setBulles(l => v ? (l.includes(id) ? l : [...l, id]) : l.filter(x => x !== id))
  // « Voir » sur l'annonce d'une question (#891) : la discussion de l'agent s'ouvre et défile jusqu'à la question.
  const voir = (d: { id: number; agent: number | null } | null) => {
    if (!d) return
    if (d.agent && document.getElementById(`agent-${d.agent}`)) basculer(d.agent, true)
    montrerQuestion(d.id)
  }
  useEffect(() => {
    const f = () => voir(prendreQuestionAttendue())
    window.addEventListener(EVT_VOIR_QUESTION, f)
    return () => window.removeEventListener(EVT_VOIR_QUESTION, f)
  }, [])
  // Arrivée sur la page par « Voir » depuis une autre section : la question attendue est montrée une fois les agents chargés.
  useEffect(() => { if (data) voir(prendreQuestionAttendue()) }, [!!data])
  // L'agent de la tâche ouverte depuis le site : sa bulle s'ouvre (on peut ensuite la réduire).
  useEffect(() => { if (porteur) basculer(porteur.id, true) }, [porteur?.id])
  const { enAttente: questions, peut: peutRepondre } = useQuestionsIA(mapId)
  useEffect(() => { setDepart(null) }, [tache, mission?.n])
  useEffect(() => {
    if (!mission || missionEnvoyee === mission.n || !data || !app.canEdit) return
    missionEnvoyee = mission.n
    lancerMission(mission, data)
  }, [mission?.n, data])
  useEffect(() => {
    if (!demande || demandeEnvoyee === demande || !data || !cible || !app.canEdit) return
    demandeEnvoyee = demande
    demarrer(cible, data)
  }, [demande, data, cible?.id])
  // « Prendre » (#570) : un terminal Claude en direct déjà ouvert reçoit la consigne ; sinon Forge en ouvre un si Claude
  // Code est installé ; sinon la tâche est confiée à l'IA connectée la plus récente, qui lit ses messages à sa prochaine action.
  /** Envoie `consigne` à une IA (#570, #592) : terminal en direct déjà ouvert, sinon Claude Code lancé par Forge, sinon
   * l'IA connectée par MCP la plus récente (message lu à sa prochaine action). `numero` : tâche à lui attribuer. */
  const lancer = async (consigne: string, agents: any[], numero?: number): Promise<{ mode: 'direct' | 'message' | 'aucune'; nom?: string }> => {
    const vivants: number[] = invoke ? await invoke('direct_actifs').catch(() => []) ?? [] : []
    const enDirect = agents.find(a => vivants.includes(a.id))
    let id: number | undefined = enDirect?.id
    let nom = enDirect ? famille(enDirect) : 'Claude'
    // Aucun agent en direct (#720) : Forge en ouvre un avec une IA installée sur ce PC (Claude, Codex, Cursor, Gemini),
    // comme « + Terminal », au lieu de confier la tâche à une IA qui ne lit ses messages qu'à sa prochaine action.
    if (!id && invoke) {
      const outils: any[] = await invoke('outils_ia').catch(() => []) ?? []
      const choix = Object.entries(IA_DIRECTES).find(([, c]) => outils.find(o => o.id === c.outil && o.lancable))
      if (choix) {
        const [n, c] = choix
        nom = n
        const rang = numeroLibre(agents, n, [...vivants, ...affiches.map(a => a.id)])
        id = await ouvrirClaudeDirect(mapId, app.map?.name ?? '', invoke, tr("{0} · agent {1}", [n, rang]), c.outil, c.kind ?? c.outil)
      }
    }
    if (id && invoke) {
      if (numero) await api.post(`/api/maps/${mapId}/agents/${id}/assign`, { number: numero }).catch(() => {})
      await invoke('direct_ecrire', { agent: id, texte: consigne })
      relireDirects(); montrer(id); reload(); relireTaches()
      return { mode: 'direct', nom }
    }
    const ia = agents.filter(a => a.last_used && !a.forge).sort((x, y) => String(y.last_used).localeCompare(String(x.last_used)))[0]
    if (ia) {
      if (numero) await api.post(`/api/maps/${mapId}/agents/${ia.id}/assign`, { number: numero })
      await api.post(`/api/maps/${mapId}/agents/${ia.id}/messages`, { body: consigne })
      montrer(ia.id, famille(ia)); reload(); relireTaches()
      return { mode: 'message', nom: ia.name }
    }
    return { mode: 'aucune' }
  }
  const lancerMission = async (m: Mission, agents: any[]) => {
    setDepart({ etat: 'cours', texte: tr("Démarrage de l'IA…") })
    try {
      const r = await lancer(m.consigne, agents)
      if (r.mode !== 'aucune') oublierBrouillon(mapId)
      setDepart(r.mode === 'direct' ? { etat: 'ok', texte: tr("{0} a reçu votre retour : il le met en forme et vous pose ses questions ici.", [r.nom ?? 'Claude']) }
        : r.mode === 'message' ? { etat: 'attente', texte: tr("Aucune IA installée sur ce PC pour répondre en direct : retour envoyé à {0}, qui s'en occupera à sa prochaine action. Installez Claude, Codex, Cursor ou Gemini depuis « + Agent » pour un agent en direct.", [r.nom]) }
        : { etat: 'aucune', texte: tr("Aucune IA connectée à cette map : connectez-en une, puis renvoyez votre retour (il est gardé dans la fenêtre).") })
    } catch (e: any) { setDepart({ etat: 'erreur', texte: String(e?.message ?? e) }) }
  }
  const demarrer = async (t: any, agents: any[]) => {
    if (t.status === 'done') return
    const deja = agents.find(a => a.task?.number === t.number) ?? agents.find(a => a.attribuees?.some((x: any) => x.number === t.number))
    const vivants: number[] = invoke ? await invoke('direct_actifs').catch(() => []) ?? [] : []
    // Tenue par un agent en direct (ou, hors de Forge, par n'importe quel agent) : on montre son terminal.
    if (deja && (vivants.includes(deja.id) || !invoke)) { montrer(deja.id, famille(deja)); setDepart({ etat: 'ok', texte: tr("Déjà prise par {0} : sa conversation est ci-dessous.", [deja.name]) }); return }
    // Tenue par un agent qui ne répond pas en direct (#720) : la tâche est libérée (note de reprise), puis confiée à un
    // agent en direct.
    if (deja) await api.post(`/api/maps/${mapId}/agents/${deja.id}/release`, {}).catch(() => {})
    const consigne = consigneTache(app.map?.name ?? '', t)
    setDepart({ etat: 'cours', texte: tr("Démarrage de l'IA…") })
    try {
      const r = await lancer(consigne, agents, t.number)
      setDepart(r.mode === 'direct' ? { etat: 'ok', texte: tr("{0} a commencé la tâche #{1}. Vous pouvez lui écrire dans sa bulle.", [r.nom ?? 'Claude', t.number]) }
        : r.mode === 'message' ? { etat: 'attente', texte: tr("Aucune IA installée sur ce PC pour répondre en direct : tâche confiée à {0}, qui la commencera à sa prochaine action. Installez Claude, Codex, Cursor ou Gemini depuis « + Agent » pour un agent en direct.", [r.nom]) }
        : { etat: 'aucune', texte: tr("Aucune IA connectée à cette map : connectez-en une pour qu'elle prenne la tâche.") })
    } catch (e: any) { setDepart({ etat: 'erreur', texte: String(e?.message ?? e) }) }
  }
  // Montre le terminal de l'agent `id` (IA `fam`), à la place des autres terminaux de la même IA.
  // Tâche finie par un agent (#591) : une tâche qui passe à « Faite » alors qu'un agent la portait ; sa carte de fin
  // s'affiche dans son terminal. Au premier chargement, rien n'est signalé.
  const statuts = useRef<Record<number, string>>({})
  const liens = useRef<Record<number, number>>({})
  const [fins, setFins] = useState<Record<number, { number: number; title: string }>>({})
  useEffect(() => {
    if (!data || !taches) return
    const nouv: Record<number, { number: number; title: string }> = {}
    for (const t of liste) {
      const avant = statuts.current[t.number]
      if (avant && avant !== 'done' && t.status === 'done') {
        const ag = data.find(a => a.task?.number === t.number)?.id ?? liens.current[t.number]
        if (ag) nouv[ag] = { number: t.number, title: t.title }
      }
      statuts.current[t.number] = t.status
    }
    for (const a of data) {
      if (a.task?.number) liens.current[a.task.number] = a.id
      for (const x of a.attribuees ?? []) liens.current[x.number] = a.id
    }
    if (Object.keys(nouv).length) setFins(f => ({ ...f, ...nouv }))
  }, [data, taches])
  const finir = async (a: any, choix: 'suivante' | 'discuter' | 'fermer') => {
    const fin = fins[a.id]
    setFins(f => { const n = { ...f }; delete n[a.id]; return n })
    const enDirect = !!invoke && directs.includes(a.id)
    if (choix === 'discuter') { basculer(a.id, true); setTimeout(() => document.querySelector<HTMLInputElement>(`#agent-${a.id} .term-invite input`)?.focus(), 50); return }
    if (choix === 'fermer') {
      if (enDirect) invoke!('direct_fermer', { agent: a.id }).finally(() => { relireDirects(); if (a.forge) api.del(`/api/tokens/${a.id}`).then(reload).catch(() => {}) })
      fermer(a.id); return
    }
    // Tâche suivante : celle que conseille POP, sinon la première tâche à faire que personne ne porte.
    try {
      const guide = await api.get<any>(`/api/maps/${mapId}/guide`).catch(() => null)
      const libre = (t: any) => t.status === 'todo' && t.number !== fin?.number && !data?.some(x => x.task?.number === t.number || x.attribuees?.some((y: any) => y.number === t.number))
      const t = (guide?.suggestions ?? []).find((x: any) => x.number !== fin?.number) ?? liste.find(libre)
      if (!t) { app.toast(tr("Plus aucune tâche à faire sur cette map.")); return }
      const consigne = consigneTache(app.map?.name ?? '', t)
      await api.post(`/api/maps/${mapId}/agents/${a.id}/assign`, { number: t.number }).catch(() => {})
      if (enDirect) await invoke!('direct_ecrire', { agent: a.id, texte: consigne })
      else await api.post(`/api/maps/${mapId}/agents/${a.id}/messages`, { body: consigne })
      reload(); relireTaches()
      app.toast(tr("#{0} confiée à {1}.", [t.number, famille(a)]))
    } catch (e: any) { app.toast(String(e?.message ?? e), true) }
  }
  const montrer = (id: number, fam = 'Claude') => {
    const l = data ?? []
    const v = [...(choisis ?? idsParDefaut(l)).filter(x => x !== id && famille(l.find(y => y.id === x) ?? {}) !== fam), id]
    setChoisis(v); garderOuverts(mapId, v); basculer(id, true)
  }
  if (!data) return null
  // Par défaut, un terminal par IA (#481) : la plus récemment active de chaque famille (Claude, Codex…).
  // Chaque agent en direct dans Forge a son icône (#739) : on voit toujours quand il pose une question.
  const ids = [...new Set([...(choisis ?? idsParDefaut(data)), ...directs])].filter(id => !data.find(a => a.id === id)?.forge || directs.includes(id))
  // L'agent de la tâche ouverte depuis le site est toujours affiché.
  // Ordre choisi par l'humain (#757) : glisser-déposer les icônes ; par défaut, l'ordre habituel.
  const rang = (id: number) => { const k = ordre.indexOf(id); return k < 0 ? Infinity : k }
  const affiches = data.filter(a => ids.includes(a.id) || a.id === porteur?.id)
    .map((a, i) => ({ a, i })).sort((x, y) => (rang(x.a.id) - rang(y.a.id)) || (x.i - y.i)).map(x => x.a)
  const placer = (id: number, avant: number | null) => {
    const l = affiches.map(a => a.id).filter(x => x !== id)
    const k = avant === null ? l.length : l.indexOf(avant)
    l.splice(k < 0 ? l.length : k, 0, id)
    changerOrdre(l)
  }
  const decaler = (id: number, pas: number) => {
    const l = affiches.map(a => a.id); const k = l.indexOf(id); const j = k + pas
    if (k < 0 || j < 0 || j >= l.length) return
    l.splice(k, 1); l.splice(j, 0, id); changerOrdre(l)
  }
  const changer = (v: number[]) => { setChoisis(v); garderOuverts(mapId, v) }
  const ouvrir = (id: number) => { changer([...affiches.map(a => a.id).filter(x => x !== id), id]); basculer(id, true) }
  const fermer = (id: number) => changer(affiches.map(a => a.id).filter(x => x !== id))

  // Hors de Forge et sans fenêtre : connecté en ce moment, ou réglé autrement que « Agit » (pour pouvoir le rétablir).
  const horsForge = data.filter(a => !a.forge && !affiches.includes(a) && (iaActive(a.last_used, a.fini) || a.scope === 'read' || a.scope === 'off'))
  const sansTerminal = questions.filter(q => !affiches.some(a => a.id === q.agent_id))
  return <div className="term-page">
    <div className="term-haut">
      {app.canEdit && <PlusTerminal mapId={mapId} invoke={invoke} lance={id => { relireDirects(); changer([...affiches.map(a => a.id), id]); basculer(id, true); reload() }} iaCompte={ia.live} numeros={Object.fromEntries(Object.keys(IA_DIRECTES).map(n => [n, numeroLibre(data, n, [...directs, ...affiches.map(a => a.id)])]))} demanderConnexion={() => setConnecter(true)} />}
      <h1 className="forge-h1" style={{ margin: 0, fontSize: 20 }}>{tr("Agents")}</h1>
      {res?.equipe?.phrase && <span className="muted small">{txPhrase(res.equipe.phrase)}</span>}
      <div style={{ flex: 1 }} />
      {[...affiches, ...horsForge].length > 1 && <Equipe mapId={mapId} agents={[...affiches, ...horsForge].map(a => a.id)} directs={directs} invoke={invoke} />}
    </div>
    {interrompus.filter(i => i.map === (app.map?.name ?? i.map)).length > 0 && app.canEdit && <div className="card stack" role="alert" style={{ padding: '12px 16px', gap: 8 }}>
      <b>{tr("Agents interrompus")}</b>
      <span className="small muted">{tr("Forge s’est fermé sans les arrêter (plantage ?). Reprenez-les : ils retrouvent leur conversation et leur tâche.")}</span>
      {interrompus.filter(i => i.map === (app.map?.name ?? i.map)).map(i => {
        const a = data.find(x => x.id === i.agent)
        return <div key={i.agent} className="row" style={{ gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
          <span style={{ flex: 1, minWidth: 200 }}>{a?.name ?? i.outil}{a?.task && a.task.status !== 'done' ? ' · ' + tr("tient #{0} {1}", [a.task.number, a.task.title]) : ''}</span>
          <button className="btn pri" disabled={reprise !== null || !invoke} onClick={() => reprendre(i.agent)}>{reprise === i.agent ? tr("Reprise…") : tr("Reprendre")}</button>
          <button className="btn" onClick={() => oublier(i.agent)}>{tr("Oublier")}</button>
        </div>
      })}
    </div>}
    {connecter && <div className="card stack" style={{ gap: 10 }}>
      <div className="row" style={{ justifyContent: 'space-between' }}><b style={{ fontWeight: 500 }}>{tr("Connectez une IA pour créer vos agents")}</b><button className="iconbtn" aria-label={tr("Fermer")} onClick={() => setConnecter(false)}><X size={16} /></button></div>
      <ConnectAiButton />
    </div>}
    {sansTerminal.length > 0 && <div className="card stack" style={{ gap: 10 }} aria-label={tr("Questions de vos IA")}>
      {sansTerminal.map(q => <CarteQuestion key={q.id} mapId={mapId} q={q} peut={peutRepondre} avecAgent
        apres={rep => { if (q.agent_id) api.post(`/api/maps/${mapId}/agents/${q.agent_id}/messages`, { body: tr("Réponse à ta question n° {0} (« {1} ») : {2}", [q.id, q.question, rep]) }).catch(() => {}) }} />)}
    </div>}
    {mission && !tache && <div className="card forge-tache" role="status">
      <b style={{ fontWeight: 500 }}>{mission.titre}</b>
      <div className={depart?.etat === 'erreur' ? 'err' : 'muted'} style={{ fontSize: 13.5 }}>{depart?.texte ?? tr("Chargement…")}</div>
      {depart?.etat === 'aucune' && <div className="row" style={{ gap: 8, marginTop: 8 }}><a className="btn pri" href="/parametres?onglet=ia">{tr("Connecter une IA")}</a></div>}
    </div>}
    {tache && <div className="card forge-tache" role="status">
      <b style={{ fontWeight: 500 }}>{tr("Tâche #{0}", [tache])}{cible ? ' · ' + cible.title : ''}</b>
      <div className={depart?.etat === 'erreur' ? 'err' : 'muted'} style={{ fontSize: 13.5 }} role={depart?.etat === 'erreur' ? 'alert' : undefined}>{!cible ? (taches ? tr("Tâche introuvable sur cette map.") : tr("Chargement…"))
        : cible.status === 'done' ? tr("Cette tâche est terminée.")
        : depart ? depart.texte
        : porteur ? phrasePorteur
        : cible.status === 'done' ? tr("Cette tâche est terminée.") : tr("Aucun agent ne l'a prise : attribuez-la à un agent ci-dessous.")}</div>
      {cible && cible.status !== 'done' && !porteur && app.canEdit && (!depart || depart.etat === 'aucune' || depart.etat === 'erreur') && <div className="row" style={{ gap: 8, marginTop: 8 }}>
        {depart?.etat === 'aucune'
          ? <a className="btn pri" href="/parametres?onglet=ia">{tr("Connecter une IA")}</a>
          : <button className="btn pri" onClick={() => demarrer(cible, data)}>{tr("Lancer l'IA sur cette tâche")}</button>}
      </div>}
    </div>}
    {/* Agents sans terminal qui tiennent encore une tâche (#670) : Forge fermé, IA partie sans release_task. */}
    {data.filter(a => !affiches.includes(a) && !horsForge.includes(a) && a.task && a.task.status !== 'done' && !iaActive(a.last_used)).map(a => <div key={'h' + a.id} className="card forge-ligne" style={{ padding: '10px 14px' }} role="status">
      <span className="forge-point" aria-hidden="true" />
      <span style={{ flex: 1 }}>
        <b style={{ fontWeight: 500 }}>{nomAgent(a.owner, a.id)}</b>
        <span className="muted"> · {a.last_used ? tr("hors ligne · dernier appel {0}", [ago(a.last_used)]) : tr("jamais connecté")} · {tr("tient #{0} {1}", [a.task.number, a.task.title])}</span>
      </span>
      <button className="btn pri" onClick={() => agir(() => api.post(`/api/maps/${mapId}/agents/${a.id}/release`, {}), tr("Tâche #{0} libérée", [a.task.number]))}>{tr("Libérer la tâche")}</button>
      <button className="btn" onClick={() => confirm(tr("Libérer #{0} et couper « {1} » ? Il ne pourra plus rien faire tant qu’un humain ne l’aura pas réactivé.", [a.task.number, nomAgent(a.owner, a.id)])) && agir(() => api.post(`/api/maps/${mapId}/agents/${a.id}/release`, { couper: true }), tr("Agent coupé"))}>{tr("Couper")}</button>
    </div>)}
    {/* Agents connectés hors de Forge sans terminal ouvert (#723) : visibles ici avec leur mode, même fermés ou coupés. */}
    {horsForge.map(a => <div key={'x' + a.id} className="card forge-ligne" style={{ padding: '10px 14px', flexWrap: 'wrap' }} role="group" aria-label={nomAgent(a.owner, a.id)}>
      <span className="forge-point" style={{ background: a.scope === 'off' ? 'var(--red)' : iaActive(a.last_used, a.fini) ? 'var(--tg)' : undefined }} aria-hidden="true" />
      <ClientLogo kind={a.kind ?? 'autre'} size={14} />
      <span style={{ flex: 1, minWidth: 180 }}>
        <b style={{ fontWeight: 500 }}>{nomAgent(a.owner, a.id)}</b>
        <span className="muted"> · {tr("hors de Forge")}{a.last_used ? ' · ' + tr("dernier appel {0}", [ago(a.last_used)]) : ''}{a.task && a.task.status !== 'done' ? ' · ' + tr("tient #{0} {1}", [a.task.number, a.task.title]) : ''}</span>
      </span>
      <ModeAgent mapId={mapId} a={a} agir={agir} />
      <button className="btn" onClick={() => ouvrir(a.id)}>{tr("Ouvrir sa fenêtre")}</button>
    </div>)}
    {!data.length ? <p className="muted">{tr("Aucune IA connectée à cette map. Connectez votre IA (Claude Code, Codex, Cursor…) dans IA connectées (menu du profil), ou lancez-en une avec « + Agent ».")}</p>
      : !affiches.length ? <p className="muted">{tr("Aucun agent affiché : « + Agent » en crée un.")}</p>
      : <>
        {ordre.length > 0 && <div className="row" style={{ justifyContent: 'flex-end' }}><button className="linkbtn small" onClick={() => changerOrdre([])}>{tr("Disposition par défaut")}</button></div>}
        <div className="postes" role="group" aria-label={tr("Agents de la map")}>
        {affiches.map(a => <PosteAgent key={a.id} mapId={mapId} a={a} phrase={res?.agents?.find((x: any) => x.id === a.id)?.phrase}
          glisse={glisse === a.id} glisser={v => setGlisse(v ? a.id : null)} deposer={() => { if (glisse !== null && glisse !== a.id) placer(glisse, a.id); setGlisse(null) }}
          decaler={pas => decaler(a.id, pas)}
          cible={porteur?.id === a.id} ouvertes={ouvertes} agir={agir} fin={fins[a.id]} finir={c => finir(a, c)}
          ouvert={bulles.includes(a.id)} basculer={v => basculer(a.id, v)}
          direct={invoke && directs.includes(a.id) ? invoke : undefined}
          fermer={() => {
            if (invoke && directs.includes(a.id)) {
              if (!confirm(tr("Arrêter {0} ? Sa conversation se ferme.", [a.name]))) return
              // L'agent arrêté, sa clé d'agent de Forge est retirée (#487).
              invoke('direct_fermer', { agent: a.id }).finally(() => { relireDirects(); if (a.forge) api.del(`/api/tokens/${a.id}`).then(reload).catch(() => {}) })
            }
            fermer(a.id)
          }}
          aPart={invoke ? () => invoke('fenetre_terminal', { map: mapId, agent: a.id, titre: a.name }).catch(() => app.toast(tr("Mettez Forge à jour (Réglages → Vérifier les mises à jour) pour ouvrir un terminal dans une fenêtre à part."), true)) : () => window.open(`/forge/terminal?map=${mapId}&agent=${a.id}`, '_blank')} />)}
      </div></>}
  </div>
}

/** Un terminal de la grille : barre (nom, rôle, modes, fenêtre à part, fermer), terminal, attribution. */
export function Fenetre({ mapId, a, phrase, cible, ouvertes, agir, fermer, aPart, style, direct, fin, finir }: { mapId: number; a: any; phrase?: string; cible?: boolean; ouvertes: any[]; agir: (f: () => Promise<any>, ok: string) => void; fermer?: () => void; aPart?: () => void; style?: React.CSSProperties; direct?: Invoke
  /** Tâche que l'agent vient de finir (#591) et le choix de la suite. */
  fin?: { number: number; title: string }; finir?: (choix: 'suivante' | 'discuter' | 'fermer') => void }) {
  const app = useApp()
  const mode = modeAgent(a.scope)
  // Questions à boutons de cet agent (#590), en bas de son terminal (#891) ; le dernier message écrit est proposé comme réponse.
  const { enAttente, peut } = useQuestionsIA(mapId)
  const questions = enAttente.filter(q => q.agent_id === a.id)
  const [dernier, setDernier] = useState('')
  // Mode d'autorisation de Claude en direct (#663), lu dans son terminal ; le changer relance Claude.
  const [auto, setAuto] = useState<boolean | undefined>(undefined)
  // Jetons de la session (#724), tenus par son terminal en direct.
  const [conso, setConso] = useState<Conso>(CONSO_VIDE)
  const changerAuto = async (v: boolean) => {
    if (!direct) return
    try { await direct('direct_mode', { agent: a.id, auto: v }); garderModeAuto(v); setAuto(v) }
    catch (er: any) { app.toast(/not allowed|not found|unknown/i.test(String(er?.message ?? er)) ? tr("Mettez Forge à jour (Réglages → Vérifier les mises à jour) pour choisir le mode auto.") : String(er?.message ?? er), true) }
  }
  // La réponse part aussi à l'agent : dans son terminal en direct, sinon en message POP (read_messages).
  const transmettre = (q: { id: number; question: string }, rep: string) => {
    const texte = tr("Réponse à ta question n° {0} (« {1} ») : {2}", [q.id, q.question, rep])
    const envoi = direct ? direct('direct_ecrire', { agent: a.id, texte }) : api.post(`/api/maps/${mapId}/agents/${a.id}/messages`, { body: texte })
    Promise.resolve(envoi).catch(() => {})
    setDernier('')
  }
  const basFil = questions.length ? questions.map(q => <CarteQuestion key={q.id} mapId={mapId} q={q} peut={peut} suggestion={dernier} apres={rep => transmettre(q, rep)} fil />) : null
  useEffect(() => { if (questions.length) requestAnimationFrame(() => { const c = document.querySelector(`#agent-${a.id} .term-corps`); if (c) c.scrollTop = c.scrollHeight }) }, [questions.map(q => q.id).join(',')])
  return <div id={`agent-${a.id}`} className={'term' + (cible ? ' forge-cible' : '')} style={style}>
    <div className="term-barre">
      <span className="forge-point" style={{ background: mode === 'off' ? 'var(--red)' : actif(a.last_used) ? 'var(--tg)' : '#6b6b6b' }} aria-hidden="true" />
      <b title={a.name}>{nomAffiche(a)}</b>
      <span className="term-doux" title={a.forge ? tr("Lancé depuis POP Roblox (+ Terminal)") : tr("Connecté depuis l’app de l’IA ou un terminal, hors de POP Roblox")}>{a.forge ? tr("POP Roblox") : tr("hors de Forge")}</span>
      {direct && <span className="term-direct">{tr("en direct")}</span>}
      {direct && auto !== undefined && <div className="term-modes" role="group" aria-label={tr("Autorisations de {0}", [a.name])}>
        {([[false, tr("Demander")], [true, tr("Mode auto")]] as const).map(([v, l]) => <button key={l} className={auto === v ? 'on' : ''} aria-pressed={auto === v} disabled={!app.canEdit}
          title={tr(v ? PHRASE_MODE_AUTO : PHRASE_DEMANDER) + (auto === v ? '' : ' ' + tr("Claude redémarre en gardant la conversation."))}
          onClick={() => auto !== v && changerAuto(v)}>{l}</button>)}
      </div>}
      <span className="term-doux term-coupe">{[a.orchestrator ? tr("Orchestrateur") : a.role === 'relecteur' ? ROLES.relecteur : null, a.owner].filter(Boolean).join(' · ')}{a.last_used ? ' · ' + tr("dernier appel {0}", [ago(a.last_used)]) : ''}</span>
      <div style={{ flex: 1 }} />
      {mode === 'read' && <span className="term-lecture" title={tr("Il peut lire la map mais pas la modifier.")}>{tr("lecture seule")}</span>}
      <ModeAgent mapId={mapId} a={a} agir={agir} sombre />
      {aPart && <button className="term-bouton" title={tr("Ouvrir dans une fenêtre à part")} aria-label={tr("Ouvrir {0} dans une fenêtre à part", [a.name])} onClick={aPart}><ExternalLink size={14} /></button>}
      {fermer && <button className="term-bouton" title={tr("Fermer le terminal (l’agent continue)")} aria-label={tr("Fermer le terminal de {0}", [a.name])} onClick={fermer}><X size={14} /></button>}
    </div>
    {/* Qui est cet agent (#594) : sa clé, son outil, d'où vient la clé, son dernier appel. */}
    <div className="term-identite">
      <ClientLogo kind={a.kind ?? 'autre'} size={14} />
      <span className="term-coupe" title={a.name}>{tr("Clé « {0} »", [a.name])}</span>
      <span className="term-doux">· {clientName(a.kind ?? 'autre')}</span>
      <span className="term-doux">· {a.forge ? tr("lancé par Forge") : tr("clé créée dans IA connectées")}</span>
      <span className="term-doux">· {a.last_used ? tr("dernier appel {0}", [ago(a.last_used)]) : tr("jamais appelé")}</span>
      {!direct
        ? <span className="term-doux" title={tr("Lancé hors de Forge : POP ne voit pas ses jetons. Regardez-les dans l’app de l’IA.")}>· {tr("jetons non communiqués")}</span>
        : conso.tours > 0 && <span className="term-jetons" tabIndex={0} aria-label={tr("Jetons de la session")}
          title={(conso.sans < conso.tours ? tr("Session ({0} tour(s)) :", [conso.tours]) + '\n' + detail(conso, famille(a)) : '') + (conso.sans ? (conso.sans < conso.tours ? '\n' : '') + tr("{0} tour(s) sans jetons communiqués.", [conso.sans]) : '')}>
          · {tr("Session : {0}", [conso.sans < conso.tours ? resume(conso) : tr("jetons non communiqués")])}
        </span>}
      {app.canEdit && <span className="term-doux term-indice">{tr("Un changement de mode s’applique au prochain appel de l’IA.")}</span>}
    </div>
    {fin && finir && <div className="forge-question" role="status" aria-label={tr("Tâche #{0} finie", [fin.number])}>
      <div className="forge-question-texte">{tr("Tâche #{0} « {1} » finie.", [fin.number, fin.title])}</div>
      {app.canEdit && <div className="row" style={{ gap: 6, flexWrap: 'wrap' }}>
        <button className="btn pri" onClick={() => finir('suivante')}>{tr("Prendre la tâche suivante")}</button>
        <button className="btn" onClick={() => finir('discuter')}>{tr("Continuer à discuter")}</button>
        {direct && <button className="btn" onClick={() => finir('fermer')}>{tr("Fermer le terminal")}</button>}
      </div>}
    </div>}
    {direct ? <TerminalDirect a={a} invoke={direct} onEnvoi={setDernier} onMode={setAuto} onConso={setConso} bas={basFil} /> : <Terminal mapId={mapId} a={a} phrase={phrase} onEnvoi={setDernier} bas={basFil} />}
    {app.canEdit && <div className="term-pied">
      <Selecteur label={tr("Attribuer une tâche à {0}", [a.name])} placeholder={tr("Attribuer une tâche…")}
        options={ouvertes.map(t => ({ value: String(t.number), label: `#${t.number} ${t.title}` }))}
        onChange={v => agir(() => api.post(`/api/maps/${mapId}/agents/${a.id}/assign`, { number: Number(v) }), tr("Tâche attribuée"))} />
    </div>}
  </div>
}

/** Un agent sur la page Agents (#739, #755, variante « bulle de BD ») : son icône (logo de l'IA, état), une étiquette sous
 * la tête qui dit ce qu'il fait (icône qui tourne pendant le travail) et, au-dessus de la tête, une bulle avec sa dernière
 * phrase (8 s), sa question ou sa demande d'autorisation (jusqu'à la réponse). Un clic sur l'icône ouvre toute la
 * discussion sous la rangée ; fermée, elle reste montée : la conversation en direct continue d'être lue. */
function PosteAgent({ mapId, a, phrase, cible, ouvertes, agir, fermer, aPart, direct, fin, finir, ouvert, basculer, glisse, glisser, deposer, decaler }: {
  glisse?: boolean; glisser?: (v: boolean) => void; deposer?: () => void; decaler?: (pas: number) => void; mapId: number; a: any; phrase?: string; cible?: boolean; ouvertes: any[]; agir: (f: () => Promise<any>, ok: string) => void; fermer: () => void; aPart: () => void; direct?: Invoke
  fin?: { number: number; title: string }; finir: (choix: 'suivante' | 'discuter' | 'fermer') => void; ouvert: boolean; basculer: (v: boolean) => void }) {
  const app = useApp()
  const mode = modeAgent(a.scope)
  const { enAttente, toutes, peut } = useQuestionsIA(mapId)
  const questions = enAttente.filter(q => q.agent_id === a.id)
  const [dernier, setDernier] = useState('')
  const [auto, setAuto] = useState<boolean | undefined>(undefined)
  const [conso, setConso] = useState<Conso>(CONSO_VIDE)
  const [etat, setEtat] = useState<EtatDirect>({ attend: false, autorisation: false, vivant: true })
  // Agent connecté par MCP (#755) : ce qu'il fait d'après son dernier appel, et sa dernière réponse.
  const [activiteMcp, setActiviteMcp] = useState('')
  const [phraseMcp, setPhraseMcp] = useState<{ cle: string; texte: string } | null>(null)
  const tiroir = useRef<HTMLDivElement>(null)
  // Clic sur l'agent (#757) : le curseur va dans sa barre d'écriture, comme si on avait cliqué dessus.
  const ecrire = () => requestAnimationFrame(() => (tiroir.current?.querySelector('.term-invite input') as HTMLInputElement | null)?.focus())
  const clicDiscussion = (e: React.MouseEvent) => {
    const t = e.target as HTMLElement
    if (t.closest('button, a, input, select, textarea, label, [role="listbox"], [role="option"], .forge-question') || String(window.getSelection() ?? '')) return
    ecrire()
  }
  const demandes = direct ? etat.demandes ?? [] : []
  const appel = questions.length > 0 || demandes.length > 0
  // Sa dernière phrase reste 8 secondes au-dessus de sa tête ; elle reste dans la discussion.
  const derniere = direct ? etat.phrase : phraseMcp
  // Questions répondues (#891) : repliées en une ligne « Vous avez répondu : … » en bas du fil, jusqu'à ce que l'agent
  // reprenne la parole (sa réponse suit alors dans la conversation). Seulement celles vues en attente sur cette page.
  const vues = useRef(new Set<number>())
  questions.forEach(q => vues.current.add(q.id))
  const repondues = toutes.filter(q => q.agent_id === a.id && q.answer && vues.current.has(q.id))
  const [repliees, setRepliees] = useState<Record<number, string>>({})
  const clePhrase = derniere?.cle ?? ''
  useEffect(() => {
    setRepliees(r => repondues.some(q => !(q.id in r)) ? { ...r, ...Object.fromEntries(repondues.filter(q => !(q.id in r)).map(q => [q.id, clePhrase])) } : r)
  }, [repondues.map(q => q.id).join(',')])
  const lignesRepondues = repondues.filter(q => (repliees[q.id] ?? clePhrase) === clePhrase)
  // Ouverte, la discussion montre les questions en bas de son fil, là où on lit ; fermée, dans la bulle au-dessus de la tête.
  const questionsBulle = ouvert ? [] : questions
  const cleFil = ouvert ? [...lignesRepondues, ...questions].map(q => q.id + (q.answer ? 'r' : '')).join(',') : ''
  useEffect(() => {
    if (!cleFil) return
    requestAnimationFrame(() => { const c = tiroir.current?.querySelector('.term-corps'); if (c) c.scrollTop = c.scrollHeight })
  }, [cleFil])
  const [montree, setMontree] = useState('')
  useEffect(() => {
    if (!derniere) return
    const cle = derniere.cle
    setMontree(cle)
    const t = setTimeout(() => setMontree(m => m === cle ? '' : m), 8000)
    return () => clearTimeout(t)
  }, [derniere?.cle])
  // Ouverte, la discussion vient à l'écran (elle s'ouvre sous la rangée d'agents) et descend à son dernier message.
  useEffect(() => {
    if (!ouvert) return
    requestAnimationFrame(() => {
      const c = tiroir.current?.querySelector('.term-corps'); if (c) c.scrollTop = c.scrollHeight
      tiroir.current?.scrollIntoView({ block: 'nearest', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })
    })
  }, [ouvert])
  const changerAuto = async (v: boolean) => {
    if (!direct) return
    try { await direct('direct_mode', { agent: a.id, auto: v }); garderModeAuto(v); setAuto(v) }
    catch (er: any) { app.toast(/not allowed|not found|unknown/i.test(String(er?.message ?? er)) ? tr("Mettez Forge à jour (Réglages → Vérifier les mises à jour) pour choisir le mode auto.") : String(er?.message ?? er), true) }
  }
  const autoriser = async (id: string, decision: string) => {
    try { await direct?.('direct_autoriser', { agent: a.id, id, decision }) }
    catch (er: any) { app.toast(/not allowed|not found|unknown/i.test(String(er?.message ?? er)) ? tr("Mettez Forge à jour (Réglages → Vérifier les mises à jour) pour répondre aux demandes de Claude.") : String(er?.message ?? er), true) }
  }
  const transmettre = (q: { id: number; question: string }, rep: string) => {
    const texte = tr("Réponse à ta question n° {0} (« {1} ») : {2}", [q.id, q.question, rep])
    const envoi = direct ? direct('direct_ecrire', { agent: a.id, texte }) : api.post(`/api/maps/${mapId}/agents/${a.id}/messages`, { body: texte })
    Promise.resolve(envoi).catch(() => {})
    setDernier('')
  }
  const nom = nomAffiche(a)
  const basFil = cleFil ? <>
    {lignesRepondues.map(q => <QuestionRepondue key={q.id} q={q} />)}
    {questions.map(q => <CarteQuestion key={q.id} mapId={mapId} q={q} peut={peut} suggestion={dernier} apres={rep => transmettre(q, rep)} fil />)}
  </> : null
  // Renommer l'agent (#796) : champ en place, Entrée garde, Échap annule.
  const [renomme, setRenomme] = useState<string | null>(null)
  const renommer = () => {
    const n = (renomme ?? '').trim()
    setRenomme(null)
    if (!n || n === nom) return
    agir(() => api.post(`/api/tokens/${a.id}/name`, { name: n }), tr("Agent renommé : {0}", [n]))
  }
  const point = mode === 'off' ? 'var(--red)' : direct ? (etat.vivant ? 'var(--tg)' : 'var(--text3)') : actif(a.last_used) ? 'var(--tg)' : 'var(--text3)'
  const travaille = !appel && (direct ? etat.vivant && etat.attend : !!activiteMcp)
  const activite = appel ? (questions.length ? tr("vous pose une question") : tr("attend votre autorisation"))
    : direct && !etat.vivant ? tr("arrêté")
    : travaille ? (direct ? etat.activite ?? tr("réfléchit…") : activiteMcp)
    : a.task && a.task.status !== 'done' ? tr("#{0} {1}", [a.task.number, a.task.title])
    : phrase ? txPhrase(phrase)
    : mode === 'off' ? tr("coupé")
    : tr("en attente d’une consigne")
  const bulleBd = questionsBulle.length || demandes.length || fin ? <div className="bd" role="alert" aria-label={tr("{0} vous attend", [nom])}>
      {questionsBulle.map(q => <CarteQuestion key={q.id} mapId={mapId} q={q} peut={peut} suggestion={dernier} apres={rep => transmettre(q, rep)} />)}
      {demandes.map(d => <div key={d.id} className="bd-demande">
        <b>{tr("Claude demande à utiliser {0}", [d.outil])}</b>
        <div className="bd-commande">{d.commande}</div>
        {app.canEdit ? <div className="row" style={{ gap: 6, flexWrap: 'wrap' }}>
          <button className="btn pri" onClick={() => autoriser(d.id, 'oui')}>{tr("Autoriser")}</button>
          <button className="btn" onClick={() => autoriser(d.id, 'toujours')} title={tr("Ne plus demander pour {0} tant que ce terminal reste ouvert", [d.outil])}>{tr("Toujours pour {0}", [d.outil])}</button>
          <button className="btn" onClick={() => autoriser(d.id, 'non')}>{tr("Refuser")}</button>
        </div> : <div className="muted small">{tr("En attente d’un membre qui peut modifier la map.")}</div>}
      </div>)}
      {!appel && fin && <div className="stack" style={{ gap: 8 }} aria-label={tr("Tâche #{0} finie", [fin.number])}>
        <b>{tr("Tâche #{0} « {1} » finie.", [fin.number, fin.title])}</b>
        {app.canEdit && <div className="row" style={{ gap: 6, flexWrap: 'wrap' }}>
          <button className="btn pri" onClick={() => finir('suivante')}>{tr("Prendre la tâche suivante")}</button>
          <button className="btn" onClick={() => finir('discuter')}>{tr("Continuer à discuter")}</button>
          {direct && <button className="btn" onClick={() => finir('fermer')}>{tr("Arrêter l’agent")}</button>}
        </div>}
      </div>}
    </div>
    : derniere && montree === derniere.cle ? <button className="bd bd-phrase" onClick={() => basculer(true)} title={tr("Voir toute la discussion")}>{derniere.texte}</button>
    : travaille ? <div className="bd bd-mini" aria-hidden="true">…</div>
    : null
  return <div id={`agent-${a.id}`} className={'poste' + (ouvert ? ' ouvert' : '') + (appel ? ' appel' : '') + (cible ? ' forge-cible' : '') + (glisse ? ' glisse' : '')}
    onDragOver={e => { if (glisser) e.preventDefault() }} onDrop={e => { e.preventDefault(); deposer?.() }}>
    <div className="perso">
      <div className="bd-zone" aria-live="polite">{bulleBd}</div>
      <button className="poste-icone" aria-expanded={ouvert} aria-controls={`discussion-${a.id}`} onClick={() => { basculer(!ouvert); if (!ouvert) ecrire() }}
        draggable={!!glisser} onDragStart={e => { e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', String(a.id)); glisser?.(true) }} onDragEnd={() => glisser?.(false)}
        onKeyDown={e => { if (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) { e.preventDefault(); decaler?.(e.key === 'ArrowLeft' ? -1 : 1); requestAnimationFrame(() => (document.querySelector(`#agent-${a.id} .poste-icone`) as HTMLElement | null)?.focus()) } }}
        title={tr("Glissez pour ranger les agents (ou Alt+← / Alt+→)")}
        aria-label={tr("{0} : {1}. Ouvrir ou fermer sa discussion.", [nom, activite])}>
        <span className="poste-avatar">
          <ClientLogo kind={a.kind ?? 'autre'} size={30} />
          <span className="poste-point" style={{ background: point }} aria-hidden="true" />
          {appel && <span className="poste-badge" aria-hidden="true">?</span>}
        </span>
        <b className="poste-nom" title={a.name}>{nom}</b>
      </button>
      <span className="poste-etiquette" title={activite}>{travaille && <Loader2 size={13} className="spin" aria-hidden="true" />}<span>{activite}</span></span>
    </div>
    <div id={`discussion-${a.id}`} ref={tiroir} className="bulle tiroir" hidden={!ouvert} role="region" aria-label={tr("Discussion avec {0}", [nom])} onClick={clicDiscussion}>
      <div className="bulle-haut">
        <span className="bulle-titre">{renomme !== null ? <input className="field" autoFocus value={renomme} maxLength={60} style={{ height: 28, width: 180 }} aria-label={tr("Nouveau nom de {0}", [nom])}
          onChange={e => setRenomme(e.target.value)} onBlur={renommer} onKeyDown={e => { if (e.key === 'Enter') renommer(); if (e.key === 'Escape') setRenomme(null) }} />
          : <b style={{ fontWeight: 600, color: 'var(--text)' }}>{nom}</b>}
        {app.canEdit && renomme === null && <button className="term-bouton" title={tr("Renommer l’agent")} aria-label={tr("Renommer {0}", [nom])} onClick={() => setRenomme(nom)}><Pencil size={13} /></button>} · {a.forge ? tr("POP Roblox") : tr("hors de Forge")}{a.orchestrator ? ' · ' + tr("Orchestrateur") : a.role === 'relecteur' ? ' · ' + ROLES.relecteur : ''}</span>
        <div style={{ flex: 1 }} />
        {direct && auto !== undefined && <div className="term-modes" role="group" aria-label={tr("Autorisations de {0}", [a.name])}>
          {([[false, tr("Demander")], [true, tr("Mode auto")]] as const).map(([v, l]) => <button key={l} className={auto === v ? 'on' : ''} aria-pressed={auto === v} disabled={!app.canEdit}
            title={tr(v ? PHRASE_MODE_AUTO : PHRASE_DEMANDER) + (auto === v ? '' : ' ' + tr("Claude redémarre en gardant la conversation."))}
            onClick={() => auto !== v && changerAuto(v)}>{l}</button>)}
        </div>}
        <ModeAgent mapId={mapId} a={a} agir={agir} />
        <button className="term-bouton" title={tr("Voir le terminal complet dans une fenêtre à part")} aria-label={tr("Ouvrir le terminal de {0} dans une fenêtre à part", [a.name])} onClick={aPart}><ExternalLink size={14} /></button>
        <button className="term-bouton" title={direct ? tr("Arrêter l’agent") : tr("Retirer de la page (l’agent continue)")} aria-label={direct ? tr("Arrêter {0}", [a.name]) : tr("Retirer {0} de la page", [a.name])} onClick={fermer}><LogOut size={14} /></button>
        <button className="term-bouton" title={tr("Fermer la discussion")} aria-label={tr("Fermer la discussion avec {0}", [a.name])} onClick={() => basculer(false)}><X size={14} /></button>
      </div>
      {direct ? <TerminalDirect a={a} invoke={direct} onEnvoi={setDernier} onMode={setAuto} onConso={setConso} onEtat={setEtat} conversation bas={basFil} />
        : <Terminal mapId={mapId} a={a} phrase={phrase} onEnvoi={setDernier} onActivite={setActiviteMcp} onPhrase={setPhraseMcp} conversation bas={basFil} />}
      <div className="bulle-pied">
        {app.canEdit && <Selecteur label={tr("Attribuer une tâche à {0}", [a.name])} placeholder={tr("Attribuer une tâche…")}
          options={ouvertes.map(t => ({ value: String(t.number), label: `#${t.number} ${t.title}` }))}
          onChange={v => agir(() => api.post(`/api/maps/${mapId}/agents/${a.id}/assign`, { number: Number(v) }), tr("Tâche attribuée"))} />}
        <span className="muted small" title={direct && conso.sans < conso.tours ? detail(conso, famille(a)) : undefined}>
          {!direct || !conso.tours ? (direct ? '' : tr("jetons non communiqués")) : tr("Session : {0}", [conso.sans < conso.tours ? resume(conso) : tr("jetons non communiqués")])}
        </span>
      </div>
    </div>
  </div>
}

/** Mini-terminal d'un agent (#432), au style de Claude Code : sa tâche, ses appels d'outils (⏺ outil, ⎿ détail) et
 * la discussion (#381), en direct ; l'invite « › » écrit à l'agent, qui lit avec read_messages et répond avec
 * send_message. */
export function Terminal({ mapId, a, phrase, onEnvoi, conversation, onActivite, onPhrase, bas }: { mapId: number; a: any; phrase?: string; onEnvoi?: (t: string) => void; conversation?: boolean
  /** En bas du fil (#891) : les questions de l'agent, là où on lit. */
  bas?: React.ReactNode
  /** Page Agents (#755) : ce que fait l'agent, et sa dernière phrase (pour la bulle au-dessus de sa tête). */
  onActivite?: (t: string) => void; onPhrase?: (p: { cle: string; texte: string } | null) => void }) {
  const app = useApp()
  const { data: appels, reload: relireAppels } = useLoad<any[]>(`/api/maps/${mapId}/agents/activity?agent=${a.id}`, [mapId, a.id])
  const { data: msgs, reload: relireMsgs } = useLoad<any[]>(`/api/maps/${mapId}/agents/${a.id}/messages`, [mapId, a.id])
  useEffect(() => app.subscribe(m => { if (m?.t === 'agent') relireAppels() }), [mapId, a.id])
  useLive(['messages'], relireMsgs)
  const [texte, setTexte] = useState('')
  const corps = useRef<HTMLDivElement>(null)
  // Une seule chronologie, du plus ancien au plus récent : appels et messages.
  const lignes: { at: string; k: string; appel?: any; msg?: any }[] = [
    // L'activité arrive du plus récent au plus ancien : on la remet dans l'ordre d'un terminal.
    ...(conversation ? [] : (appels ?? []).slice(0, 30).reverse().map(c => ({ at: c.at, k: 'c' + c.id, appel: c }))),
    ...(msgs ?? []).slice(-30).map(m => ({ at: m.at, k: 'm' + m.id, msg: m })),
  ].map((l, i) => ({ ...l, i })).sort((x, y) => String(x.at).localeCompare(String(y.at)) || x.i - y.i)
  useEffect(() => { const c = corps.current; if (c) c.scrollTop = c.scrollHeight }, [lignes.length])
  // Agent connecté par MCP (#755) : il travaille si son dernier appel date de moins d'une minute et suit sa dernière réponse.
  const [, setTic] = useState(0)
  useEffect(() => { if (!conversation) return; const t = setInterval(() => setTic(x => x + 1), 10000); return () => clearInterval(t) }, [conversation])
  const ia = [...(msgs ?? [])].reverse().find(m => m.from === 'ia')
  const dernierAppel = appels?.[0]
  const travaille = !!conversation && !!dernierAppel && Date.now() - new Date(String(dernierAppel.at).replace(' ', 'T') + 'Z').getTime() < 60000
    && (!ia || String(dernierAppel.at) >= String(ia.at))
  const activite = travaille ? phraseOutil(String(dernierAppel.tool ?? '')) : ''
  useEffect(() => { onActivite?.(activite) }, [activite])
  useEffect(() => { onPhrase?.(ia ? { cle: 'm' + ia.id, texte: ia.body } : null) }, [ia?.id])
  const envoyer = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!texte.trim()) return
    try { await api.post(`/api/maps/${mapId}/agents/${a.id}/messages`, { body: texte }); onEnvoi?.(texte.trim()); setTexte(''); relireMsgs() } catch (er: any) { app.toast(er.message, true) }
  }
  const ligneMoi = (m: any) => conversation
    ? <div key={'m' + m.id} className="term-l term-moi">{m.body}<span className="term-heure" title={ago(m.at)}>{m.team ? tr("à toute l’équipe") + ' · ' : ''}{heure(m.at)}
        <span className={'term-lu' + (m.read ? ' on' : '')} aria-label={m.read ? tr("lu") : tr("pas encore lu")} title={m.read ? tr("lu") : tr("pas encore lu")}>{m.read ? '✓✓' : '✓'}</span></span></div>
    : <div key={'m' + m.id} className="term-l term-moi">› {m.body}<span className="term-doux"> · {m.team ? tr("à toute l’équipe") + ' · ' : ''}{m.read ? tr("lu") : tr("pas encore lu")}</span></div>
  return <>
    <div className="term-corps" ref={corps} role="log" aria-label={conversation ? tr("Conversation avec {0}", [a.name]) : tr("Terminal de {0}", [a.name])}>
      {!conversation && <><div className="term-l"><span className="term-etoile">✻</span> {a.task
        ? <>{tr("Tâche #{0}", [a.task.number])} · {a.task.title}{a.task.step ? <span className="term-doux"> · {ETAPES[a.task.step] ?? a.task.step}</span> : null}</>
        : <span className="term-doux">{tr("Pas de tâche réservée")}</span>}</div>
      {a.attribuees?.length > 0 && <div className="term-l term-doux">  {tr("Attribuée(s), pas encore prise(s) : {0}", [a.attribuees.map((x: any) => `#${x.number} ${x.title}`).join(', ')])}</div>}
      {phrase && <div className="term-l term-doux">  {txPhrase(phrase)}</div>}</>}
      {appels && msgs && lignes.length === 0 && <div className="term-l term-doux">{conversation ? tr("Aucun message pour l’instant. Écrivez-lui ci-dessous.") : tr("Aucune activité pour l’instant. Écrivez-lui ci-dessous.")}</div>}
      {lignes.map(l => l.appel
        ? <div key={l.k} className="term-l">
            <span className={l.appel.ok ? 'term-ok' : 'term-ko'} aria-label={l.appel.ok ? tr("réussi") : tr("en erreur")}>⏺</span> <b>{l.appel.tool}</b>{l.appel.task ? <span className="term-doux"> #{l.appel.task}</span> : null}<span className="term-doux"> · {ago(l.appel.at)}</span>
            {l.appel.detail && <div className="term-l term-doux">  ⎿  {l.appel.detail}</div>}
          </div>
        : l.msg.from === 'ia'
          ? conversation
            ? <div key={l.k} className="term-l term-ia"><TexteRiche texte={l.msg.body} /><span className="term-heure" title={ago(l.msg.at)}>{heure(l.msg.at)}</span></div>
            : <div key={l.k} className="term-l"><span className="term-ia">⏺</span> {l.msg.body}<span className="term-doux"> · {ago(l.msg.at)}</span></div>
          : ligneMoi(l.msg))}
      {travaille && <AuTravail texte={activite} />}
      {bas}
    </div>
    <form className="term-invite" onSubmit={envoyer}>
      {!conversation && <span aria-hidden="true">›</span>}
      <input value={texte} maxLength={4000} onChange={e => setTexte(e.target.value)} placeholder={tr("Écrire à {0}…", [a.name])} aria-label={tr("Message à {0}", [a.name])} disabled={!app.canEdit} />
    </form>
  </>
}

/** Heure d'un message (#888), « 14:05 », à partir de la date UTC du serveur. */
const heure = (at: string | number) => { const d = typeof at === 'number' ? new Date(at) : new Date(String(at).replace(' ', 'T') + (/([zZ]|[+-]\d\d:?\d\d)$/.test(String(at)) ? '' : 'Z')); return isNaN(d.getTime()) ? '' : d.toLocaleTimeString(LOCALE, { hour: '2-digit', minute: '2-digit' }) }
/** Heure d'une ligne d'un agent en direct (#901) : Forge la date à l'arrivée (`pop_at`, ms) ; sans date, rien. */
const heureDirecte = (v: any) => typeof v?.pop_at === 'number' ? <span className="term-heure" title={ago(new Date(v.pop_at).toISOString().slice(0, 19).replace('T', ' '))}>{heure(v.pop_at)}</span> : null

/** Message de Claude Code quand il n'est connecté à aucun compte Claude (#483). */
const PAS_CONNECTE = /not logged in|please run \/login|invalid api key|authentication/i

/** Ce que fait un agent, d'après l'outil qu'il appelle (#755) : une phrase courte pour sa bulle et son icône. */
const PHRASES_OUTILS: Record<string, string> = {
  get_task: tr("lit sa tâche"), list_tasks: tr("regarde les tâches"), next_task: tr("choisit une tâche"), claim_task: tr("prend une tâche"),
  set_task_status: tr("met à jour sa tâche"), save_progress: tr("note sa progression"), comment_task: tr("commente une tâche"),
  create_task: tr("crée une tâche"), plan_tasks: tr("découpe le travail en tâches"), assign_task: tr("attribue une tâche"),
  place_mesh: tr("place des objets dans UEFN"), place_device: tr("place un appareil dans UEFN"), place_configured_device: tr("place un appareil dans UEFN"),
  scatter_props: tr("dispose des décors dans UEFN"), blockout: tr("monte le blockout dans UEFN"), update_actors: tr("modifie des acteurs dans UEFN"),
  duplicate_actors: tr("duplique des acteurs dans UEFN"), delete_actors: tr("demande à supprimer des acteurs"), list_actors: tr("regarde le niveau UEFN"),
  get_actor: tr("regarde un acteur dans UEFN"), check_level: tr("vérifie le niveau"), save_level: tr("enregistre le niveau"), import_asset: tr("importe un fichier dans UEFN"),
  capture_island: tr("prend une capture de l’île"), uefn_status: tr("vérifie UEFN"), write_verse_file: tr("écrit du code Verse"),
  read_verse_file: tr("lit du code Verse"), list_verse_files: tr("regarde les fichiers Verse"), compile_verse: tr("compile le code Verse"),
  lore_checkin: tr("enregistre son travail dans Lore"), ask_user: tr("vous pose une question"), read_messages: tr("lit vos messages"),
  send_message: tr("vous écrit"), get_skill: tr("lit une compétence"), list_skills: tr("regarde les compétences"), read_page: tr("lit la documentation"),
  write_page: tr("écrit la documentation"), search_devices: tr("cherche un appareil"), search_library: tr("cherche dans la bibliothèque"),
  Bash: tr("lance une commande"), shell: tr("lance une commande"), exec_command: tr("lance une commande"), Read: tr("lit un fichier"),
  Edit: tr("modifie un fichier"), MultiEdit: tr("modifie un fichier"), apply_patch: tr("modifie un fichier"), Write: tr("écrit un fichier"),
  Grep: tr("cherche dans les fichiers"), Glob: tr("cherche des fichiers"), WebFetch: tr("lit une page web"), WebSearch: tr("cherche sur le web"),
  TodoWrite: tr("organise son travail"), Task: tr("confie une partie à un sous-agent"), Agent: tr("confie une partie à un sous-agent"),
}
export const phraseOutil = (outil: string) => { const n = outil.startsWith('mcp__') ? outil.split('__').pop() ?? outil : outil; return PHRASES_OUTILS[n] ?? tr("utilise {0}", [n]) }

/** Où en est la conversation d'un agent en direct (#755) : sa dernière phrase, ce qu'il fait depuis votre dernier message. */
function etatConversation(lignes: string[]) {
  let moi = -1, texte = '', iTexte = -1, outil = '', iOutil = -1
  lignes.forEach((l, i) => {
    if (!l.startsWith('{')) return
    let v: any
    try { v = JSON.parse(l) } catch { return }
    if (v.type === 'moi') moi = i
    else if (v.type === 'assistant') for (const c of v.message?.content ?? []) {
      if (c.type === 'text' && c.text?.trim() && !PAS_CONNECTE.test(c.text)) { texte = c.text.trim(); iTexte = i }
      else if (c.type === 'tool_use') { outil = String(c.name ?? ''); iOutil = i }
    }
  })
  return { texte, iTexte, activite: outil && iOutil > moi && iOutil >= iTexte ? phraseOutil(outil) : '' }
}

/** Messages modifiés : la ligne `remplace` (Forge) efface du fil le message modifié et tout ce qui l'a suivi. Rend les
 * lignes cachées et, pour chaque message de l'humain encore visible, son rang depuis la fin (0 = le dernier). */
export function messagesVisibles(lignes: string[]): { cache: Set<number>; depuisFin: Map<number, number> } {
  const cache = new Set<number>()
  let moi: number[] = []
  lignes.forEach((l, i) => {
    if (l.includes('"type":"moi"')) moi.push(i)
    else if (l.includes('"type":"remplace"')) {
      let k = 0
      try { k = Number(JSON.parse(l).depuis_fin) || 0 } catch { /* ligne brute */ }
      if (k < moi.length) {
        const debut = moi[moi.length - 1 - k]
        for (let j = debut; j < i; j++) cache.add(j)
        moi = moi.slice(0, moi.length - 1 - k)
      }
    }
  })
  return { cache, depuisFin: new Map(moi.map((i, p) => [i, moi.length - 1 - p])) }
}

/** L'agent travaille (#755) : une bulle « en train d'écrire » (trois points, #888) et ce qu'il fait. */
const AuTravail = ({ texte }: { texte: string }) => <div className="bulle-travail" role="status"><span className="bulle-points" aria-hidden="true"><i /><i /><i /></span><span>{texte}</span></div>

/** Ce qu'un outil va faire, en une ligne : la commande, le fichier, sinon ses paramètres. */
function resumeOutil(input: any): string {
  const t = input?.command ?? input?.file_path ?? input?.path ?? input?.url ?? input?.pattern ?? JSON.stringify(input ?? {})
  const s = String(t)
  return s.length > 240 ? s.slice(0, 240) + '…' : s
}

/** Réponses déjà données aux demandes d'autorisation (#613) : request_id → décision ; une demande annulée vaut « annulee ». */
function reponsesDonnees(lignes: string[]): Map<string, string> {
  const m = new Map<string, string>()
  for (const l of lignes) {
    if (!l.includes('"autorisation"') && !l.includes('"control_cancel_request"')) continue
    try { const v = JSON.parse(l); if (v.type === 'autorisation') m.set(v.request_id, v.decision); else if (v.type === 'control_cancel_request') m.set(v.request_id, 'annulee') } catch { /* ligne brute */ }
  }
  return m
}

/** Mémoire bornée du terminal en direct (#809) : 1500 lignes et 4 millions de caractères au plus, les plus récentes. */
const MAX_LIGNES_DIRECT = 1500
const MAX_CARACTERES_DIRECT = 4_000_000
/** Au-delà, une ligne est compactée : ses longs textes (résultats d'outils, journaux d'UEFN) sont coupés. */
const LIGNE_LONGUE = 20_000
const TEXTE_GARDE = 2000

export function borner(l: string[]): string[] {
  let n = 0, debut = l.length
  while (debut > 0 && l.length - debut < MAX_LIGNES_DIRECT && n + l[debut - 1].length <= MAX_CARACTERES_DIRECT) n += l[--debut].length
  return debut ? l.slice(debut) : l
}

const couper = (t: string) => t.length > TEXTE_GARDE ? t.slice(0, TEXTE_GARDE) + ' ' + tr("… (coupé : {0} caractères)", [t.length - TEXTE_GARDE]) : t

/** Ligne géante du flux (#809), par exemple le résultat d'un outil de plusieurs centaines de Ko : on garde sa forme
 * (type, identifiants, jetons…) et on coupe ses longs textes. Les vignettes d'images (60 Ko au plus, Forge) restent. */
export function compacter(l: string): string {
  if (l.length <= LIGNE_LONGUE) return l
  let v: any
  try { v = JSON.parse(l) } catch { return couper(l) }
  const reduire = (x: any, cle = ''): any => typeof x === 'string' ? (cle === 'vignettes' ? x : couper(x))
    : Array.isArray(x) ? x.slice(0, 50).map(y => reduire(y, cle))
    : x && typeof x === 'object' ? Object.fromEntries(Object.entries(x).map(([k, y]) => [k, reduire(y, k)])) : x
  const r = JSON.stringify(reduire(v))
  return r.length <= 1_000_000 ? r : couper(l)
}

/** Une ligne du flux JSON de Claude Code, en ligne de terminal (#466). Une demande d'autorisation sans réponse (#613)
 * porte ses boutons. */
function ligneDirecte(l: string, i: number, rep: Map<string, string>, repondre?: (id: string, decision: string) => void, nom = 'Claude', conv = false): React.ReactNode {
  let v: any
  try { v = JSON.parse(l) } catch { return conv ? null : <div key={i} className="term-l term-doux">{l}</div> }
  // Bulle de la page Agents (#739) : la conversation seule, sans les outils ni leurs résultats.
  if (conv && (v.type === 'user' || v.type === 'autorisation' || v.type === 'system' || (v.type === 'mode' && !v.refus) || (v.type === 'result' && !v.is_error))) return null
  if (conv && v.type === 'result') return <div key={i} className="term-l term-ko">{tr("✗ erreur")}</div>
  // Un message de l'IA qui n'a que des outils ne laisse pas de ligne vide (#755).
  if (conv && v.type === 'assistant' && !(v.message?.content ?? []).some((c: any) => c.type === 'text' && c.text?.trim())) return null
  if (conv && v.type === 'assistant') return <Fragment key={i}>{(v.message?.content ?? []).filter((c: any) => c.type === 'text' && c.text?.trim()).map((c: any, j: number, tous: any[]) =>
    <div key={j} className={'term-l term-ia' + (PAS_CONNECTE.test(c.text) ? ' term-ko' : '')}>{PAS_CONNECTE.test(c.text) ? tr("{0} n’est pas encore connecté à Forge.", [nom]) : <TexteRiche texte={c.text} />}{j === tous.length - 1 && heureDirecte(v)}</div>)}</Fragment>
  const court = (x: any, n = 160) => { const t = typeof x === 'string' ? x : JSON.stringify(x); return t.length > n ? t.slice(0, n) + '…' : t }
  switch (v.type) {
    case 'moi': return <div key={i} className="term-l term-moi">{conv ? '' : '› '}{v.text}{conv && heureDirecte(v)}
      {v.images > 0 && <div className="term-vignettes">{(v.vignettes ?? []).map((src: string, j: number) => <img key={j} src={src} alt={tr("Image jointe {0}", [j + 1])} />)}
        <span className="term-doux">{v.images === 1 ? tr("1 image jointe") : tr("{0} images jointes", [v.images])}</span></div>}</div>
    case 'erreur': return <div key={i} className="term-l term-ko">{v.text}</div>
    case 'fin': return <div key={i} className="term-l term-doux"><span className="term-etoile">✻</span> {tr("{0} s’est arrêté.", [nom])}</div>
    case 'interrompu': return <div key={i} className="term-l term-doux"><span className="term-etoile">■</span> {tr("Interrompu.")}</div>
    case 'remplace': return null
    case 'system': return v.subtype === 'init' ? <div key={i} className="term-l term-doux"><span className="term-etoile">✻</span> {tr("{0} prêt", [nom])}{v.model ? ` · ${v.model}` : ''}{v.permissionMode === 'auto' ? ' · ' + tr("mode auto") : ''}</div> : null
    // Mode d'autorisation changé, ou mode auto refusé par Claude Code (#663).
    case 'mode': return v.refus
      ? <div key={i} className="term-l term-ko" role="alert">{tr("Claude Code n’a pas accepté le mode auto (version trop ancienne, ou mode indisponible pour ce compte) : il vous demande l’autorisation à chaque fois. Mettez Claude Code à jour pour réessayer.")}</div>
      : <div key={i} className="term-l term-doux"><span className="term-etoile">✻</span> {v.auto ? tr("Mode auto : {0}", [tr(PHRASE_MODE_AUTO)]) : tr("Demander à chaque fois : {0}", [tr(PHRASE_DEMANDER)])}</div>
    case 'assistant': return <div key={i}>{(v.message?.content ?? []).map((c: any, j: number) => c.type === 'text'
      ? <div key={j} className={'term-l' + (PAS_CONNECTE.test(c.text) ? ' term-ko' : '')}><span className="term-ia">⏺</span> {PAS_CONNECTE.test(c.text) ? tr("{0} n’est pas encore connecté à Forge.", [nom]) : c.text}</div>
      : c.type === 'tool_use' ? <div key={j} className="term-l"><span className="term-ok">⏺</span> <b>{String(c.name).replace(/^mcp__pop__/, '')}</b><span className="term-doux">({court(c.input, 100)})</span></div> : null)}</div>
    case 'user': return <div key={i}>{(Array.isArray(v.message?.content) ? v.message.content : []).filter((c: any) => c.type === 'tool_result').map((c: any, j: number) =>
      <div key={j} className={'term-l ' + (c.is_error ? 'term-ko' : 'term-doux')}>  ⎿  {court(Array.isArray(c.content) ? c.content.map((x: any) => x.text ?? '').join(' ') : c.content)}</div>)}</div>
    case 'result': {
      const refus: string[] = [...new Set<string>((v.permission_denials ?? []).map((d: any) => String(d.tool_name)))]
      return <div key={i}>
        {refus.length > 0 && <div className="term-l term-ko">  {tr("Refusé : {0}", [refus.join(', ')])}</div>}
        {(() => {
          // Jetons du tour (#724) : format court, détail exact au survol ; rien d'estimé si l'outil ne les donne pas.
          const j = jetonsDe(v)
          return <div className="term-l term-doux" tabIndex={0} title={j ? detail(j, nom) : tr("{0} ne communique pas ses jetons à Forge.", [nom])}>
            {'  '}{v.is_error ? tr("✗ erreur") : '✓'}{v.duration_ms ? ` · ${(v.duration_ms / 1000).toLocaleString(LOCALE, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} s` : ''}
            {' · '}{j ? resume(j) : tr("jetons non communiqués")}
          </div>
        })()}
      </div>
    }
    case 'control_request': {
      if (v.request?.subtype !== 'can_use_tool') return null
      const outil = String(v.request.tool_name ?? '').replace(/^mcp__pop__/, '')
      const d = rep.get(v.request_id)
      // Dans la bulle (#739), une demande déjà réglée disparaît : le terminal complet la garde.
      if (d === 'annulee' || (conv && d)) return null
      return <div key={i} className={'term-l term-autorisation' + (d ? ' fait' : '')} role={d ? undefined : 'alert'}>
        <div><span className="term-attention">?</span> {tr("Claude demande à utiliser {0}", [outil])}</div>
        <div className="term-doux term-commande">{resumeOutil(v.request.input)}</div>
        {!d && repondre ? <div className="term-choix-autorisation">
          <button className="term-btn pri" onClick={() => repondre(v.request_id, 'oui')}>{tr("Autoriser")}</button>
          <button className="term-btn" onClick={() => repondre(v.request_id, 'toujours')} title={tr("Ne plus demander pour {0} tant que ce terminal reste ouvert", [outil])}>{tr("Toujours pour {0}", [outil])}</button>
          <button className="term-btn" onClick={() => repondre(v.request_id, 'non')}>{tr("Refuser")}</button>
        </div> : !d ? <div className="term-doux">{tr("En attente d’un membre qui peut modifier la map.")}</div> : null}
      </div>
    }
    case 'autorisation': {
      const outil = String(v.outil ?? '').replace(/^mcp__pop__/, '')
      return <div key={i} className={'term-l ' + (v.decision === 'non' ? 'term-ko' : 'term-doux')}>  ⎿  {v.decision === 'non' ? tr("{0} refusé", [outil])
        : v.auto ? tr("{0} autorisé (toujours pour cette session)", [outil])
        : v.decision === 'toujours' ? tr("{0} autorisé, sans redemander pour cette session", [outil]) : tr("{0} autorisé", [outil])}</div>
    }
    default: return null
  }
}

/** Image collée ou glissée dans le terminal (#613) : PNG ou JPEG, 5 Mo au plus, 5 par message. */
type ImageJointe = { media_type: string; data: string; vignette: string }
const MAX_IMAGES = 5
const MAX_OCTETS = 5 * 1024 * 1024

function lireImage(f: File): Promise<ImageJointe> {
  return new Promise((ok, ko) => {
    if (f.type !== 'image/png' && f.type !== 'image/jpeg') return ko(new Error(tr("Format d’image non pris en charge : PNG ou JPEG seulement.")))
    if (f.size > MAX_OCTETS) return ko(new Error(tr("Image trop lourde : 5 Mo au plus.")))
    const r = new FileReader()
    r.onerror = () => ko(new Error(tr("Image illisible.")))
    r.onload = () => {
      const url = String(r.result)
      const data = url.slice(url.indexOf(',') + 1)
      // Vignette du fil : 160 px de large au plus, en JPEG.
      const img = new Image()
      img.onerror = () => ko(new Error(tr("Image illisible.")))
      img.onload = () => {
        const k = Math.min(1, 160 / img.width)
        const c = document.createElement('canvas')
        c.width = Math.max(1, Math.round(img.width * k)); c.height = Math.max(1, Math.round(img.height * k))
        c.getContext('2d')?.drawImage(img, 0, 0, c.width, c.height)
        ok({ media_type: f.type, data, vignette: c.toDataURL('image/jpeg', 0.7) })
      }
      img.src = url
    }
    r.readAsDataURL(f)
  })
}

/** Terminal en direct (#466) : ce qu'on écrit part tout de suite dans Claude Code (tournant dans Forge) ; sa réponse et
 * ses outils s'affichent au fil de l'eau (lecture toutes les 250 ms). Claude demande l'autorisation pour ce qui sort de
 * POP (fichiers, commandes) et l'on peut lui coller une capture (#613). */
/** Demande d'autorisation sans réponse (#613), montrée dans la bulle au-dessus de l'agent (#755). */
export type Demande = { id: string; outil: string; commande: string }
/** État d'un agent en direct, pour son icône (#739) et sa bulle (#755) : il réfléchit (et ce qu'il fait), il attend une
 * autorisation, il tourne encore, sa dernière phrase. */
export type EtatDirect = { attend: boolean; autorisation: boolean; vivant: boolean; activite?: string; phrase?: { cle: string; texte: string } | null; demandes?: Demande[] }
export function TerminalDirect({ a, invoke, onEnvoi, onMode, onConso, conversation, onEtat, bas }: { a: any; invoke: Invoke; onEnvoi?: (t: string) => void; onMode?: (auto: boolean) => void; onConso?: (c: Conso) => void
  /** En bas du fil (#891) : les questions de l'agent, là où on lit. */
  bas?: React.ReactNode
  /** Discussion de la page Agents (#739) : la conversation seule, sans les outils. */
  conversation?: boolean; onEtat?: (e: EtatDirect) => void }) {
  const app = useApp()
  const nom = famille(a)
  const [lignes, setLignes] = useState<string[]>([])
  const [vivant, setVivant] = useState(true)
  const [attend, setAttend] = useState(false)
  const [texte, setTexte] = useState('')
  const [images, setImages] = useState<ImageJointe[]>([])
  const [survol, setSurvol] = useState(false)
  // Message en cours de modification : son rang depuis la fin (0 = le dernier).
  const [edition, setEdition] = useState<number | null>(null)
  const pos = useRef(0)
  const corps = useRef<HTMLDivElement>(null)
  useEffect(() => {
    let fini = false, minuterie: ReturnType<typeof setTimeout> | undefined
    // Jetons de la session (#724), comptés au fil des lignes lues (pas sur `lignes`, tronqué à 1500).
    const suivre = suivreConso()
    let conso = CONSO_VIDE
    onConso?.(conso)
    // Une seule lecture à la fois (#809) : la suivante part 250 ms après la fin de la précédente. Avec un minuteur fixe,
    // un Forge lent (session UEFN qui démarre) empilait les appels, qui renvoyaient chacun les mêmes lignes en double.
    const lire = async () => {
      try {
        const r = await invoke('direct_lire', { agent: a.id, depuis: pos.current })
        if (fini) return
        if (!r) { setVivant(false); return }
        // Une réponse qui ne fait pas avancer la position (relue en double) est ignorée.
        const debut = typeof r.suite === 'number' ? r.suite - (r.lignes?.length ?? 0) : pos.current
        const nouvelles = (r.lignes as string[] ?? []).slice(Math.max(0, pos.current - debut))
        pos.current = Math.max(pos.current, r.suite ?? pos.current); setVivant(r.vivant)
        if (typeof r.auto === 'boolean') onMode?.(r.auto)
        if (nouvelles.length) {
          const avant = conso
          const lues = nouvelles.map(x => { const [l, c] = suivre(compacter(x), conso); conso = c; return l })
          if (conso !== avant) onConso?.(conso)
          setLignes(l => borner([...l, ...lues]))
          // Une consigne envoyée par « Prendre » (#570) arrive comme un message de l'humain : Claude réfléchit.
          for (const x of lues) {
            if (x.includes('"type":"moi"')) setAttend(true)
            else if (x.includes('"type":"result"') || x.includes('"type":"fin"') || x.includes('"type":"interrompu"')) setAttend(false)
          }
        }
      } catch { /* Forge occupé : on relit au prochain tour */ }
      if (!fini) minuterie = setTimeout(lire, 250)
    }
    lire()
    return () => { fini = true; clearTimeout(minuterie) }
  }, [a.id])
  useEffect(() => { const c = corps.current; if (c) c.scrollTop = c.scrollHeight }, [lignes.length, attend])
  // Tout ce qui se déduit des lignes est recalculé seulement quand elles changent (#809), pas à chaque rendu.
  // Claude Code non connecté (#483) : seulement si rien n'a marché depuis le dernier message d'erreur.
  const pasConnecte = useMemo(() => {
    let d = -1
    for (let i = lignes.length - 1; i >= 0; i--) if (PAS_CONNECTE.test(lignes[i])) { d = i; break }
    return d >= 0 && !lignes.slice(d + 1).some(l => l.includes('"type":"result"') && !l.includes('"is_error":true'))
  }, [lignes])
  const rep = useMemo(() => reponsesDonnees(lignes), [lignes])
  const demandes: Demande[] = useMemo(() => lignes.flatMap(l => {
    if (!l.includes('"control_request"') || !l.includes('"can_use_tool"')) return []
    try { const v = JSON.parse(l); return rep.has(v.request_id) ? [] : [{ id: String(v.request_id), outil: String(v.request.tool_name ?? '').replace(/^mcp__pop__/, ''), commande: resumeOutil(v.request.input) }] } catch { return [] }
  }), [lignes, rep])
  const enAttente = demandes.length > 0
  const conv = useMemo(() => conversation ? etatConversation(lignes) : null, [conversation, lignes])
  const activite = conv?.activite || tr("réfléchit…")
  const clePhrase = conv?.texte ? 'd' + conv.iTexte : ''
  useEffect(() => {
    onEtat?.({ attend, autorisation: enAttente, vivant, activite: attend ? activite : undefined, phrase: conv?.texte ? { cle: clePhrase, texte: conv.texte } : null, demandes })
  }, [attend, demandes.map(d => d.id).join(','), vivant, activite, clePhrase])
  const repondreRef = useRef<(id: string, decision: string) => void>(() => {})
  const peutRepondre = app.canEdit
  const visibles = useMemo(() => messagesVisibles(lignes), [lignes])
  // Avec Codex, Cursor et Gemini, seul le dernier message se modifie (leur conversation ne se rembobine pas).
  const rembobine = nom === 'Claude'
  const modifierRef = useRef<(k: number, texte: string) => void>(() => {})
  const rendu = useMemo(() => lignes.map((l, i) => {
    if (visibles.cache.has(i)) return null
    const n = ligneDirecte(l, i, rep, peutRepondre ? (id, d) => repondreRef.current(id, d) : undefined, nom, conversation)
    const k = visibles.depuisFin.get(i)
    if (k === undefined || !peutRepondre || (!rembobine && k > 0)) return n
    let t = ''
    try { t = String(JSON.parse(l).text ?? '') } catch { /* ligne brute */ }
    return <div key={i} className="term-moi-zone">{n}<button type="button" className="term-bouton term-modifier" title={tr("Modifier ce message")} aria-label={tr("Modifier ce message")} onClick={() => modifierRef.current(k, t)}><Pencil size={12} /></button></div>
  }), [lignes, visibles, rep, peutRepondre, nom, conversation, rembobine])
  const relancer = async () => { try { await invoke('direct_relancer', { agent: a.id }); setVivant(true) } catch (er: any) { app.toast(String(er?.message ?? er), true) } }
  const repondre = async (id: string, decision: string) => {
    try { await invoke('direct_autoriser', { agent: a.id, id, decision }) }
    catch (er: any) { app.toast(/not allowed|not found|unknown/i.test(String(er?.message ?? er)) ? tr("Mettez Forge à jour (Réglages → Vérifier les mises à jour) pour répondre aux demandes de Claude.") : String(er?.message ?? er), true) }
  }
  repondreRef.current = repondre
  const joindre = async (fichiers: File[]) => {
    const imgs = fichiers.filter(f => f.type.startsWith('image/'))
    if (!imgs.length) return false
    for (const f of imgs) {
      try {
        const j = await lireImage(f)
        let trop = false
        setImages(l => { if (l.length >= MAX_IMAGES) { trop = true; return l } return [...l, j] })
        if (trop) { app.toast(tr("{0} images au plus par message.", [MAX_IMAGES]), true); break }
      } catch (er: any) { app.toast(er.message, true) }
    }
    return true
  }
  modifierRef.current = (k, t) => { setEdition(k); setTexte(t); setImages([]); requestAnimationFrame(() => (document.querySelector(`#direct-saisie-${a.id}`) as HTMLInputElement | null)?.focus()) }
  const interrompre = async () => {
    try { await invoke('direct_interrompre', { agent: a.id }); setAttend(false) }
    catch (er: any) { app.toast(/not allowed|not found|unknown/i.test(String(er?.message ?? er)) ? tr("Mettez POP Roblox à jour pour interrompre un agent.") : String(er?.message ?? er), true) }
  }
  const envoyer = async (e: React.FormEvent) => {
    e.preventDefault()
    const t = texte.trim()
    if (!t && !images.length) return
    if (edition !== null) {
      try { await invoke('direct_modifier', { agent: a.id, depuisFin: edition, texte: t }); onEnvoi?.(t); setTexte(''); setEdition(null); setAttend(true) }
      catch (er: any) { app.toast(String(er?.message ?? er), true) }
      return
    }
    try {
      await invoke('direct_ecrire', images.length
        ? { agent: a.id, texte: t, images: images.map(({ media_type, data }) => ({ media_type, data })), vignettes: images.map(i => i.vignette) }
        : { agent: a.id, texte: t })
      onEnvoi?.(t); setTexte(''); setImages([]); setAttend(true)
    } catch (er: any) { app.toast(String(er?.message ?? er), true) }
  }
  const actif = vivant && app.canEdit
  // Les images collées partent seulement à Claude (#613) ; Codex et Cursor en direct (#621, #636) ne les prennent pas.
  const imagesOk = nom === 'Claude'
  return <div className={'term-direct-zone' + (survol ? ' survol' : '')}
    onDragOver={e => { if (actif && imagesOk && [...e.dataTransfer.items].some(x => x.kind === 'file')) { e.preventDefault(); setSurvol(true) } }}
    onDragLeave={() => setSurvol(false)}
    onDrop={e => { setSurvol(false); if (!actif || !imagesOk) return; e.preventDefault(); joindre([...e.dataTransfer.files]) }}>
    <div className="term-corps" ref={corps} role="log" aria-live="polite" aria-label={conversation ? tr("Conversation avec {0}", [a.name]) : tr("Terminal en direct de {0}", [a.name])}>
      {!lignes.length && <div className="term-l term-doux"><span className="term-etoile">✻</span> {tr("Démarrage de {0}… Écrivez-lui ci-dessous.", [nom])}</div>}
      {rendu}
      {attend && !enAttente && conversation && <AuTravail texte={activite} />}
      {attend && (enAttente || !conversation) && <div className="term-l term-doux"><span className="term-etoile term-pouls">✻</span> {enAttente ? tr("attend votre réponse…") : tr("réfléchit…")}</div>}
      {pasConnecte && <div className="term-l" role="alert" style={{ marginTop: 8 }}>
        <div>{nom !== 'Claude'
          ? tr("Connectez {0} à Forge, une seule fois : cliquez « Connecter », choisissez votre compte {1} dans le navigateur, puis revenez ici et écrivez de nouveau.", [nom, IA_DIRECTES[nom]?.compte ?? nom])
          : tr("Connectez Claude à Forge, une seule fois : cliquez « Connecter ». Dans la fenêtre qui s’ouvre, choisissez votre compte Claude (ou tapez /login), autorisez dans le navigateur, puis revenez ici et cliquez « Relancer ».")}</div>
        <div className="row" style={{ gap: 8, marginTop: 6, fontFamily: 'Plus Jakarta Sans, Inter, system-ui, sans-serif' }}>
          <button className="btn pri" onClick={() => invoke(IA_DIRECTES[nom]?.connecter ?? 'connexion_claude').catch((er: any) => app.toast(/not allowed|not found|unknown/i.test(String(er)) ? tr("Mettez Forge à jour (Réglages → Vérifier les mises à jour).") : String(er), true))}>{tr("Connecter")}</button>
          {nom === 'Claude' && <button className="btn" onClick={relancer}>{tr("Relancer")}</button>}
        </div>
      </div>}
      {bas}
    </div>
    {images.length > 0 && <div className="term-jointes" aria-label={tr("Images jointes au prochain message")}>
      {images.map((im, j) => <span key={j} className="term-jointe">
        <img src={im.vignette} alt={tr("Image jointe {0}", [j + 1])} />
        <button type="button" className="term-bouton" aria-label={tr("Retirer l’image {0}", [j + 1])} onClick={() => setImages(l => l.filter((_, k) => k !== j))}><X size={12} /></button>
      </span>)}
    </div>}
    {edition !== null && <div className="term-edition" role="status">
      <Pencil size={12} aria-hidden="true" /> {rembobine ? tr("Modification du message : {0} reprend juste avant, sans voir l’ancienne version.", [nom]) : tr("Modification du dernier message : {0} reçoit la correction.", [nom])}
      <button type="button" className="linkbtn" onClick={() => { setEdition(null); setTexte('') }}>{tr("Annuler")}</button>
    </div>}
    <form className="term-invite" onSubmit={envoyer}>
      {!conversation && <span aria-hidden="true">›</span>}
      <input id={`direct-saisie-${a.id}`} value={texte} maxLength={8000} onChange={e => setTexte(e.target.value)}
        onKeyDown={e => { if (e.key === 'Escape') { if (edition !== null) { e.preventDefault(); setEdition(null); setTexte('') } else if (attend && actif) { e.preventDefault(); interrompre() } } }}
        onPaste={e => { const f = [...e.clipboardData.files]; if (imagesOk && f.some(x => x.type.startsWith('image/'))) { e.preventDefault(); joindre(f) } }}
        placeholder={vivant ? (imagesOk ? tr("Écrire à {0}… (Ctrl+V pour coller une capture)", [a.name]) : tr("Écrire à {0}…", [a.name])) : tr("{0} s’est arrêté : rouvrez-le avec « + Agent ».", [nom])} aria-label={tr("Message à {0}", [a.name])} disabled={!actif} />
      {attend && actif && <button type="button" className="term-bouton term-stop" title={tr("Interrompre (Échap)")} aria-label={tr("Interrompre {0}", [a.name])} onClick={interrompre}><Square size={12} /></button>}
    </form>
  </div>
}

/** Message à toutes ses IA de la map (#381). */
function Equipe({ mapId, agents, directs, invoke }: { mapId: number; agents: number[]; directs: number[]; invoke?: Invoke }) {
  const app = useApp()
  const [texte, setTexte] = useState('')
  // #801 : seulement les agents affichés ; un agent en direct dans Forge le reçoit dans sa conversation.
  const envoyer = async (e: React.FormEvent) => {
    e.preventDefault()
    const enDirect = invoke ? agents.filter(id => directs.includes(id)) : []
    const autres = agents.filter(id => !enDirect.includes(id))
    try {
      let n = 0
      for (const id of enDirect) { try { await invoke!('direct_ecrire', { agent: id, texte }); n++ } catch { autres.push(id) } }
      if (autres.length) { const r = await api.post(`/api/maps/${mapId}/agents/messages`, { body: texte, agents: autres }); n += r.agents }
      setTexte(''); app.toast(tr("Envoyé à {0} IA", [n]))
    } catch (er: any) { app.toast(er.message, true) }
  }
  return <form className="forge-ligne" onSubmit={envoyer}>
    <input className="field" style={{ flex: 1 }} value={texte} maxLength={4000} placeholder={tr("Écrire à toute l’équipe…")} aria-label={tr("Message à toute l’équipe")} onChange={e => setTexte(e.target.value)} />
    <button className="btn" disabled={!texte.trim()}>{tr("Envoyer à toutes")}</button>
  </form>
}

/** « + Terminal » (#451, #481), en haut à gauche de la page Agents : une ligne par IA connectée à POP (Claude, Codex…).
 * Seules les IA connectées par l'utilisateur y figurent (#495) ; Claude s'ouvre en direct sur le PC quand c'est possible (#501). */
/** « + Terminal » (#600, #607, #621) : chaque terminal est un agent. On choisit l'IA, Forge crée l'agent et on lui parle
 * tout de suite : Claude (Claude Code, compte Claude) ou Codex (compte ChatGPT) tournent sur le PC. Outil absent : Forge
 * l'installe (installateur officiel) et ouvre la connexion au compte. Aucune IA : on propose d'en connecter une. */
function PlusTerminal({ iaCompte, mapId, invoke, lance, demanderConnexion, numeros }: { iaCompte: any[]; mapId: number; invoke?: Invoke; lance: (id: number) => void; demanderConnexion: () => void; numeros: Record<string, number> }) {
  const app = useApp()
  const [ouvert, setOuvert] = useState(false)
  const [installes, setInstalles] = useState<Record<string, boolean>>({})
  const [occupe, setOccupe] = useState<'' | 'demarrage' | string>('')
  const [auto, setAuto] = useState(lireModeAuto)
  const ref = useRef<HTMLDivElement>(null)
  const relireOutils = () => invoke?.('outils_ia').then((l: any[]) => setInstalles(Object.fromEntries(Object.entries(IA_DIRECTES).map(([n, c]) => [n, !!l?.find(o => o.id === c.outil && o.lancable)])))).catch(() => setInstalles({}))
  useEffect(() => {
    if (!ouvert) return
    relireOutils()
    // Le mode a pu changer depuis l'en-tête d'un terminal (#663).
    setAuto(lireModeAuto())
    const f = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) setOuvert(false) }
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape') setOuvert(false) }
    document.addEventListener('mousedown', f); document.addEventListener('keydown', k)
    return () => { document.removeEventListener('mousedown', f); document.removeEventListener('keydown', k) }
  }, [ouvert])
  const vieux = (e: any) => /not allowed|not found|unknown/i.test(String(e?.message ?? e))
  // IA connectées au compte, une ligne par IA ; Claude et Codex y sont aussi dès qu'ils sont sur le PC.
  const familles = [...new Set(iaCompte.map(a => famille(a)))]
  for (const n of Object.keys(IA_DIRECTES)) if (installes[n] && !familles.includes(n)) familles.push(n)
  const rang = (n: string) => { const k = Object.keys(IA_DIRECTES).indexOf(n); return k < 0 ? 9 : k }
  familles.sort((x, y) => rang(x) - rang(y))
  const pret = (n: string) => !!invoke && !!installes[n]
  const enDirect = async (n: string) => {
    setOccupe('demarrage')
    // Chaque agent a son nom (« Claude · agent 2 ») : plusieurs agents de la même IA se distinguent dans la grille.
    try { lance(await ouvrirClaudeDirect(mapId, app.map?.name ?? '', invoke!, tr("{0} · agent {1}", [n, numeros[n] ?? 1]), IA_DIRECTES[n].outil, IA_DIRECTES[n].kind ?? IA_DIRECTES[n].outil)) }
    catch (e: any) { app.toast(vieux(e) ? tr("Mettez Forge à jour (Réglages → Vérifier les mises à jour) pour ouvrir un terminal en direct.") : (e?.message ?? String(e)), true) }
    setOccupe('')
  }
  // Installe l'outil puis ouvre la connexion au compte (une seule fois) ; l'agent se crée ensuite d'un clic.
  const installer = async (n: string) => {
    setOuvert(false)
    const c = IA_DIRECTES[n]
    if (!invoke) return app.toast(tr("Ouvrez POP Roblox sur votre PC pour connecter {0}.", [n]), true)
    setOccupe(n)
    try {
      await invoke(c.installer)
      await invoke(c.connecter)
      setInstalles(x => ({ ...x, [n]: true }))
      app.toast(tr("{0} est installé. Connectez votre compte {1} dans la fenêtre qui s’ouvre, puis « + Agent » → {0}.", [n, c.compte]))
    } catch (e: any) { app.toast(vieux(e) ? tr("Mettez Forge à jour (Réglages → Vérifier les mises à jour) pour installer {0}.", [n]) : (e?.message ?? String(e)), true) }
    setOccupe('')
  }
  return <div ref={ref} style={{ position: 'relative' }}>
    <button className="btn pri" aria-haspopup="dialog" aria-expanded={ouvert} disabled={!!occupe} onClick={() => setOuvert(o => !o)}><Plus size={15} strokeWidth={2} />{occupe === 'demarrage' ? tr("Démarrage…") : occupe ? tr("Installation de {0}…", [occupe]) : tr("Agent")}</button>
    {ouvert && <div className="term-menu card" role="dialog" aria-label={tr("Créer un agent")}>
      <p className="small muted" style={{ margin: '0 0 6px' }}>{tr("Avec quelle IA créer l’agent ?")}</p>
      {familles.length ? <div className="stack" style={{ gap: 4 }}>{familles.map(n => IA_DIRECTES[n]
        ? <button key={n} className="term-choix" onClick={() => { setOuvert(false); pret(n) ? enDirect(n) : installer(n) }}>
          <span className="forge-point" style={{ background: pret(n) ? 'var(--tg)' : '#6b6b6b' }} aria-hidden="true" />
          <b style={{ fontWeight: 500 }}>{n}</b>
          <span className="term-direct">{pret(n) ? tr("direct") : tr("à installer")}</span>
        </button>
        : <button key={n} className="term-choix" disabled title={tr("Bientôt : parler à {0} depuis Forge.", [n])}>
          <span className="forge-point" style={{ background: '#6b6b6b' }} aria-hidden="true" />
          <b style={{ fontWeight: 500 }}>{n}</b>
          <span className="term-doux small">{tr("bientôt")}</span>
        </button>)}
        {familles.includes('Claude') && <div className="term-choix-mode">
          <span className="small muted" id="autorisations-claude">{tr("Autorisations de Claude")}</span>
          <div className="term-modes" role="group" aria-labelledby="autorisations-claude">
            {([[false, tr("Demander à chaque fois")], [true, tr("Mode auto")]] as const).map(([v, l]) =>
              <button key={l} className={auto === v ? 'on' : ''} aria-pressed={auto === v} onClick={() => { setAuto(v); garderModeAuto(v) }}>{l}</button>)}
          </div>
          <p className="small muted" style={{ margin: 0 }}>{tr(auto ? PHRASE_MODE_AUTO : PHRASE_DEMANDER)}</p>
        </div>}
      </div> : <div className="stack" style={{ gap: 8 }}>
        <p className="small muted" style={{ margin: 0 }}>{tr("Aucune IA connectée : connectez-en une pour créer un agent.")}</p>
        <button className="btn pri" onClick={() => installer('Claude')}>{tr("Connecter Claude")}</button>
        <button className="btn" onClick={() => installer('Codex')}>{tr("Connecter Codex (ChatGPT)")}</button>
        <button className="btn" onClick={() => installer('Cursor')}>{tr("Connecter Cursor")}</button>
        <button className="btn" onClick={() => installer('Gemini')}>{tr("Connecter Gemini")}</button>
        <button className="btn" onClick={() => { setOuvert(false); demanderConnexion() }}>{tr("Connecter une autre IA")}</button>
      </div>}
    </div>}
  </div>
}
