import { deconnecter, garderSessionForge, estForge } from '../session'
import { useEffect, useState } from 'react'
import { api } from '../api'
import { useApp } from '../state'
import { WaitlistPage } from '../components/Waitlist'
import { BlockView } from './Pages'
import { tr } from '../i18n/t'
import { LegalLinks } from './Legal'
import LangPicker from '../components/LangPicker'

// Retour de Google refusé (#932) : la raison arrive dans /connexion?google=…
function erreurConnexionExterne(): string {
  const q = new URLSearchParams(location.search)
  const [four, code] = q.get('google') ? ['Google', q.get('google')!] : q.get('discord') ? ['Discord', q.get('discord')!] : ['', '']
  if (!four) return ''
  return (four === 'Google' ? GOOGLE_ERREURS() : DISCORD_ERREURS())[code] ?? GOOGLE_ERREURS().erreur
}
const DISCORD_ERREURS = (): Record<string, string> => ({ ...GOOGLE_ERREURS(),
  config: tr("La connexion avec Discord n’est pas encore ouverte."),
  annule: tr("Connexion avec Discord annulée."),
  liste: tr("Aucun compte POP pour l’adresse de ce compte Discord. Les inscriptions se font sur liste d’attente : demandez l’accès à la bêta depuis la page d’accueil."),
  acces: tr("Lien d’accès ou invitation invalide, expiré, ou prévu pour une autre adresse que celle de votre compte Discord."),
  verifie: tr("Discord n’a pas vérifié l’adresse e-mail de ce compte : vérifiez-la dans Discord ou utilisez votre mot de passe."),
  autre: tr("Ce compte POP est déjà relié à un autre compte Discord."),
  erreur: tr("La connexion avec Discord a échoué. Réessayez."),
})
const GOOGLE_ERREURS = (): Record<string, string> => ({
  config: tr("La connexion avec Google n’est pas encore ouverte."),
  annule: tr("Connexion avec Google annulée."),
  liste: tr("Aucun compte POP pour cette adresse Google. Les inscriptions se font sur liste d’attente : demandez l’accès à la bêta depuis la page d’accueil."),
  acces: tr("Lien d’accès ou invitation invalide, expiré, ou prévu pour une autre adresse que celle de Google."),
  verifie: tr("Google n’a pas vérifié cette adresse e-mail : utilisez une autre adresse ou votre mot de passe."),
  autre: tr("Ce compte POP est déjà relié à un autre compte Google."),
  desactive: tr("Ce compte est désactivé."),
  attente: tr("Activez votre compte avec le lien reçu par e-mail."),
  erreur: tr("La connexion avec Google a échoué. Réessayez."),
})

/** Connexions externes (#932, #938) : un bouton large s'il n'y en a qu'une, une ligne d'icônes s'il y en a plusieurs
 *  (seulement celles configurées sur le serveur, et jamais dans POP Forge : Google refuse les fenêtres intégrées). */
const LOGO_GOOGLE = <svg width="20" height="20" viewBox="0 0 48 48" aria-hidden="true"><path fill="#FFC107" d="M43.6 20.5H42V20H24v8h11.3C33.7 32.7 29.2 36 24 36c-6.6 0-12-5.4-12-12s5.4-12 12-12c3.1 0 5.8 1.2 7.9 3.1l5.7-5.7C34 6.1 29.3 4 24 4 12.9 4 4 12.9 4 24s8.9 20 20 20 20-8.9 20-20c0-1.3-.1-2.4-.4-3.5z"/><path fill="#FF3D00" d="M6.3 14.7l6.6 4.8C14.7 15.1 19 12 24 12c3.1 0 5.8 1.2 7.9 3.1l5.7-5.7C34 6.1 29.3 4 24 4 16.3 4 9.7 8.3 6.3 14.7z"/><path fill="#4CAF50" d="M24 44c5.2 0 9.9-2 13.4-5.2l-6.2-5.2C29.2 35.1 26.7 36 24 36c-5.2 0-9.6-3.3-11.3-7.9l-6.5 5C9.5 39.6 16.2 44 24 44z"/><path fill="#1976D2" d="M43.6 20.5H42V20H24v8h11.3c-.8 2.2-2.2 4.2-4.1 5.6l6.2 5.2C37 39.2 44 34 44 24c0-1.3-.1-2.4-.4-3.5z"/></svg>
const LOGO_DISCORD = <svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true"><path fill="#5865F2" d="M20.32 4.37a19.8 19.8 0 0 0-4.89-1.52.07.07 0 0 0-.08.04c-.21.38-.44.87-.61 1.25a18.3 18.3 0 0 0-5.49 0 12.6 12.6 0 0 0-.62-1.25.08.08 0 0 0-.08-.04 19.7 19.7 0 0 0-4.88 1.52.07.07 0 0 0-.03.03C.53 9.05-.32 13.58.1 18.06a.08.08 0 0 0 .03.06 19.9 19.9 0 0 0 5.99 3.03.08.08 0 0 0 .08-.03c.46-.63.87-1.3 1.23-1.99a.08.08 0 0 0-.04-.11 13.1 13.1 0 0 1-1.87-.89.08.08 0 0 1-.01-.13l.37-.29a.07.07 0 0 1 .08-.01c3.93 1.79 8.18 1.79 12.06 0a.07.07 0 0 1 .08.01l.37.29a.08.08 0 0 1-.01.13c-.6.35-1.22.65-1.87.89a.08.08 0 0 0-.04.11c.36.7.77 1.36 1.23 1.99a.08.08 0 0 0 .08.03 19.8 19.8 0 0 0 6-3.03.08.08 0 0 0 .03-.06c.5-5.18-.84-9.67-3.55-13.66a.06.06 0 0 0-.03-.03ZM8.02 15.33c-1.18 0-2.16-1.08-2.16-2.42 0-1.33.96-2.42 2.16-2.42 1.21 0 2.18 1.1 2.16 2.42 0 1.34-.96 2.42-2.16 2.42Zm7.97 0c-1.18 0-2.15-1.08-2.15-2.42 0-1.33.95-2.42 2.15-2.42 1.21 0 2.18 1.1 2.16 2.42 0 1.34-.95 2.42-2.16 2.42Z" /></svg>
function Connexions({ invite, access, rester, inscription }: { invite?: string; access?: string; rester: boolean; inscription: boolean }) {
  const [google, setGoogle] = useState(false)
  const [discord, setDiscord] = useState(false)
  useEffect(() => {
    if (estForge()) return
    api.get('/api/auth/google').then((r: any) => setGoogle(!!r?.enabled)).catch(() => {})
    api.get('/api/auth/discord').then((r: any) => setDiscord(!!r?.enabled)).catch(() => {})
  }, [])
  const q = new URLSearchParams({ remember: rester ? '1' : '0' })
  if (invite) q.set('invite', invite)
  if (access) q.set('access', access)
  const liste = [google && { id: 'google', nom: 'Google', logo: LOGO_GOOGLE, href: `/api/auth/google/start?${q}` },
    discord && { id: 'discord', nom: 'Discord', logo: LOGO_DISCORD, href: `/api/auth/discord/start?${q}` }].filter(Boolean) as { id: string; nom: string; logo: JSX.Element; href: string }[]
  if (!liste.length) return null
  return <>
    {liste.length === 1
      ? <a className="auth-ext large" href={liste[0].href}>{liste[0].logo}{tr("Continuer avec {0}", [liste[0].nom])}</a>
      : <div className="auth-exts">{liste.map(c => <a key={c.id} className="auth-ext" href={c.href} title={tr("Continuer avec {0}", [c.nom])} aria-label={tr("Continuer avec {0}", [c.nom])}>{c.logo}</a>)}</div>}
    {inscription && <span className="auth-note">{tr("En continuant, vous acceptez les conditions d’utilisation et la politique de confidentialité.")}</span>}
    <div className="auth-ou">{tr("ou")}</div>
  </>
}

/** Invitation de studio lue sur le serveur (#952) : pendant la bêta, se connecter ou demander l'accès à la bêta. */
type Invitation = { email: string; studio: string; beta: boolean }

export function Login({ invite, initial, access, invitation, onDemande }: { invite?: string; initial?: 'login' | 'register'; access?: { token: string; email: string; name: string }; invitation?: Invitation; onDemande?: () => void }) {
  const { reload } = useApp()
  // Pendant la bêta (#952), une invitation ne crée pas de compte : on se connecte, ou on demande l'accès à la bêta.
  const betaInvite = !!invite && !!invitation?.beta
  const [mode, setMode] = useState<'login' | 'register' | 'forgot'>(invite && !betaInvite ? 'register' : initial ?? 'login')
  const [sent, setSent] = useState('')
  const [f, setF] = useState({ email: access?.email ?? invitation?.email ?? '', name: access?.name ?? '', password: '' })
  const [err, setErr] = useState(() => erreurConnexionExterne())
  const [terms, setTerms] = useState(false)
  const [busy, setBusy] = useState(false)
  // « Rester connecté » (#536), coché par défaut.
  const [rester, setRester] = useState(true)
  const submit = async (e: React.FormEvent) => {
    e.preventDefault(); setBusy(true); setErr('')
    try {
      if (mode === 'forgot') {
        const r = await api.post('/api/auth/forgot', { email: f.email })
        setSent(r.mail ? tr("Si un compte existe avec cette adresse, un e-mail avec un lien vient de partir (valable 2 heures).") : tr("Pendant la bêta, écrivez à l’équipe POP : elle vous donnera un nouveau mot de passe provisoire."))
        return
      }
      if (mode === 'login') { await api.post('/api/auth/login', { login: f.email.trim(), password: f.password, remember: rester }); if (rester) await garderSessionForge() }
      else await api.post('/api/auth/register', { ...f, invite, access: access?.token, accept_terms: terms })
      if (invite && mode === 'login') await api.post('/api/invitations/accept', { token: invite })
      await reload()
      if (invite || access) location.href = '/'
    } catch (e: any) { setErr(e.message) } finally { setBusy(false) }
  }
  const titre = mode === 'login' ? tr("Connexion à POP Forge") : mode === 'forgot' ? tr("Mot de passe oublié") : tr("Créer un compte")
  const sous = location.pathname === '/autoriser' ? tr("Connectez-vous pour autoriser votre IA à accéder à POP.") : betaInvite && mode === 'login' ? tr("Vous êtes invité dans le studio {0}. Connectez-vous pour accepter l’invitation.", [invitation!.studio]) : invite ? tr("Vous avez été invité dans un studio.") : access && mode === 'register' ? tr("Votre accès à la bêta est validé : créez votre compte.") : ''
  return (
    <div className="auth app auth-a">
      <nav className="auth-a-nav">
        <a href="/" className="auth-a-marque" aria-label={tr("Retour au site")}><img src="/logo.png" alt="POP" /><small>FORGE</small></a>
        <span className="auth-a-droite"><a href="/docs">{tr("Documentation")}</a><span className="authlang"><LangPicker app /></span></span>
      </nav>
      <form className="auth-a-form" onSubmit={submit}>
        <span className="auth-a-logo" aria-hidden="true"><img src="/logo.png" alt="" /><small>FORGE</small></span>
        <h1>{titre}</h1>
        {sous && <p className="auth-a-sous">{sous}</p>}
        {mode !== 'forgot' && <Connexions invite={invite} access={access?.token} rester={rester} inscription={mode === 'register' || !!invite || !!access} />}
        {mode === 'register' && <input className="field" aria-label={tr("Nom")} placeholder={tr("Nom")} value={f.name} onChange={e => setF({ ...f, name: e.target.value })} required maxLength={80} autoComplete="name" />}
        <input className="field" aria-label={mode === 'login' ? tr("Identifiant ou e-mail") : 'E-mail'} placeholder={mode === 'login' ? tr("Identifiant ou e-mail") : 'E-mail'} type={mode === 'login' ? 'text' : 'email'} inputMode={mode === 'login' ? 'text' : 'email'} autoCapitalize="off" autoCorrect="off" spellCheck={false} value={f.email} onChange={e => setF({ ...f, email: e.target.value })} required autoComplete={mode === 'login' ? 'username' : 'email'} readOnly={!!access && mode === 'register'} />
        {mode !== 'forgot' && <input className="field" type="password" aria-label={tr("Mot de passe")} placeholder={mode === 'register' ? tr("Mot de passe (10 caractères minimum)") : tr("Mot de passe")} value={f.password} onChange={e => setF({ ...f, password: e.target.value })} required minLength={mode === 'register' ? 10 : 1} autoComplete={mode === 'login' ? 'current-password' : 'new-password'} />}
        {mode === 'register' && <Terms checked={terms} onChange={setTerms} />}
        {mode === 'login' && <div className="auth-a-ligne"><label><input type="checkbox" checked={rester} onChange={e => setRester(e.target.checked)} />{tr("Rester connecté")}</label><button type="button" className="link" onClick={() => { setMode('forgot'); setErr('') }}>{tr("Mot de passe oublié ?")}</button></div>}
        {sent && <div className="b-callout small">{sent}</div>}
        {err && <div className="err" role="alert">{err}</div>}
        <button className="auth-a-btn" disabled={busy}>{mode === 'login' ? tr("Se connecter") : mode === 'forgot' ? tr("Recevoir un lien") : tr("Créer mon compte")}</button>
        {betaInvite
          ? (mode === 'login'
            ? <button type="button" className="auth-a-cadre" onClick={onDemande}>{tr("Pas encore de compte ? Demander l’accès à la bêta →")}</button>
            : <button type="button" className="auth-a-cadre" onClick={() => { setMode('login'); setSent(''); setErr('') }}>{tr("Retour à la connexion")}</button>)
          : mode === 'login' && !invite && !access
          ? <a className="auth-a-cadre" href="/inscription">{tr("Pas encore de compte ? Rejoindre la bêta →")}</a>
          : <button type="button" className="auth-a-cadre" onClick={() => { setMode(mode === 'login' ? 'register' : 'login'); setSent(''); setErr('') }}>
            {mode === 'login' ? tr("Pas encore de compte ? Créer un compte") : tr("J'ai déjà un compte")}
          </button>}
      </form>
      <LegalLinks className="auth-legal" />
    </div>
  )
}

/** Première connexion d'un compte créé par l'administrateur : remplacer le mot de passe provisoire. */
/** Acceptation des CGU et de la politique de confidentialité (obligatoire pour créer un compte). */
function Terms({ checked, onChange }: { checked: boolean; onChange: (v: boolean) => void }) {
  return <label className="terms small">
    <input type="checkbox" checked={checked} onChange={e => onChange(e.target.checked)} required />
    <span>{tr("J’accepte les")}{' '}<a href="/cgu" target="_blank" rel="noopener">{tr("conditions d’utilisation")}</a>{' '}{tr("et la")}{' '}<a href="/confidentialite" target="_blank" rel="noopener">{tr("politique de confidentialité")}</a>. {tr("J’ai au moins 15 ans, ou entre 13 et 15 ans avec l’accord d’un parent.")}</span>
  </label>
}

export function FirstPassword() {
  const { me, reload } = useApp()
  const [f, setF] = useState({ a: '', b: '' })
  const [terms, setTerms] = useState(false)
  const [err, setErr] = useState('')
  const [busy, setBusy] = useState(false)
  const submit = async (e: React.FormEvent) => {
    e.preventDefault(); setErr('')
    if (f.a !== f.b) { setErr(tr("Les deux mots de passe ne sont pas identiques.")); return }
    setBusy(true)
    try { await api.post('/api/me/first-password', { new: f.a, accept_terms: terms }); await reload() } catch (er: any) { setErr(er.message) } finally { setBusy(false) }
  }
  return (
    <div className="auth app">
      <form className="card stack" onSubmit={submit} style={{ gap: 16 }}>
        <img src="/logo.png" alt="POP" style={{ filter: 'invert(1)' }} />
        <h1 style={{ margin: 0, fontSize: 24, fontWeight: 400 }}>{tr("Bienvenue{0} !", [me ? `, ${me.user.name.split(' ')[0]}` : ''])}</h1>
        <p className="muted" style={{ margin: 0 }}>{tr("Votre compte a été créé par l’équipe POP avec un mot de passe provisoire. Choisissez le vôtre pour continuer.")}</p>
        {me?.username && <div className="small muted">{tr("Votre identifiant :")}{' '}<b className="mono" style={{ fontWeight: 500, color: 'var(--t1, inherit)' }}>{me.username}</b></div>}
        <input type="text" name="username" autoComplete="username" value={me?.username ?? me?.user.email ?? ''} readOnly hidden />
        <label className="label">{tr("Nouveau mot de passe")}<span className="small muted">{' '}{tr("(10 caractères minimum, pas un mot courant)")}</span><input className="field" type="password" autoFocus value={f.a} onChange={e => setF({ ...f, a: e.target.value })} required minLength={10} autoComplete="new-password" /></label>
        <label className="label">{tr("Encore une fois")}<input className="field" type="password" value={f.b} onChange={e => setF({ ...f, b: e.target.value })} required minLength={10} autoComplete="new-password" /></label>
        <Terms checked={terms} onChange={setTerms} />
        {err && <div className="err" role="alert">{err}</div>}
        <button className="btn pri" disabled={busy}>{tr("Enregistrer et continuer")}</button>
        <button type="button" className="link" onClick={async () => { await deconnecter(); location.href = '/connexion' }}>{tr("Me déconnecter")}</button>
      </form>
      <LegalLinks className="auth-legal" />
    </div>
  )
}

export function Onboarding() {
  const { reload } = useApp()
  const [f, setF] = useState({ name: '', map_name: '', genre: '', release_date: '' })
  const [err, setErr] = useState('')
  const submit = async (e: React.FormEvent) => {
    e.preventDefault(); setErr('')
    try { await api.post('/api/studios', f); await reload() } catch (e: any) { setErr(e.message) }
  }
  return (
    <div className="auth app">
      <form className="card stack" onSubmit={submit} style={{ gap: 16 }}>
        <h1 style={{ margin: 0, fontSize: 24, fontWeight: 400 }}>{tr("Créer votre studio")}</h1>
        <p className="muted" style={{ margin: 0 }}>{tr("Un studio regroupe votre équipe et vos maps.")}</p>
        <label className="label">{tr("Nom du studio")}<input className="field" value={f.name} onChange={e => setF({ ...f, name: e.target.value })} required /></label>
        <label className="label">{tr("Première map")}<input className="field" value={f.map_name} onChange={e => setF({ ...f, map_name: e.target.value })} required /></label>
        <label className="label">{tr("Genre")}<input className="field" value={f.genre} onChange={e => setF({ ...f, genre: e.target.value })} placeholder={tr("Tycoon, box fight…")} /></label>
        <label className="label">{tr("Date de sortie visée")}<input className="field" type="date" value={f.release_date} onChange={e => setF({ ...f, release_date: e.target.value })} /></label>
        {err && <div className="err">{err}</div>}
        <button className="btn pri">{tr("Créer")}</button>
      </form>
    </div>
  )
}

export function InviteAccept({ token }: { token: string }) {
  const { me, loading, reload } = useApp()
  const [msg, setMsg] = useState('')
  // Sans compte connecté : studio, adresse invitée et bêta en cours (#952). `null` : invitation illisible.
  const [info, setInfo] = useState<Invitation | null | undefined>(undefined)
  const [demande, setDemande] = useState(false)
  useEffect(() => {
    if (me) api.post('/api/invitations/accept', { token }).then(() => reload().then(() => (location.href = '/'))).catch(e => setMsg(e.message))
  }, [me])
  useEffect(() => {
    if (!loading && !me) api.get(`/api/invitations/info?token=${encodeURIComponent(token)}`).then(setInfo).catch(() => setInfo(null))
  }, [loading, me, token])
  if (loading || (!me && info === undefined)) return <div className="auth" />
  // Pendant la bêta, pas encore de compte : la demande d'accès, avec l'adresse invitée. L'invitation sera acceptée à
  // la création du compte par le lien d'accès (le serveur la retrouve par l'adresse).
  if (!me && info?.beta && demande) return <WaitlistPage email={info.email} intro={tr("Pendant la bêta, on crée son compte POP par une demande d’accès. Demandez l’accès avec l’adresse invitée ({0}) : votre invitation dans le studio {1} sera acceptée à la création de votre compte.", [info.email, info.studio])} />
  if (!me) return <Login invite={token} invitation={info ?? undefined} onDemande={() => setDemande(true)} />
  return <div className="auth app"><div className="card">{msg || tr("Invitation acceptée…")}</div></div>
}

export function PublicPage({ token }: { token: string }) {
  const [p, setP] = useState<any>(null)
  const [err, setErr] = useState('')
  useEffect(() => { api.get(`/api/public/pages/${token}`).then(setP).catch(e => setErr(e.message)) }, [token])
  return (
    <div className="app" style={{ display: 'block', background: 'var(--bg)', minHeight: '100vh' }}>
      <div style={{ maxWidth: 760, margin: tr("0 auto"), padding: 48 }}>
        {err && <p className="err">{err}</p>}
        {p && <>
          <p className="small muted">{tr("Page partagée en lecture · POP")}</p>
          <h1 style={{ fontSize: 34, fontWeight: 600 }}>{p.title}</h1>
          {p.blocks.map((b: any) => <BlockView key={b.id} b={b} />)}
        </>}
      </div>
    </div>
  )
}

export function ResetPassword({ token }: { token: string }) {
  const [pw, setPw] = useState('')
  const [msg, setMsg] = useState('')
  const [ok, setOk] = useState(false)
  const [revoked, setRevoked] = useState(0)
  return (
    <div className="auth app">
      <form className="card stack" style={{ gap: 16 }} onSubmit={async e => { e.preventDefault(); try { const r: any = await api.post('/api/auth/reset', { token, password: pw }); setOk(true); setRevoked(r?.tokens_revoked ?? 0) } catch (er: any) { setMsg(er.message) } }}>
        <img src="/logo.png" alt="POP" style={{ filter: 'invert(1)' }} />
        <h1 style={{ margin: 0, fontSize: 24, fontWeight: 400 }}>{tr("Nouveau mot de passe")}</h1>
        {ok ? <><p>{tr("Mot de passe changé. Vous pouvez vous connecter.")}{revoked > 0 && <> {tr("Vos {0} jeton(s) d’IA connectée ont été révoqués : recréez-les dans « IA connectées ».", [revoked])}</>}</p><a className="btn pri" href="/">{tr("Se connecter")}</a></> : <>
          <label className="label">{tr("Nouveau mot de passe (10 caractères minimum)")}<input className="field" type="password" value={pw} onChange={e => setPw(e.target.value)} minLength={10} required autoComplete="new-password" /></label>
          {msg && <div className="err" role="alert">{msg}</div>}
          <button className="btn pri">{tr("Enregistrer")}</button>
        </>}
      </form>
    </div>
  )
}

/** /verifier-email/:token : lien reçu par e-mail pour confirmer l'adresse (#11). */
export function VerifyEmail({ token }: { token: string }) {
  const [state, setState] = useState<{ ok?: boolean; email?: string; msg?: string }>({})
  useEffect(() => {
    let done = false
    api.post('/api/auth/verify-email', { token })
      .then((r: any) => { if (!done) setState({ ok: true, email: r.email }) })
      .catch((er: any) => { if (!done) setState({ ok: false, msg: er.message }) })
    return () => { done = true }
  }, [token])
  return (
    <div className="auth app">
      <div className="card stack" style={{ gap: 16 }}>
        <img src="/logo.png" alt="POP" style={{ filter: 'invert(1)' }} />
        <h1 style={{ margin: 0, fontSize: 24, fontWeight: 400 }}>{tr("Adresse e-mail")}</h1>
        {state.ok === undefined && <p className="muted">{tr("Vérification en cours…")}</p>}
        {state.ok === true && <p>{tr("C’est confirmé : {0} est bien votre adresse.", [state.email])}</p>}
        {state.ok === false && <div className="err" role="alert">{state.msg}</div>}
        {state.ok !== undefined && <a className="btn pri" href="/">{tr("Ouvrir POP")}</a>}
      </div>
    </div>
  )
}

/** /activer?token=… : compte créé par l'administrateur, la personne choisit son mot de passe (#42). */
export function Activate() {
  const token = new URLSearchParams(location.search).get('token') ?? ''
  const [acc, setAcc] = useState<{ username?: string; email: string; name: string } | null>(null)
  const [err, setErr] = useState('')
  const [pw, setPw] = useState('')
  const [terms, setTerms] = useState(false)
  const [busy, setBusy] = useState(false)
  useEffect(() => { api.get(`/api/activation?token=${encodeURIComponent(token)}`).then(setAcc).catch((e: any) => setErr(e.message)) }, [token])
  return (
    <div className="auth app">
      <form className="card stack" style={{ gap: 16 }} onSubmit={async e => {
        e.preventDefault(); setBusy(true)
        try { await api.post('/api/activation', { token, password: pw, accept_terms: terms }); location.href = '/' } catch (er: any) { setErr(er.message); setBusy(false) }
      }}>
        <img src="/logo.png" alt="POP" style={{ filter: 'invert(1)' }} />
        <h1 style={{ margin: 0, fontSize: 24, fontWeight: 400 }}>{tr("Activer votre compte")}</h1>
        {!acc && !err && <p className="muted">{tr("Vérification du lien…")}</p>}
        {acc && <>
          <p className="muted" style={{ margin: 0 }}>{tr("Bonjour {0}, choisissez votre mot de passe pour ouvrir POP.", [acc.name.split(' ')[0]])}</p>
          <div className="b-callout small" style={{ display: 'grid', gridTemplateColumns: 'auto 1fr', gap: '4px 14px' }}>
            <span className="muted">{tr("Identifiant")}</span><span className="mono">{acc.username ?? acc.email}</span>
            <span className="muted">E-mail</span><span>{acc.email}</span>
          </div>
          <label className="label">{tr("Mot de passe (10 caractères minimum)")}<input className="field" type="password" value={pw} onChange={e => setPw(e.target.value)} minLength={10} required autoFocus autoComplete="new-password" /></label>
          <Terms checked={terms} onChange={setTerms} />
        </>}
        {err && <div className="err" role="alert">{err}</div>}
        {acc && <button className="btn pri" disabled={busy}>{tr("Activer et ouvrir POP")}</button>}
        {!acc && err && <a className="btn" href="/">{tr("Ouvrir POP")}</a>}
      </form>
    </div>
  )
}

/** Premier écran : relier UEFN pour importer ses projets (une map par projet), ou commencer sans. */
export function Welcome() {
  const { me, reload } = useApp()
  const studio = me!.studios[0]
  const [dl, setDl] = useState(false)
  const [name, setName] = useState('')
  const [err, setErr] = useState('')
  useEffect(() => {
    const t = setInterval(async () => {
      try { const r = await api.get(`/api/studios/${studio.id}/link-status`); if (r.maps.length) { clearInterval(t); await reload() } } catch {}
    }, 2500)
    return () => clearInterval(t)
  }, [studio.id])
  return (
    <div className="auth app">
      <div className="card stack" style={{ gap: 16, width: 'min(620px, 100%)' }}>
        <img src="/logo.png" alt="POP" style={{ filter: 'invert(1)', width: 90 }} />
        <h1 style={{ margin: 0, fontSize: 26, fontWeight: 400 }}>{tr("Bienvenue, {0}", [me!.user.name.split(' ')[0]])}</h1>
        <p className="muted" style={{ margin: 0 }}>{tr("Reliez UEFN : POP importe vos projets (une map par projet), leurs fichiers Verse et leurs acteurs, et les garde synchronisés.")}</p>
        <ol className="welcome-steps">
          <li><b>{tr("Sur le PC où UEFN est installé")}</b>{tr(", ouvrez un projet puis : Projet → Paramètres du projet →")}{' '}<b>{tr("Enable Project Python Scripts")}</b>{tr(", et Édition → Préférences de l’éditeur → Model Context Protocol →")}{' '}<b>{tr("Start Server")}</b>.</li>
          <li><a className="btn pri" href="/forge" target="_blank" rel="noreferrer" onClick={() => setDl(true)}>{tr("Télécharger POP Forge (Windows)")}</a><div className="small muted" style={{ marginTop: 6 }}>{tr("Gratuit comme relais UEFN. Ouvrez cette page sur le PC pour le télécharger directement dessus.")}</div></li>
          <li><b>{tr("Installez et ouvrez POP Forge, puis connectez-vous.")}</b>{' '}{tr("Dans Forge, Accueil → « Créer les maps et relier » : une map par projet UEFN, synchronisée. Laissez Forge ouvert.")}</li>
        </ol>
        <div className="b-callout small">{dl ? tr("En attente de Forge… cette page s’ouvrira toute seule dès que vos projets seront importés.") : tr("Cette page se mettra à jour toute seule dès que vos projets seront importés.")}</div>
        <details>
          <summary className="small" style={{ cursor: 'pointer' }}>{tr("Commencer sans UEFN")}</summary>
          <form className="row" style={{ marginTop: 10 }} onSubmit={async e => { e.preventDefault(); try { await api.post(`/api/studios/${studio.id}/skip-uefn`, { name }); await reload() } catch (er: any) { setErr(er.message) } }}>
            <input className="field" style={{ flex: 1 }} placeholder={tr("Nom de la map (ex. VaultRush)")} value={name} onChange={e => setName(e.target.value)} />
            <button className="btn">{tr("Continuer")}</button>
          </form>
          {err && <div className="err">{err}</div>}
        </details>
        <button className="link small" style={{ alignSelf: 'flex-start' }} onClick={async () => { await deconnecter(); location.href = '/' }}>{tr("Se déconnecter")}</button>
      </div>
    </div>
  )
}

/** /inscription : avec un lien d'accès validé → création du compte ; sinon → demande de liste d'attente. */
export function Signup() {
  const token = new URLSearchParams(location.search).get('acces')
  const [state, setState] = useState<{ email: string; name: string } | null | 'bad'>(null)
  useEffect(() => { if (token) api.get(`/api/waitlist/access?token=${encodeURIComponent(token)}`).then(setState).catch(() => setState('bad')) }, [token])
  if (token && state && state !== 'bad') return <Login initial="register" access={{ token, ...state }} />
  if (token && state === null) return <div className="auth" />
  return <WaitlistPage invalid={state === 'bad'} />
}
