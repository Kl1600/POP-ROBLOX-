// Dictée vocale locale dans Forge (#356) : garder le raccourci appuyé (Ctrl+Espace par défaut) dans un champ de texte
// pour dicter ; Forge transcrit sur le PC (whisper.cpp) et le texte s'ajoute au champ, modifiable avant l'envoi.
// Le modèle (547 Mio) n'est téléchargé qu'après l'accord de l'utilisateur.
import { useEffect, useRef, useState } from 'react'
import { Mic } from '../icons'
import { tr, LANG } from '../i18n/t'
import { Layer, Modal } from './ui'
import { useApp } from '../state'

type Invoke = <T = any>(cmd: string, args?: Record<string, unknown>) => Promise<T>
type Etat = { modele: boolean; taille: number; recu: number | null }

export const RACCOURCIS = { 'ctrl-espace': 'Ctrl+Espace', 'alt-espace': 'Alt+Espace', 'f9': 'F9' } as const
export type Raccourci = keyof typeof RACCOURCIS
const CLE = 'pop-roblox-dictee-touche'
export const raccourci = (): Raccourci => { try { const v = localStorage.getItem(CLE) as Raccourci; return v in RACCOURCIS ? v : 'ctrl-espace' } catch { return 'ctrl-espace' } }
export const choisirRaccourci = (r: Raccourci) => { try { localStorage.setItem(CLE, r) } catch { /* rien */ } }

const appuye = (e: KeyboardEvent, r: Raccourci) =>
  r === 'f9' ? e.key === 'F9' : e.code === 'Space' && (r === 'ctrl-espace' ? e.ctrlKey : e.altKey)
const relache = (e: KeyboardEvent, r: Raccourci) =>
  r === 'f9' ? e.key === 'F9' : e.code === 'Space' || (r === 'ctrl-espace' ? e.key === 'Control' : e.key === 'Alt')

type Champ = HTMLInputElement | HTMLTextAreaElement
const champDeTexte = (el: Element | null): el is Champ =>
  !!el && (el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && ['text', 'search', ''].includes(el.type))) && !el.readOnly && !el.disabled

/** Place du texte dicté dans le champ (#477) : ce qui était avant et après le curseur quand on a commencé. */
type Place = { el: Champ; avant: string; apres: string }
const placer = (el: Champ): Place => {
  const a = el.selectionStart ?? el.value.length, b = el.selectionEnd ?? a
  return { el, avant: el.value.slice(0, a), apres: el.value.slice(b) }
}
/** Écrit le texte dicté (provisoire ou final) entre `avant` et `apres`, de façon que React voie le changement. */
export function ecrireDicte(p: Place, texte: string) {
  const t = texte ? (p.avant && !/\s$/.test(p.avant) ? ' ' : '') + texte : ''
  const proto = p.el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype
  Object.getOwnPropertyDescriptor(proto, 'value')!.set!.call(p.el, p.avant + t + p.apres)
  p.el.dispatchEvent(new Event('input', { bubbles: true }))
  p.el.selectionStart = p.el.selectionEnd = p.avant.length + t.length
}


const mio = (o: number) => Math.round(o / 1048576)

export function ForgeDictee({ invoke }: { invoke: Invoke | null }) {
  const app = useApp()
  const [phase, setPhase] = useState<'' | 'ecoute' | 'ecrit'>('')
  // Niveau du micro et son nom pendant qu'on parle (#488) : on voit tout de suite si le micro capte.
  const [micro, setMicro] = useState<{ niveau: number; pic: number; nom: string } | null>(null)
  const [proposer, setProposer] = useState<Etat | null>(null)
  const [recu, setRecu] = useState<number | null>(null)
  const cible = useRef<Place | null>(null)
  const actif = useRef(false)
  const suivi = useRef<number | null>(null)
  const arreterSuivi = () => { if (suivi.current) { clearInterval(suivi.current); suivi.current = null } }

  useEffect(() => {
    if (!invoke) return
    const bas = async (e: KeyboardEvent) => {
      if (actif.current || e.repeat || !appuye(e, raccourci())) return
      const el = document.activeElement
      if (!champDeTexte(el)) return
      e.preventDefault()
      actif.current = true
      cible.current = placer(el)
      // Le micro s'affiche tout de suite (#765), sans attendre Forge.
      setPhase('ecoute'); setMicro(null)
      try {
        const etat = await invoke<Etat>('dictee_etat')
        if (!etat.modele) { actif.current = false; setPhase(''); setProposer(etat); if (etat.recu != null) suivre(); return }
        await invoke('dictee_debut', { langue: LANG })
        // Temps réel (#477) : le texte provisoire s'écrit dans le champ pendant qu'on parle.
        let version = 0
        arreterSuivi()
        suivi.current = window.setInterval(async () => {
          const p = await invoke<{ version: number; texte: string; niveau?: number; pic?: number; micro?: string } | null>('dictee_partiel').catch(() => null)
          if (p?.micro != null) setMicro({ niveau: p.niveau ?? 0, pic: p.pic ?? 0, nom: p.micro })
          if (p && p.version !== version && cible.current && actif.current) { version = p.version; ecrireDicte(cible.current, p.texte) }
        }, 250)
      } catch (er: any) {
        actif.current = false
        setPhase('')
        app.toast(/not allowed|not found|unknown/i.test(String(er)) ? tr("Dictée indisponible : mettez Forge à jour (Réglages → Vérifier les mises à jour).") : String(er), true)
      }
    }
    const haut = async (e: KeyboardEvent) => {
      if (!actif.current || !relache(e, raccourci())) return
      e.preventDefault()
      actif.current = false
      arreterSuivi()
      setPhase('ecrit')
      try {
        // Au plus 20 s d'attente (#484) : au-delà, le texte provisoire déjà écrit reste.
        const texte = await Promise.race([invoke<string>('dictee_fin', { langue: LANG }), new Promise<null>(ok => setTimeout(() => ok(null), 20000))])
        if (texte === null) app.toast(tr("La transcription finale prend trop de temps : le texte provisoire est gardé."))
        else {
          // Texte final vide : le texte provisoire déjà écrit reste (#488).
          if (cible.current) { if (texte) ecrireDicte(cible.current, texte); cible.current.el.focus() }
          if (!texte && !(cible.current && cible.current.el.value.length > cible.current.avant.length + cible.current.apres.length)) app.toast(tr("Rien entendu : gardez le raccourci appuyé pendant que vous parlez."))
        }
      } catch (er: any) { app.toast(String(er), true) } finally { setPhase('') }
    }
    // Micro prêt à l'avance (#734) : quand un champ de texte prend le focus, Forge ouvre le micro (20 s) et charge le
    // modèle ; la demi-seconde d'avant l'appui est gardée, le premier mot n'est plus coupé. Une fois toutes les 5 s au plus.
    let prepare = 0
    const focus = (e: FocusEvent) => {
      if (!champDeTexte(e.target as Element) || Date.now() - prepare < 5000) return
      prepare = Date.now()
      invoke('dictee_preparer').catch(() => {})
    }
    window.addEventListener('keydown', bas, true)
    window.addEventListener('keyup', haut, true)
    window.addEventListener('focusin', focus, true)
    return () => { arreterSuivi(); window.removeEventListener('keydown', bas, true); window.removeEventListener('keyup', haut, true); window.removeEventListener('focusin', focus, true) }
  }, [invoke])

  const suivre = () => {
    const t = setInterval(async () => {
      const e = await invoke!<Etat>('dictee_etat').catch(() => null)
      if (!e || e.recu == null) { clearInterval(t); setRecu(null); if (e?.modele) { setProposer(null); app.toast(tr("Dictée prête : gardez {0} appuyé dans un champ pour dicter.", [RACCOURCIS[raccourci()]])) } return }
      setRecu(e.recu)
    }, 700)
  }
  const telecharger = async () => {
    setRecu(0); suivre()
    try { await invoke!('dictee_telecharger') } catch (er: any) { app.toast(String(er), true); setRecu(null) }
  }

  return <>
    {/* Juste un micro (#765) : il grossit avec la voix pendant l'écoute ; le texte n'est que pour les lecteurs d'écran. */}
    {phase && <Layer><div className={'forge-dictee forge-dictee-seul' + (phase === 'ecoute' ? ' ecoute' : ' ecrit')} role="status" aria-live="polite"
      aria-label={phase === 'ecoute' ? tr("Dictée : je vous écoute") : tr("Dictée : transcription")} title={micro?.nom}
      style={{ ['--niveau' as any]: phase === 'ecoute' && micro ? Math.min(1, Math.sqrt(micro.niveau) * 1.4).toFixed(2) : '0' }}>
      <Mic size={18} strokeWidth={1.8} />
    </div></Layer>}
    {proposer && <Layer><Modal label={tr("Dictée vocale")} onClose={() => recu == null && setProposer(null)}>
      <h2 style={{ marginTop: 0 }}>{tr("Dictée vocale")}</h2>
      <p>{tr("La dictée transcrit votre voix sur votre PC : aucun son ne quitte l'ordinateur. Elle a besoin d'un modèle de reconnaissance vocale à télécharger une seule fois.")}</p>
      <p className="small muted">{tr("Modèle Whisper large-v3-turbo (whisper.cpp, licence MIT) · {0} Mio", [mio(proposer.taille)])}</p>
      {recu != null ? <div role="status">
        <progress max={proposer.taille} value={recu} style={{ width: '100%' }} />
        <p className="small">{tr("Téléchargement : {0} / {1} Mio", [mio(recu), mio(proposer.taille)])}</p>
      </div> : <div className="row" style={{ justifyContent: 'flex-end', gap: 8 }}>
        <button className="btn" onClick={() => setProposer(null)}>{tr("Pas maintenant")}</button>
        <button className="btn pri" onClick={telecharger}>{tr("Télécharger ({0} Mio)", [mio(proposer.taille)])}</button>
      </div>}
    </Modal></Layer>}
  </>
}
