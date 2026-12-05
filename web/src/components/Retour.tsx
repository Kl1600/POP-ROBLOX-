import { useState } from 'react'
import { api } from '../api'
import { useApp } from '../state'
import { tr } from '../i18n/t'
import { Modal, STATUS } from './ui'
import { MessageSquarePlus } from '../icons'
import { RACCOURCIS, raccourci } from './ForgeDictee'

// « Faire un retour » (#567, #592) : on écrit ce qu'on a remarqué, puis « Envoyer à mon IA » : une IA le met en forme,
// pose ses questions et crée une vraie tâche (ou complète celle qui en parle). En secours, sans IA : POP (algorithme
// local) retrouve les tâches proches et on complète l'une d'elles ou on en crée une soi-même.

const cleBrouillon = (mapId: number) => `pop-retour-${mapId}`
const lireBrouillon = (mapId: number) => { try { return localStorage.getItem(cleBrouillon(mapId)) ?? '' } catch { return '' } }
const garderBrouillon = (mapId: number, t: string) => { try { if (t.trim()) localStorage.setItem(cleBrouillon(mapId), t); else localStorage.removeItem(cleBrouillon(mapId)) } catch { /* stockage indisponible */ } }
/** Le retour a été remis à une IA : le brouillon n'est plus utile. */
export const oublierBrouillon = (mapId: number) => garderBrouillon(mapId, '')

/** Consigne de l'IA (#592) : formaliser le retour, poser ses questions, puis créer une tâche ou compléter l'existante. */
export function consigneRetour(map: string, nom: string, texte: string, pistes: { number: number; title: string }[]) {
  const p = pistes.length ? pistes.map(t => `#${t.number} ${t.title}`).join(' ; ') : tr("aucune")
  return tr("Tu travailles sur POP Roblox, map {0}. {1} a fait ce retour en testant la map : « {2} ». Transforme-le en vraie tâche. 1) Cherche avec list_tasks si une tâche en parle déjà (pistes de POP : {3}). 2) S'il manque une information (où exactement, quoi, comment le reproduire, ce qui est attendu), pose tes questions avec ask_user (boutons) ou ici, et attends la réponse. 3) Si une tâche existante couvre ce retour, ajoute-le en commentaire avec comment_task et dis-le. Sinon, crée une tâche avec create_task : un titre clair, une description qui commence par « Retour de {1} : {2} », puis le constat, l'objectif et des critères d'acceptation vérifiables, l'étiquette adaptée, environ une heure de travail. 4) Donne le numéro de la tâche et résume en deux phrases ce que tu as fait. Réponds en français.", [map, nom, texte, p])
}

type Proche = { id: number; number: number; title: string; status: string; score: number }
type Analyse = { proches: Proche[]; titre: string; peut_creer: boolean }

/** `envoyer` (Forge) : ouvre la page Agents et y lance l'IA avec la consigne. Sans `envoyer` (site) : la consigne part
 * en message à l'IA connectée la plus récente. */
export function BoutonRetour({ mapId, forge, className = 'btn', envoyer }: { mapId: number; forge?: boolean; className?: string; envoyer?: (titre: string, consigne: string) => void }) {
  const app = useApp()
  const [ouvert, setOuvert] = useState(false)
  if (!app.canEdit) return null
  return <>
    <button className={className} onClick={() => setOuvert(true)}><MessageSquarePlus size={15} strokeWidth={1.8} aria-hidden="true" />{tr("Faire un retour")}</button>
    {ouvert && <FenetreRetour mapId={mapId} forge={forge} envoyer={envoyer} fermer={() => setOuvert(false)} />}
  </>
}

function FenetreRetour({ mapId, forge, envoyer, fermer }: { mapId: number; forge?: boolean; envoyer?: (titre: string, consigne: string) => void; fermer: () => void }) {
  const app = useApp()
  const [texte, setTexteBrut] = useState(() => lireBrouillon(mapId))
  const setTexte = (t: string) => { setTexteBrut(t); garderBrouillon(mapId, t) }
  const [analyse, setAnalyse] = useState<Analyse | null>(null)
  const [titre, setTitre] = useState('')
  const [rouvrir, setRouvrir] = useState<Record<number, boolean>>({})
  const [occupe, setOccupe] = useState(false)
  const [erreur, setErreur] = useState('')
  const chercher = async (e?: React.SyntheticEvent) => {
    e?.preventDefault()
    if (!texte.trim() || occupe) return
    setOccupe(true); setErreur('')
    try {
      const r = await api.post<Analyse>(`/api/maps/${mapId}/retours/analyse`, { texte })
      setAnalyse(r); setTitre(r.titre)
      setRouvrir(Object.fromEntries(r.proches.filter(p => p.status === 'done').map(p => [p.id, true])))
    } catch (er: any) { setErreur(er.message) }
    setOccupe(false)
  }
  // « Envoyer à mon IA » (#592) : les tâches proches trouvées par POP servent de pistes à l'IA.
  const versIA = async () => {
    const t = texte.trim()
    if (!t || occupe) return
    setOccupe(true); setErreur('')
    try {
      const pistes = await api.post<Analyse>(`/api/maps/${mapId}/retours/analyse`, { texte: t }).then(r => r.proches).catch(() => [])
      const consigne = consigneRetour(app.map?.name ?? '', app.me?.user.name ?? '', t, pistes)
      const titre = tr("Retour : {0}", [t.length > 70 ? t.slice(0, 69) + '…' : t])
      if (envoyer) { envoyer(titre, consigne); fermer(); return }
      const agents = await api.get<any[]>(`/api/maps/${mapId}/agents`)
      const ia = agents.filter(a => a.last_used && !a.forge).sort((x, y) => String(y.last_used).localeCompare(String(x.last_used)))[0]
      if (!ia) { setErreur(tr("Aucune IA connectée à cette map. Connectez-en une (Paramètres → IA connectées), ou ajoutez le retour vous-même.")); setOccupe(false); return }
      await api.post(`/api/maps/${mapId}/agents/${ia.id}/messages`, { body: consigne })
      oublierBrouillon(mapId)
      app.toast(tr("Retour envoyé à {0} : il le met en forme et vous pose ses questions.", [ia.name]))
      fermer()
    } catch (er: any) { setErreur(er.message); setOccupe(false) }
  }
  const ajouter = async (p: Proche) => {
    setOccupe(true); setErreur('')
    try {
      await api.post(`/api/tasks/${p.id}/comments`, { body: tr("Retour : {0}", [texte.trim()]) })
      const rouverte = p.status === 'done' && rouvrir[p.id]
      if (rouverte) await api.post(`/api/tasks/${p.id}/status`, { status: 'todo' })
      oublierBrouillon(mapId)
      app.toast(rouverte ? tr("Retour ajouté à #{0}, rouverte.", [p.number]) : tr("Retour ajouté à #{0}.", [p.number]))
      fermer()
    } catch (er: any) { setErreur(er.message); setOccupe(false) }
  }
  const creer = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!titre.trim() || occupe) return
    setOccupe(true); setErreur('')
    try {
      const nom = app.me?.user.name ?? ''
      const r = await api.post<{ number: number }>(`/api/maps/${mapId}/tasks`, {
        title: titre.trim(), tag: 'test', description: tr("Retour de {0} : {1}", [nom, texte.trim()]), origin: 'retour',
      })
      oublierBrouillon(mapId)
      app.toast(tr("Tâche #{0} créée.", [r.number]))
      fermer()
    } catch (er: any) { setErreur(er.message); setOccupe(false) }
  }
  return <Modal onClose={fermer} label={tr("Faire un retour")}>
    <div className="stack">
      <h2 style={{ margin: 0, fontWeight: 400 }}>{tr("Faire un retour")}</h2>
      <form className="stack" onSubmit={e => { e.preventDefault(); versIA() }}>
        <label className="label">{tr("Qu'avez-vous remarqué ?")}
          <textarea className="field" autoFocus rows={4} maxLength={4000} value={texte} placeholder={tr("Ex. : le saut est trop court pour monter sur les caisses.")}
            onChange={e => { setTexte(e.target.value); setAnalyse(null) }}
            onKeyDown={e => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); versIA() } }} />
        </label>
        {forge && <span className="small muted">{tr("Vous pouvez aussi dicter : maintenez {0}.", [RACCOURCIS[raccourci()]])}</span>}
        {!analyse && <>
          <span className="small muted">{tr("Votre IA le met en forme, vous pose ses questions s'il manque quelque chose, puis crée la tâche.")}</span>
          <div className="row" style={{ justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
            <button type="button" className="linkbtn small" disabled={occupe || !texte.trim()} onClick={chercher}>{tr("Ajouter moi-même à une tâche")}</button>
            <span className="row" style={{ gap: 8 }}>
              <button type="button" className="btn" onClick={fermer}>{tr("Annuler")}</button>
              <button className="btn pri" disabled={occupe || !texte.trim()}>{occupe ? tr("Envoi…") : tr("Envoyer à mon IA")}</button>
            </span>
          </div>
        </>}
      </form>
      {analyse && <>
        <section className="stack" style={{ gap: 8 }} aria-label={tr("Tâches qui en parlent déjà")}>
          <b style={{ fontWeight: 500 }}>{analyse.proches.length ? tr("Tâches qui en parlent déjà") : tr("Aucune tâche de la map n'en parle encore.")}</b>
          {analyse.proches.map(p => <div key={p.id} className="li" style={{ gap: 10, flexWrap: 'wrap' }}>
            <span style={{ flex: 1, minWidth: 180, display: 'flex', flexDirection: 'column', lineHeight: 1.35 }}>
              <span>#{p.number} {p.title}</span>
              <span className="small muted">{STATUS[p.status] ?? p.status}</span>
            </span>
            {p.status === 'done' && <label className="small row" style={{ gap: 6 }}>
              <input type="checkbox" checked={!!rouvrir[p.id]} onChange={e => setRouvrir({ ...rouvrir, [p.id]: e.target.checked })} />{tr("Rouvrir")}
            </label>}
            <button className="btn" disabled={occupe} onClick={() => ajouter(p)}>{tr("Ajouter à #{0}", [p.number])}</button>
          </div>)}
        </section>
        {analyse.peut_creer ? <form className="stack" style={{ gap: 8 }} onSubmit={creer}>
          <label className="label">{tr("Ou créer une nouvelle tâche")}
            <input className="field" value={titre} maxLength={140} required onChange={e => setTitre(e.target.value)} />
          </label>
          <div className="row" style={{ justifyContent: 'flex-end' }}>
            <button type="button" className="btn" onClick={fermer}>{tr("Annuler")}</button>
            <button className={analyse.proches.length ? 'btn' : 'btn pri'} disabled={occupe || !titre.trim()}>{tr("Créer la tâche")}</button>
          </div>
        </form> : <p className="small muted" style={{ margin: 0 }}>{tr("Votre rôle ne permet pas de créer une tâche : ajoutez le retour à une tâche existante.")}</p>}
      </>}
      {erreur && <div className="err" role="alert">{erreur}</div>}
    </div>
  </Modal>
}
