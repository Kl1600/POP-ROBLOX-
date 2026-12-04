// Panel administrateur de la plateforme POP : liste d'attente, création des comptes bêta, utilisateurs, vue générale.
import { useEffect, useState } from 'react'
import { Check, X, RotateCcw, Trash2, Copy, Mail, Download, Ban, UserPlus, Lock, KeyRound, Link2, LockOpen, LogOut } from '../icons'
import { actionLabel } from '../components/Security'
import { ago, api, frDate } from '../api'
import { useApp, useLoad } from '../state'
import { CardHead, Empty, Modal, PageHead } from '../components/ui'
import { tr, tx, LOCALE } from '../i18n/t'
import { ongletsAdmin, type Onglet } from '../adminOnglets'
import { useSearchParams } from 'react-router-dom'

const n = (v?: number) => (v ?? 0).toLocaleString(LOCALE)
const STATUS: Record<string, [string, string]> = { pending: [tr("En attente"), 'b-o'], approved: [tr("Accepté, sans compte"), 'b-b'], refused: [tr("Refusée"), 'b-r'], registered: [tr("Compte créé"), 'b-g'] }

/** Identifiant proposé à partir du nom (ou de l'e-mail) : minuscules, sans accent, points à la place des espaces. */
export const suggestUsername = (name: string, email = '') => {
  const base = (name.trim() || email.split('@')[0] || '').normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase()
  return base.replace(/\s+/g, '.').replace(/[^a-z0-9._-]/g, '').replace(/\.{2,}/g, '.').replace(/^[._-]+|[._-]+$/g, '').slice(0, 32)
}

type Cred = { username: string; password: string; url: string; name?: string }
/** Identifiants à transmettre : affichés une seule fois. */
function CredBox({ c, onClose }: { c: Cred; onClose?: () => void }) {
  const { toast } = useApp()
  const msg = tr("Bonjour{0},\n\nTon accès à la bêta de POP est prêt.\n\nAdresse : {1}\nIdentifiant : {2}\nMot de passe provisoire : {3}\n\nTu choisiras ton propre mot de passe à la première connexion.\n\nÀ très vite,\nL’équipe POP", [c.name ? ' ' + c.name.split(' ')[0] : '', c.url, c.username, c.password])
  return <div className="b-callout" style={{ display: 'grid', gap: 10, marginTop: 10 }}>
    <b style={{ fontWeight: 500 }}>{tr("Identifiants à transmettre (affichés une seule fois)")}</b>
    <div className="mono" style={{ display: 'grid', gridTemplateColumns: 'auto 1fr', gap: '4px 14px', fontSize: 14 }}>
      <span className="muted">{tr("Identifiant")}</span><span>{c.username}</span>
      <span className="muted">{tr("Mot de passe")}</span><span>{c.password}</span>
      <span className="muted">{tr("Adresse")}</span><span style={{ wordBreak: 'break-all' }}>{c.url}</span>
    </div>
    <span className="small muted">{tr("La personne devra choisir son propre mot de passe à sa première connexion. Envoyez-lui ces informations en message privé (Discord, e-mail…).")}</span>
    <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
      <button className="btn pri" onClick={() => { navigator.clipboard?.writeText(msg); toast(tr("Message copié")) }}><Copy size={15} />{tr("Copier le message")}</button>
      <button className="btn" onClick={() => { navigator.clipboard?.writeText(c.password); toast(tr("Mot de passe copié")) }}><Copy size={15} />{tr("Mot de passe seul")}</button>
      {onClose && <button className="btn" onClick={onClose}>{tr("Fermer")}</button>}
    </div>
  </div>
}

type Sent = { username?: string; name?: string; email: string; mailed: boolean; link?: string }
/** Lien d'activation (#42) : envoyé par e-mail, ou à copier quand l'envoi d'e-mails n'est pas configuré. */
function ActivationBox({ s, onClose }: { s: Sent; onClose?: () => void }) {
  const { toast } = useApp()
  return <div className="b-callout" style={{ display: 'grid', gap: 10, marginTop: 10 }}>
    {s.mailed
      ? <span><Mail size={15} style={{ verticalAlign: -2 }} /> {tr("E-mail d’activation envoyé à {0}. La personne choisit son mot de passe avec le lien (valable 7 jours, une seule fois).", [s.email])}</span>
      : <>
        <b style={{ fontWeight: 500 }}>{tr("L’envoi d’e-mails n’est pas configuré : envoyez ce lien d’activation à {0} (valable 7 jours, une seule fois).", [s.email])}</b>
        <div className="row" style={{ gap: 8 }}><input className="field mono" readOnly value={s.link ?? ''} style={{ flex: 1, height: 34, fontSize: 12.5 }} onFocus={e => e.target.select()} />
          <button className="btn" style={{ height: 34 }} onClick={() => { navigator.clipboard?.writeText(s.link ?? ''); toast(tr("Lien copié")) }}><Copy size={14} />{tr("Copier")}</button></div>
        <span className="small muted">{tr("Avec ce lien, la personne choisit son mot de passe : ne le transmettez qu’à elle, en message privé.")}</span>
      </>}
    {s.username && <span className="small muted">{tr("Identifiant : {0}", [s.username])}</span>}
    {onClose && <div><button className="btn" onClick={onClose}>{tr("Fermer")}</button></div>}
  </div>
}

/** Formulaire de création d'un compte bêta (depuis une demande ou à la main). */
const PLANS: [string, string][] = [['starter', 'Gratuit (une map)'], ['pro', 'Forge Pro (24,99 €)']]
/** Plan d'un compte. Analyse est comprise dans le plan Pro. */
/** Rôle d'un compte (#65) : choisi par un administrateur dans Utilisateurs. */
const ROLES: [string, string][] = [['user', "Utilisateur"], ['moderator', "Modérateur"], ['admin', "Admin"]]
const roleOf = (u: any) => u.is_admin ? 'admin' : u.is_moderator ? 'moderator' : 'user'
const ROLE_ASK: Record<string, string> = {
  user: "Remettre {0} en simple utilisateur ? Il perdra l’accès à l’administration.",
  moderator: "Rendre {0} modérateur ? Il pourra gérer la liste d’attente, débloquer les comptes et leur envoyer un lien de mot de passe.",
  admin: "Donner les droits admin à {0} ? Il pourra tout gérer : comptes, plans, paiements, liste d’attente.",
}

function PlanSelect({ value, onChange }: { value: string; onChange: (e: React.ChangeEvent<HTMLSelectElement>) => void }) {
  return <select className="field" value={value} onChange={onChange} title={tr("Analyse est comprise dans le plan Pro")}>{PLANS.map(([v, l]) => <option key={v} value={v}>{tr(l)}</option>)}</select>
}

function AccountForm({ init, waitlistId, onCreated, onCancel }: { init?: { name: string; email: string }; waitlistId?: number; onCreated: (s: Sent) => void; onCancel?: () => void }) {
  const { toast, me } = useApp()
  const [f, setF] = useState({ name: init?.name ?? '', email: init?.email ?? '', username: suggestUsername(init?.name ?? '', init?.email ?? ''), plan: 'pro' })
  const [touched, setTouched] = useState(false)
  const [busy, setBusy] = useState(false)
  const up = (k: keyof typeof f) => (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>) => {
    const v = { ...f, [k]: e.target.value }
    if (k === 'username') setTouched(true)
    else if (!touched && (k === 'name' || k === 'email')) v.username = suggestUsername(v.name, v.email)
    setF(v)
  }
  return <form className="stack" style={{ marginTop: 10 }} onSubmit={async e => {
    e.preventDefault(); setBusy(true)
    try { const r = await api.post('/api/admin/accounts', { ...f, waitlist_id: waitlistId }); onCreated(r); toast(r.mailed ? tr("Compte créé : e-mail d’activation envoyé") : tr("Compte créé : copiez le lien d’activation")) } catch (er: any) { toast(er.message, true) } finally { setBusy(false) }
  }}>
    <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
      <label className="label" style={{ flex: '1 1 180px' }}>{tr("Nom affiché")}<input className="field" required maxLength={80} value={f.name} onChange={up('name')} /></label>
      <label className="label" style={{ flex: '1 1 220px' }}>E-mail<input className="field" type="email" required maxLength={200} value={f.email} onChange={up('email')} /></label>
    </div>
    <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
      <label className="label" style={{ flex: '1 1 180px' }}>{tr("Identifiant")}<input className="field mono" required minLength={3} maxLength={32} pattern="[a-zA-Z0-9._\-]+" title={tr("Lettres sans accent, chiffres, points, tirets")} autoCapitalize="off" spellCheck={false} value={f.username} onChange={up('username')} /></label>
      {me?.admin && <label className="label" style={{ flex: '1 1 160px' }}>{tr("Plan")}<PlanSelect value={f.plan} onChange={up('plan')} /></label>}
    </div>
    <div className="row" style={{ gap: 8 }}>
      {onCancel && <button type="button" className="btn" onClick={onCancel}>{tr("Annuler")}</button>}
      <button className="btn pri" disabled={busy}><UserPlus size={16} />{tr("Créer le compte")}</button>
    </div>
  </form>
}

/** Barres par jour (#68) : une barre par jour, le dernier jour en couleur ; une date sur quelques barres seulement. */
function Barres({ points, cle, titre, sous }: { points: any[]; cle: string; titre: string; sous: string }) {
  const max = Math.max(1, ...points.map(p => p[cle]))
  const total = points.reduce((s, p) => s + p[cle], 0)
  const pas = Math.ceil(points.length / 8)
  return <section className="card"><CardHead title={titre} sub={sous} />
    <div className="small muted" style={{ marginTop: -4 }}>{tr("Total sur la période : {0}", [n(total)])}</div>
    <div className="minibars" style={{ gap: points.length > 40 ? 1 : 4 }}>{points.map((d, i) => <div key={d.day} title={`${frDate(d.day)} : ${d[cle]}`}>
      <span style={{ height: `${(d[cle] / max) * 100}%` }} /><em style={{ visibility: (i % pas === 0 && points.length - 1 - i >= pas / 2) || i === points.length - 1 ? 'visible' : 'hidden' }}>{frDate(d.day).replace('.', '')}</em></div>)}</div>
  </section>
}

/** Stockage des fichiers (#598) : photos de l'île, miniatures, captures des scénarios, assets. « Tester » écrit, relit
 * et supprime un fichier d'essai dans le bucket. */
function Stockage({ ok, manque }: { ok: boolean; manque: number | null }) {
  const [essai, setEssai] = useState<{ ok: boolean; message: string } | null>(null)
  const [occupe, setOccupe] = useState(false)
  const tester = async () => {
    setOccupe(true)
    try { setEssai(await api.post('/api/admin/stockage/test', {})) } catch (e: any) { setEssai({ ok: false, message: e.message }) }
    setOccupe(false)
  }
  return <div className="li" style={{ flexWrap: 'wrap' }}>
    <span style={{ flex: 1 }}>{tr("Stockage des fichiers (photos, miniatures, assets)")}</span>
    {ok ? <span className="badge b-g">{tr("Configuré")}</span> : <span className="badge" title={tr("Variables POP_S3_ENDPOINT, POP_S3_BUCKET, POP_S3_KEY_ID, POP_S3_SECRET")}>{tr("Non configuré")}</span>}
    <button className="btn" disabled={occupe} onClick={tester}>{occupe ? tr("Essai…") : tr("Tester")}</button>
    {!ok && manque && <span className="small muted" style={{ flexBasis: '100%' }}>{tr("Dernier échec faute de stockage : {0}", [ago(new Date(manque * 1000).toISOString().replace('T', ' ').slice(0, 19))])}</span>}
    {essai && <span className={'small' + (essai.ok ? '' : ' err')} role="status" style={{ flexBasis: '100%' }}>{tx(essai.message)}</span>}
  </div>
}

function Overview() {
  const [jours, setJours] = useState<30 | 90>(30)
  const { data } = useLoad<any>(`/api/admin/overview?days=${jours}`, [jours])
  if (!data) return null
  const s = data.stats
  const hist = s.plans_history as any[]
  const evol = (k: string) => hist.length > 1 ? hist[hist.length - 1][k] - hist[0][k] : null
  const signe = (v: number | null) => v === null ? '' : ' · ' + tr("{0} sur la période", [(v > 0 ? '+' : '') + v])
  return <>
    <div className="tiles">
      <div className="card"><div className="lab">{tr("Demandes en attente")}</div><div className="num">{n(data.waitlist.pending)}</div><div className="muted">{tr("{0} comptes créés", [n(data.waitlist.registered)])}</div></div>
      <div className="card"><div className="lab">{tr("Utilisateurs")}</div><div className="num">{n(data.users)}</div><div className="muted">{tr("+{0} cette semaine · {1} actifs sur 7 j", [n(data.users_7d), n(data.active_7d)])}</div></div>
      <div className="card"><div className="lab">{tr("Studios et maps")}</div><div className="num">{n(data.studios)}</div><div className="muted">{n(data.maps)} maps</div></div>
      <div className="card"><div className="lab">{tr("Tâches")}</div><div className="num">{n(data.tasks)}</div><div className="muted">{tr("{0} finies sur 7 j", [n(data.tasks_done_7d)])}</div></div>
    </div>
    <div className="row" style={{ justifyContent: 'space-between', flexWrap: 'wrap', gap: 10 }}>
      <b style={{ fontWeight: 500 }}>{tr("Activité par jour")}</b>
      <div className="tabs" role="tablist">{([30, 90] as const).map(j => <button key={j} role="tab" aria-selected={jours === j} className={jours === j ? 'on' : ''} onClick={() => setJours(j)}>{tr("{0} jours", [j])}</button>)}</div>
    </div>
    <div className="grid2">
      <Barres points={s.daily} cle="signups" titre={tr("Inscriptions")} sous={tr("Comptes créés par jour")} />
      <Barres points={s.daily} cle="active" titre={tr("Comptes actifs")} sous={tr("Connectés ou actifs (tâches, pages, UEFN) ce jour-là")} />
      <Barres points={s.daily} cle="requests" titre={tr("Demandes d’accès")} sous={tr("Liste d’attente, par jour")} />
      <section className="card"><CardHead title={tr("Abonnements")} sub={tr("Comptes par plan aujourd’hui, avec l’évolution depuis le début de la période suivie")} />
        <div className="list">
          <div className="li"><span style={{ flex: 1 }}>{tr("Gratuit")}</span><b style={{ fontWeight: 500 }}>{n(s.plans.starter)}</b><span className="small muted">{signe(evol('starter'))}</span></div>
          <div className="li"><span style={{ flex: 1 }}>Forge Pro</span><b style={{ fontWeight: 500 }}>{n(s.plans.pro)}</b><span className="small muted">{signe(evol('pro'))}</span></div>
          <div className="li"><span style={{ flex: 1 }}>{tr("Essais Pro en cours")}</span><b style={{ fontWeight: 500 }}>{n(s.plans.trials)}</b><span className="small muted">{signe(evol('trials'))}</span></div>
        </div>
        {hist.length <= 1 && <p className="small muted" style={{ marginBottom: 0 }}>{tr("L’évolution apparaît à partir du deuxième jour de suivi.")}</p>}
      </section>
    </div>
    <div className="grid2">
      <section className="card"><CardHead title={tr("Plateforme")} />
        <div className="list">
          <div className="li"><span style={{ flex: 1 }}>{tr("Relais UEFN en ligne")}</span><b style={{ fontWeight: 500 }}>{n(data.relays_online)}</b></div>
          <div className="li"><span style={{ flex: 1 }}>{tr("IA connectées actives (7 j)")}</span><b style={{ fontWeight: 500 }}>{n(data.ai_tokens_active)}</b></div>
          <div className="li"><span style={{ flex: 1 }}>{tr("Envoi d’e-mails")}</span>{data.mail ? <span className="badge b-g">{tr("Configuré")}</span> : <span className="badge" title={tr("Variables POP_SMTP_HOST, POP_SMTP_USER, POP_SMTP_PASS, POP_SMTP_FROM")}>{tr("Non configuré")}</span>}</div>
          <Stockage ok={data.stockage} manque={data.stockage_manque} />
          <div className="li"><span style={{ flex: 1 }}>{tr("Comptes")}</span>{data.open_signup ? <span className="badge b-o">{tr("Inscriptions ouvertes à tous (POP_OPEN_SIGNUP=1)")}</span> : <span className="badge">{tr("Créés par l’administrateur")}</span>}</div>
        </div>
      </section>
    </div>
  </>
}

/** Nouveautés de POP Forge (#885) : nombre d'adresses qui ont coché la case, et export CSV (administrateurs seulement). */
function NewsConsents() {
  const { toast } = useApp()
  const { data } = useLoad<{ count: number; text_version: string }>('/api/admin/nouveautes')
  const [busy, setBusy] = useState(false)
  const exporter = async () => {
    setBusy(true)
    try {
      const csv = await api.get<string>('/api/admin/nouveautes.csv')
      const url = URL.createObjectURL(new Blob(['﻿' + csv.replace(/^﻿/, '')], { type: 'text/csv;charset=utf-8' }))
      const a = document.createElement('a'); a.href = url; a.download = 'pop-nouveautes.csv'; a.click()
      setTimeout(() => URL.revokeObjectURL(url), 1000)
    } catch (e: any) { toast(e.message, true) } finally { setBusy(false) }
  }
  if (!data) return null
  return <section className="card row" style={{ justifyContent: 'space-between', gap: 12, flexWrap: 'wrap', marginBottom: 14 }}>
    <div style={{ minWidth: 0 }}>
      <b style={{ fontWeight: 500 }}>{tr("Nouveautés de POP Forge : {0} adresse(s)", [data.count])}</b>
      <div className="small muted">{tr("Personnes qui ont coché « recevoir les nouveautés » (texte du {0}). Chaque ligne de l’export contient son lien de désinscription, à mettre dans chaque e-mail.", [data.text_version])}</div>
    </div>
    <button className="btn" disabled={busy || data.count === 0} onClick={exporter}><Download size={15} />{tr("Exporter en CSV")}</button>
  </section>
}

function Waitlist() {
  const { toast, reload: reloadMe, me } = useApp()
  const [status, setStatus] = useState('pending')
  const { data, reload } = useLoad<any[]>(`/api/admin/waitlist?status=${status}`, [status])
  const [open, setOpen] = useState<number | null>(null)
  const [creds, setCreds] = useState<Record<number, Sent>>({})
  const act = async (fn: () => Promise<any>, msg: string) => { try { await fn(); toast(msg); reload(); reloadMe() } catch (e: any) { toast(e.message, true) } }
  return <section className="card">
    <div className="row" style={{ gap: 8, flexWrap: 'wrap', marginBottom: 14 }}>
      {[['pending', tr("En attente")], ['registered', tr("Compte créé")], ['refused', tr("Refusées")], ['all', tr("Toutes")]].map(([k, l]) => <button key={k} className={'chip' + (status === k ? ' on' : '')} style={{ height: 32 }} onClick={() => setStatus(k)}>{l}</button>)}
    </div>
    {!data ? null : data.length === 0 ? <Empty text={status === 'pending' ? tr("Aucune demande en attente.") : tr("Rien ici.")} /> :
      <div style={{ display: 'grid', gap: 10 }}>{data.map(w => <div key={w.id} className="adm-req">
        <div className="row" style={{ justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
          <div style={{ minWidth: 0 }}>
            <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}><b style={{ fontWeight: 500, fontSize: 16 }}>{w.name}</b><span className="small muted">{w.email}</span>{w.activation_pending ? <span className="badge b-o">{tr("En attente d’activation")}</span> : <span className={'badge ' + STATUS[w.status][1]}>{STATUS[w.status][0]}</span>}</div>
            <div className="small muted" style={{ marginTop: 2 }}>{tr("{0} · demandé {1}{2}", [[w.studio && tr("Studio {0}", [w.studio]), w.team && tr("Équipe : {0}", [w.team]), w.experience].filter(Boolean).join(' · '), ago(w.created_at), w.decided_by ? tr(" · traité par {0}", [w.decided_by]) : ''])}</div>
          </div>
          <div className="row" style={{ gap: 6 }}>
            {w.status !== 'registered' && !w.activation_pending && !creds[w.id] && <button className="btn pri" style={{ height: 34 }} onClick={() => setOpen(open === w.id ? null : w.id)}><Check size={15} />{tr("Accepter et créer le compte")}</button>}
            {w.status === 'pending' && <button className="btn" style={{ height: 34 }} onClick={() => act(() => api.post(`/api/admin/waitlist/${w.id}/refuse`), tr("Demande refusée"))}><X size={15} />{tr("Refuser")}</button>}
            {(w.status === 'refused' || w.status === 'approved') && <button className="iconbtn" data-tip={tr("Remettre en attente")} aria-label={tr("Remettre en attente")} onClick={() => act(() => api.post(`/api/admin/waitlist/${w.id}/reopen`), tr("Remise en attente"))}><RotateCcw size={16} /></button>}
            {me?.admin && <button className="iconbtn" data-tip={tr("Supprimer la demande")} aria-label={tr("Supprimer la demande")} onClick={() => { if (confirm(tr("Supprimer la demande de {0} ?", [w.name]))) act(() => api.del(`/api/admin/waitlist/${w.id}`), tr("Demande supprimée")) }}><Trash2 size={16} /></button>}
          </div>
        </div>
        {w.links && <p className="small" style={{ margin: '8px 0 0' }}><span className="muted">{tr("Maps / réseaux :")}{' '}</span>{w.links}</p>}
        {w.message && <p style={{ margin: '8px 0 0', whiteSpace: 'pre-wrap' }}>{w.message}</p>}
        <input className="field small" style={{ marginTop: 10, height: 32, width: '100%' }} placeholder={tr("Note interne (visible seulement par les admins et modérateurs)")} defaultValue={w.note}
          onBlur={e => { if (e.target.value !== w.note) api.post(`/api/admin/waitlist/${w.id}/note`, { note: e.target.value }).then(() => toast(tr("Note enregistrée"))).catch(er => toast(er.message, true)) }} />
        {open === w.id && !creds[w.id] && <AccountForm init={{ name: w.name, email: w.email }} waitlistId={w.id} onCancel={() => setOpen(null)} onCreated={c => { w.activation_pending = true; setCreds(x => ({ ...x, [w.id]: c })); setOpen(null); reloadMe() }} />}
        {creds[w.id] && <ActivationBox s={creds[w.id]} onClose={() => { setCreds(x => { const y = { ...x }; delete y[w.id]; return y }); reload() }} />}
      </div>)}</div>}
  </section>
}

function CreateAccount() {
  const [res, setRes] = useState<Sent | null>(null)
  const [k, setK] = useState(0)
  return <section className="card">
    <CardHead title={tr("Créer un compte bêta")} sub={tr("Pour donner un accès sans demande sur la liste d’attente. La personne reçoit un e-mail d’activation et choisit elle-même son mot de passe.")} />
    {res ? <ActivationBox s={res} onClose={() => { setRes(null); setK(k + 1) }} /> : <AccountForm key={k} onCreated={setRes} />}
  </section>
}

/** Heure locale d'une date SQLite en UTC (« 2026-11-19 14:05:00 » → « 15:05 »). */
const hhmm = (d: string) => new Date(d.replace(' ', 'T') + 'Z').toLocaleTimeString(LOCALE, { hour: '2-digit', minute: '2-digit' })

/** Lien de nouveau mot de passe (2 heures, une seule fois) à transmettre à la personne. */
function ResetLinkBox({ r, onClose }: { r: { link: string; mailed: boolean; email: string }; onClose: () => void }) {
  const { toast } = useApp()
  return <div className="b-callout small" style={{ display: 'grid', gap: 8, marginBottom: 12 }}>
    <div className="row" style={{ justifyContent: 'space-between', gap: 8 }}>
      <span>{r.mailed ? <><Mail size={14} style={{ verticalAlign: -2 }} /> {tr("E-mail envoyé à {0}. Le lien est aussi ici (valable 2 heures, une seule fois) :", [r.email])}</> : tr("L’envoi d’e-mails n’est pas configuré : envoyez ce lien à {0} (valable 2 heures, une seule fois).", [r.email])}</span>
      <button className="iconbtn" aria-label={tr("Fermer")} onClick={onClose}><X size={16} /></button>
    </div>
    <div className="row" style={{ gap: 8 }}><input className="field mono" readOnly value={r.link} style={{ flex: 1, height: 34, fontSize: 12.5 }} onFocus={e => e.target.select()} />
      <button className="btn" style={{ height: 34 }} onClick={() => { navigator.clipboard?.writeText(r.link); toast(tr("Lien copié")) }}><Copy size={14} />{tr("Copier")}</button></div>
  </div>
}

/** Suppression d'un compte : ce que deviennent ses studios, puis l'adresse e-mail à retaper. */
function DeleteUser({ u, onClose, onDone }: { u: any; onClose: () => void; onDone: () => void }) {
  const { toast } = useApp()
  const { data: plan } = useLoad<any>(`/api/admin/users/${u.id}/deletion`)
  const [confirm, setConfirm] = useState('')
  const ok = confirm.trim().toLowerCase() === u.email.toLowerCase()
  return <Modal onClose={onClose} label={tr("Supprimer le compte de {0}", [u.name])}>
    <div className="row" style={{ justifyContent: 'space-between' }}><h2 style={{ margin: 0, fontWeight: 500, fontSize: 20 }}>{tr("Supprimer le compte de {0}", [u.name])}</h2><button className="iconbtn" aria-label={tr("Fermer")} onClick={onClose}><X size={18} /></button></div>
    <p className="small" style={{ margin: '12px 0' }}>{tr("La suppression est définitive : la personne est déconnectée et ne pourra plus se connecter avec {0}.", [u.email])}</p>
    {plan && <div className="b-callout small" style={{ display: 'grid', gap: 6 }}>
      {plan.delete.length === 0 && plan.transfer.length === 0 && <span>{tr("Ce compte n’est propriétaire d’aucun studio.")}</span>}
      {plan.delete.length > 0 && <span>{tr("Studios supprimés avec le compte (aucun autre membre) : {0}", [plan.delete.join(', ')])}</span>}
      {plan.transfer.map((t: any) => <span key={t.studio}>{tr("Le studio {0} est transféré à {1}, qui en devient propriétaire.", [t.studio, t.to])}</span>)}
    </div>}
    <form className="stack" style={{ marginTop: 14 }} onSubmit={async e => { e.preventDefault(); if (!ok) return; try { await api.del(`/api/admin/users/${u.id}`, { confirm }); toast(tr("Compte supprimé")); onDone() } catch (er: any) { toast(er.message, true) } }}>
      <label className="label">{tr("Tapez l’adresse e-mail du compte pour confirmer")}<input className="field" autoFocus autoComplete="off" placeholder={u.email} value={confirm} onChange={e => setConfirm(e.target.value)} /></label>
      <button className="btn danger" disabled={!ok || !plan}><Trash2 size={15} />{tr("Supprimer définitivement")}</button>
    </form>
  </Modal>
}

/** Fiche d'un compte (#39) : studios et rôles, état, derniers événements du journal de sécurité. */
function FicheCompte({ id, onClose }: { id: number; onClose: () => void }) {
  const { data } = useLoad<any>(`/api/admin/users/${id}/card`, [id])
  return <Modal onClose={onClose} label={tr("Fiche du compte")}>
    {!data ? <p className="muted">{tr("Chargement…")}</p> : <div className="stack" style={{ gap: 12 }}>
      <div><h2 style={{ margin: 0, fontWeight: 400 }}>{data.name}</h2><span className="small muted">{data.email} · {tr("inscrit le {0}", [frDate(data.created_at)])} · {data.last_seen ? tr("vu {0}", [ago(data.last_seen)]) : tr("jamais vu")}</span></div>
      <div className="row" style={{ gap: 6, flexWrap: 'wrap' }}>
        {data.is_admin && <span className="badge b-v">{data.env_admin ? tr("Admin du serveur") : tr("Admin")}</span>}
        {data.is_moderator && <span className="badge b-g">{tr("Modérateur")}</span>}
        <span className="badge">{data.two_factor ? tr("Double authentification : oui") : tr("Double authentification : non")}</span>
        {data.locked_until && <span className="badge b-o">{tr("Bloqué jusqu’à {0}", [hhmm(data.locked_until)])}</span>}
        {data.disabled && <span className="badge b-r">{tr("Désactivé")}</span>}
        <span className="badge">{tr("{0} session(s) ouverte(s)", [data.active_sessions])}</span>
      </div>
      {data.env_admin && <p className="small muted" style={{ margin: 0 }}>{tr("Défini sur le serveur (POP_ADMIN_EMAILS), non modifiable ici.")}</p>}
      <div><b style={{ fontWeight: 500 }}>{tr("Studios")}</b>
        {data.studios.length === 0 ? <p className="small muted">{tr("Aucun studio.")}</p> : <ul style={{ margin: '6px 0 0', paddingLeft: 20 }}>{data.studios.map((s: any) => <li key={s.id}>{s.name} <span className="small muted">· {s.role}</span></li>)}</ul>}</div>
      <div><b style={{ fontWeight: 500 }}>{tr("Derniers événements")}</b>
        {data.events.length === 0 ? <p className="small muted">{tr("Aucun événement.")}</p> : <table className="tbl" style={{ marginTop: 6 }}><tbody>{data.events.map((e: any, i: number) => <tr key={i}><td className="small muted">{frDate(e.at)} {hhmm(e.at)}</td><td className="small">{actionLabel(e.action)}</td><td className="small muted">{e.detail}</td></tr>)}</tbody></table>}</div>
      <div className="row" style={{ justifyContent: 'flex-end' }}><button className="btn" onClick={onClose}>{tr("Fermer")}</button></div>
    </div>}
  </Modal>
}

function Users() {
  const { toast, me } = useApp()
  // Un modérateur (#65) voit les comptes et dépanne les comptes ordinaires : débloquer, lien de mot de passe.
  const admin = !!me?.admin
  const { data, reload } = useLoad<any[]>('/api/admin/users')
  const [q, setQ] = useState('')
  const [cred, setCred] = useState<Cred | null>(null)
  const [link, setLink] = useState<any>(null)
  const [sent, setSent] = useState<Sent | null>(null)
  const [del, setDel] = useState<any>(null)
  const [filtre, setFiltre] = useState('')
  const [fiche, setFiche] = useState<number | null>(null)
  const run = async (fn: () => Promise<any>, msg: string) => { try { await fn(); toast(msg); reload() } catch (e: any) { toast(e.message, true) } }
  const set = async (id: number, patch: any, msg: string) => { try { await api.post(`/api/admin/users/${id}`, patch); toast(msg); reload() } catch (e: any) { toast(e.message, true) } }
  const list = (data ?? []).filter(u => !q || (u.name + ' ' + u.email + ' ' + (u.username ?? '')).toLowerCase().includes(q.toLowerCase()))
    .filter(u => filtre === 'admins' ? u.is_admin : filtre === 'desactives' ? u.disabled : filtre === 'bloques' ? !!u.locked_until : true)
  return <section className="card">
    <CardHead title={tr("Utilisateurs")} sub={data ? `${data.length} comptes` : ''}><input className="field" style={{ height: 34, width: 220 }} placeholder={tr("Chercher (nom, e-mail)")} value={q} onChange={e => setQ(e.target.value)} />
      <select className="field" style={{ height: 34, width: 'auto' }} aria-label={tr("Filtrer")} value={filtre} onChange={e => setFiltre(e.target.value)}>
        <option value="">{tr("Tous")}</option><option value="admins">{tr("Admins")}</option><option value="desactives">{tr("Désactivés")}</option><option value="bloques">{tr("Bloqués")}</option>
      </select></CardHead>
    {fiche && <FicheCompte id={fiche} onClose={() => setFiche(null)} />}
    {cred && <CredBox c={cred} onClose={() => setCred(null)} />}
    {link && <ResetLinkBox r={link} onClose={() => setLink(null)} />}
    {sent && <ActivationBox s={sent} onClose={() => setSent(null)} />}
    <div style={{ overflowX: 'auto' }}><table className="tbl"><thead><tr><th>{tr("Nom")}</th><th>{tr("Identifiant")}</th><th>E-mail</th><th>{tr("Inscrit")}</th><th>Vu</th><th>{tr("Studios")}</th><th>{tr("Tâches faites")}</th><th>{tr("Plan")}</th><th>{tr("Rôle")}</th><th /></tr></thead>
      <tbody>{list.map(u => <tr key={u.id} style={{ opacity: u.disabled ? 0.5 : 1 }}>
        <td><button className="linkbtn" style={{ padding: 0, fontWeight: 500 }} onClick={() => setFiche(u.id)}>{u.name}</button>{u.me && <span className="small muted"> {tr("(vous)")}</span>}{u.must_change && <span className="badge b-o" style={{ marginLeft: 6 }} title={tr("N’a pas encore choisi son mot de passe")}>{tr("Mot de passe provisoire")}</span>}{u.activation_pending && <span className="badge b-o" style={{ marginLeft: 6 }} title={u.activation_sent_at ? tr("Lien envoyé le {0}", [frDate(u.activation_sent_at)]) : undefined}>{tr("En attente d’activation")}</span>}{u.activation_pending && u.activation_sent_at && <div className="small muted">{tr("Lien envoyé {0}", [ago(u.activation_sent_at)])}</div>}</td><td className="small mono">{u.username ?? '—'}</td><td className="small">{u.email}</td>
        <td className="small muted">{frDate(u.created_at)}</td><td className="small muted">{u.last_seen ? ago(u.last_seen) : '—'}</td>
        <td>{u.studios}</td><td>{u.tasks_done}</td>
        <td>{!admin ? <span className="small">{u.plan === 'pro' ? 'Forge Pro' : tr("Gratuit")}</span> : <PlanSelect value={u.plan ?? 'starter'} onChange={async e => { try { await api.post(`/api/admin/users/${u.id}/plan`, { plan: e.target.value }); toast(tr("Plan mis à jour")); reload() } catch (er: any) { toast(er.message, true) } }} />}</td>
        <td><div className="row" style={{ gap: 4, flexWrap: 'wrap' }}>{u.env_admin ? <span className="badge b-v" title={tr("Défini sur le serveur (POP_ADMIN_EMAILS), non modifiable ici")}>{tr("Admin du serveur")}</span> : admin && !u.me
          ? <select className="field" style={{ width: 'auto' }} aria-label={tr("Rôle de {0}", [u.name])} value={roleOf(u)} onChange={e => { const r = e.target.value; if (confirm(tr(ROLE_ASK[r], [u.name]))) set(u.id, { is_admin: r === 'admin', is_moderator: r === 'moderator' }, tr("Rôle mis à jour")); else e.target.value = roleOf(u) }}>{ROLES.map(([v, l]) => <option key={v} value={v}>{tr(l)}</option>)}</select>
          : u.is_admin ? <span className="badge b-v">{tr("Admin")}</span> : u.is_moderator ? <span className="badge b-g">{tr("Modérateur")}</span> : <span className="badge">{tr("Utilisateur")}</span>}
          {u.disabled && <span className="badge b-r">{tr("Désactivé")}</span>}
          {u.locked_until && <span className="badge b-o" title={tr("Trop de mots de passe faux")}>{tr("Bloqué jusqu’à {0}", [hhmm(u.locked_until)])}</span>}</div></td>
        <td>{!u.me && (admin || !(u.is_admin || u.is_moderator)) && <div className="row" style={{ gap: 4, justifyContent: 'flex-end' }}>
          {admin && u.activation_pending && <button className="btn" style={{ height: 32 }} title={tr("Nouveau lien d’activation : l’ancien ne marchera plus")} onClick={async () => { try { const r = await api.post(`/api/admin/users/${u.id}/activation`); setSent({ ...r, username: u.username }); toast(r.mailed ? tr("Lien renvoyé par e-mail") : tr("Lien créé : copiez-le")); reload() } catch (e: any) { toast(e.message, true) } }}><Mail size={15} />{tr("Renvoyer le lien")}</button>}
          <button className="iconbtn" data-tip={tr("Déconnecter partout")} aria-label={tr("Déconnecter partout")} onClick={() => { if (confirm(tr("Déconnecter {0} sur tous ses appareils ? Ses IA connectées devront aussi être reconnectées. Son compte reste actif.", [u.name]))) run(() => api.post(`/api/admin/users/${u.id}/logout`), tr("Déconnecté partout")) }}><LogOut size={16} /></button>
          {u.locked_until && <button className="iconbtn" data-tip={tr("Débloquer")} aria-label={tr("Débloquer")} onClick={() => run(() => api.post(`/api/admin/users/${u.id}/unlock`), tr("Compte débloqué"))}><LockOpen size={16} /></button>}
          <button className="iconbtn" data-tip={tr("Lien de nouveau mot de passe")} aria-label={tr("Lien de nouveau mot de passe")} onClick={async () => { try { const r = await api.post(`/api/admin/users/${u.id}/reset-link`); setLink(r); toast(r.mailed ? tr("Lien envoyé par e-mail") : tr("Lien créé : copiez-le")) } catch (e: any) { toast(e.message, true) } }}><Link2 size={16} /></button>
          {admin && !u.activation_pending && <button className="iconbtn" data-tip={tr("Nouveau mot de passe provisoire")} aria-label={tr("Nouveau mot de passe provisoire")} onClick={async () => { if (!confirm(tr("Donner un nouveau mot de passe provisoire à {0} ? Son mot de passe actuel ne marchera plus et il sera déconnecté.", [u.name]))) return; try { const r = await api.post(`/api/admin/users/${u.id}/password`); setCred({ ...r, name: u.name }); reload() } catch (e: any) { toast(e.message, true) } }}><KeyRound size={16} /></button>}
          {admin && <>
          <button className="iconbtn" data-tip={u.disabled ? tr("Réactiver") : tr("Désactiver le compte")} aria-label={u.disabled ? tr("Réactiver") : tr("Désactiver le compte")} onClick={() => { if (confirm(u.disabled ? tr("Réactiver le compte de {0} ?", [u.name]) : tr("Désactiver le compte de {0} ? Il sera déconnecté et ne pourra plus se connecter.", [u.name]))) set(u.id, { disabled: !u.disabled }, u.disabled ? tr("Compte réactivé") : tr("Compte désactivé")) }}><Ban size={16} /></button>
          <button className="iconbtn" data-tip={tr("Supprimer le compte")} aria-label={tr("Supprimer le compte")} onClick={() => setDel(u)}><Trash2 size={16} /></button>
          </>}
        </div>}</td>
      </tr>)}</tbody></table></div>
    {del && <DeleteUser u={del} onClose={() => setDel(null)} onDone={() => { setDel(null); reload() }} />}
  </section>
}

function Audit() {
  const { data } = useLoad<any[]>('/api/admin/audit')
  return <section className="card"><CardHead title={tr("Journal de sécurité")} sub={tr("Connexions, échecs, blocages et actions d’administration (300 derniers événements).")} />
    {!data ? null : data.length === 0 ? <Empty text={tr("Rien pour l’instant.")} /> :
      <div style={{ overflowX: 'auto' }}><table className="tbl"><thead><tr><th>{tr("Quand")}</th><th>{tr("Qui")}</th><th>{tr("Événement")}</th><th>{tr("Détail")}</th><th>{tr("Adresse IP")}</th></tr></thead>
        <tbody>{data.map((e, i) => <tr key={i}><td className="small muted">{ago(e.at)}</td><td>{e.who ?? '—'}</td><td className={/échou|faux|(?<!dé)bloqué|refus/.test(e.action) ? 'err' : ''}>{actionLabel(e.action)}</td><td className="small">{e.detail}</td><td className="small mono">{e.ip || '—'}</td></tr>)}</tbody></table></div>}
  </section>
}

/** Journal des actions des admins et modérateurs (#66) : qui a fait quoi, sur quel compte, quand ; filtres et pages. */
function Journal() {
  const [who, setWho] = useState('')
  const [type, setType] = useState('')
  const [page, setPage] = useState(1)
  const { data } = useLoad<any>(`/api/admin/journal?page=${page}${who ? `&who=${who}` : ''}${type ? `&type=${type}` : ''}`, [who, type, page])
  const heure = (at: string) => new Date(at.replace(' ', 'T') + 'Z').toLocaleString(LOCALE, { dateStyle: 'short', timeStyle: 'short' })
  return <section className="card"><CardHead title={tr("Journal des actions")} sub={tr("Ce que les administrateurs et modérateurs ont fait : liste d’attente, comptes, annonces. Le plus récent en haut.")} />
    <div className="row" style={{ flexWrap: 'wrap', gap: 10, marginBottom: 12 }}>
      <label className="label" style={{ minWidth: 200 }}>{tr("Auteur")}<select className="field" value={who} onChange={e => { setWho(e.target.value); setPage(1) }}>
        <option value="">{tr("Tout le monde")}</option>{data?.authors.map((a: any) => <option key={a.id} value={a.id}>{a.name}</option>)}</select></label>
      <label className="label" style={{ minWidth: 200 }}>{tr("Type d’action")}<select className="field" value={type} onChange={e => { setType(e.target.value); setPage(1) }}>
        <option value="">{tr("Toutes")}</option>{data?.types.map((t: any) => <option key={t.key} value={t.key}>{tr(t.label)}</option>)}</select></label>
    </div>
    {!data ? null : data.rows.length === 0 ? <Empty text={tr("Aucune action pour ce choix.")} /> :
      <div style={{ overflowX: 'auto' }}><table className="tbl"><thead><tr><th>{tr("Date et heure")}</th><th>{tr("Auteur")}</th><th>{tr("Action")}</th><th>{tr("Compte ou demande visé")}</th></tr></thead>
        <tbody>{data.rows.map((r: any) => <tr key={r.id}><td className="small" style={{ whiteSpace: 'nowrap' }}>{heure(r.at)}</td><td>{r.who ?? '—'}</td><td>{tr(r.label)}</td><td className="small">{r.target || '—'}</td></tr>)}</tbody></table></div>}
    {data && (page > 1 || data.more) && <div className="row" style={{ justifyContent: 'flex-end', marginTop: 10 }}>
      <button className="btn" disabled={page <= 1} onClick={() => setPage(p => p - 1)}>{tr("Plus récentes")}</button>
      <span className="small muted">{tr("Page {0}", [page])}</span>
      <button className="btn" disabled={!data.more} onClick={() => setPage(p => p + 1)}>{tr("Plus anciennes")}</button>
    </div>}
  </section>
}

/** Accès à l'administration : confirmer son mot de passe (valable 30 minutes). */
function Gate({ code, msg, onOk }: { code: string; msg: string; onOk: () => void }) {
  const { toast } = useApp()
  const [password, setPassword] = useState('')
  return <section className="card" style={{ maxWidth: 520 }}>
    <div className="row" style={{ gap: 10, marginBottom: 8 }}><Lock size={22} style={{ color: 'var(--to)' }} /><b style={{ fontWeight: 500, fontSize: 17 }}>{tr("Accès protégé")}</b></div>
    <p style={{ marginTop: 0 }}>{msg}</p>
    {code === 'sudo' && <form className="stack" onSubmit={async e => { e.preventDefault(); try { await api.post('/api/admin/unlock', { password }); onOk() } catch (er: any) { toast(er.message, true) } }}>
      <label className="label">{tr("Mot de passe")}<input className="field" type="password" required autoFocus autoComplete="current-password" value={password} onChange={e => setPassword(e.target.value)} /></label>
      <button className="btn pri"><Lock size={15} />{tr("Déverrouiller pour 30 minutes")}</button>
    </form>}
  </section>
}

export default function Admin() {
  const { me } = useApp()
  // Modérateur (#65) : seulement la liste d'attente et les utilisateurs.
  const staff = !!(me?.admin || me?.moderator)
  const mod = staff && !me?.admin
  // Section ouverte (#988) : dans l'adresse (/admin?onglet=…), choisie depuis la barre latérale.
  const [sp] = useSearchParams()
  const permis = ongletsAdmin(mod).map(([k]) => k)
  const demande = sp.get('onglet') as Onglet | null
  const tab: Onglet = demande && permis.includes(demande) ? demande : (mod || me?.admin_pending ? 'waitlist' : 'overview')
  const [gate, setGate] = useState<{ code: string; msg: string } | null | 'ok'>(null)
  const check = () => api.get(mod ? '/api/admin/waitlist?status=pending' : '/api/admin/overview').then(() => setGate('ok')).catch((e: any) => setGate({ code: e.code ?? 'forbidden', msg: e.message }))
  useEffect(() => { if (staff) check() }, [staff])
  if (!me || !staff) return <main className="content"><PageHead title={tr("Administration")} help={tr("Réservé aux administrateurs de POP.")} /><section className="card"><Empty text={tr("Vous n’avez pas accès à cette page.")} /></section></main>
  return <main className="content">
    <PageHead title={tr("Administration")} help={tr("Gérer la plateforme POP : demandes d’accès à la bêta, comptes des bêta-testeurs et utilisateurs.")}>
      {gate === 'ok' && <button className="btn" onClick={async () => { await api.post('/api/admin/lock'); setGate(null); check() }}><Lock size={15} />{tr("Verrouiller")}</button>}
    </PageHead>
    {gate === null ? null : gate !== 'ok' ? <Gate code={gate.code} msg={gate.msg} onOk={() => { setGate(null); check() }} /> : <>
      {tab === 'overview' && <Overview />}
      {tab === 'waitlist' && <>{me.admin && <NewsConsents />}<Waitlist /></>}
      {tab === 'create' && <CreateAccount />}
      {tab === 'users' && <Users />}
      {tab === 'ia' && <Learning />}
      {tab === 'audit' && <Audit />}
      {tab === 'journal' && <Journal />}
      {tab === 'announce' && <AnnounceAdmin />}
      {tab === 'promos' && <CodesPromo />}
      {tab === 'miniatures' && <BibliothequeMiniature />}
    </>}
  </main>
}

const LEGAL_FIELDS: [string, string, string][] = [
  ['editor_name', tr("Nom ou raison sociale de l’éditeur"), tr("Ex. POP SAS, ou votre nom si micro-entreprise")],
  ['editor_form', tr("Forme juridique"), tr("Ex. SAS, SASU, micro-entreprise")],
  ['capital', tr("Capital social"), tr("Ex. 1 000 € (rien pour une micro-entreprise)")],
  ['address', tr("Adresse du siège"), ''],
  ['siren', tr("SIREN / RCS"), tr("Ex. 123 456 789 RCS Paris")],
  ['vat', tr("TVA intracommunautaire"), tr("Ou « non applicable, art. 293 B du CGI »")],
  ['publisher', tr("Directeur de la publication"), tr("Le représentant légal, en général")],
  ['email', tr("E-mail de contact"), ''],
  ['phone', tr("Téléphone"), ''],
  ['host_name', tr("Hébergeur"), tr("Ex. OVH SAS, Scaleway SAS, Hetzner Online GmbH")],
  ['host_address', tr("Adresse de l’hébergeur"), ''],
  ['host_phone', tr("Téléphone de l’hébergeur"), ''],
  ['mediator_name', tr("Médiateur de la consommation"), tr("Obligatoire avant d’ouvrir les paiements aux particuliers")],
  ['mediator_url', tr("Site du médiateur"), ''],
  ['updated', tr("Date de mise à jour affichée"), tr("Ex. 17 novembre 2026")],
]

/** Informations de l'éditeur, reprises dans les mentions légales, la confidentialité, les CGU et les CGV. */

/** Image retenue pour l'import simple de la bibliothèque miniature (#810), avec son chemin dans le dossier choisi. */
type Choisi = { f: File; chemin: string }
const IMAGES = /\.(png|jpe?g|webp)$/i
/** Lit un fichier ou un dossier déposé, sous-dossiers compris. */
async function lireEntree(e: any, base: string): Promise<Choisi[]> {
  if (e.isFile) return [{ f: await new Promise<File>((ok, ko) => e.file(ok, ko)), chemin: base + e.name }]
  if (!e.isDirectory) return []
  const r = e.createReader(), tous: any[] = []
  for (;;) { const l: any[] = await new Promise((ok, ko) => r.readEntries(ok, ko)); if (!l.length) break; tous.push(...l) }
  return (await Promise.all(tous.map(x => lireEntree(x, base + e.name + '/')))).flat()
}
/** Titre (nom du fichier nettoyé) et mots-clés (nom et sous-dossiers) d'une image importée. */
function nommer(chemin: string): { titre: string; mots: string } {
  const sans = chemin.replace(/\.[^./]+$/, '')
  const mots = [...new Set(sans.split(/[\/\\_\-.\s()[\]]+/).map(m => m.toLowerCase()).filter(m => m.length > 1 && !/^\d+$/.test(m) && !['image', 'img', 'copie', 'copy'].includes(m)))]
  const nom = sans.split(/[\/\\]/).pop()!.replace(/[_\-.]+/g, ' ').replace(/\s+/g, ' ').trim()
  const titre = (nom ? nom[0].toUpperCase() + nom.slice(1) : chemin).slice(0, 120)
  return { titre, mots: mots.join(' ').slice(0, 200) }
}
/** Image en data URL, réduite dans le navigateur si elle est trop grande (2560 px, 7 Mo) ou en WebP : le serveur
 * prend 10 Mo au plus et lit le PNG et le JPEG. */
async function preparerImage(f: File): Promise<string> {
  const lire = (b: Blob) => new Promise<string>((ok, ko) => { const r = new FileReader(); r.onload = () => ok(String(r.result)); r.onerror = ko; r.readAsDataURL(b) })
  const bmp = await createImageBitmap(f).catch(() => null)
  if (!bmp) throw new Error(tr("Image illisible."))
  const cote = Math.max(bmp.width, bmp.height)
  if (/\.(png|jpe?g)$/i.test(f.name) && f.size <= 7e6 && cote <= 2560) { bmp.close(); return lire(f) }
  const k = Math.min(1, 2560 / cote), c = document.createElement('canvas')
  c.width = Math.max(1, Math.round(bmp.width * k)); c.height = Math.max(1, Math.round(bmp.height * k))
  c.getContext('2d')!.drawImage(bmp, 0, 0, c.width, c.height); bmp.close()
  const png = c.toDataURL('image/png')
  return png.length < 9e6 ? png : c.toDataURL('image/jpeg', 0.9)
}

/** Bibliothèque miniature (#307), équipe POP seulement : inspirations (images trouvées sur Internet, que l'IA regarde
 * sans jamais les recopier ni les mettre dans l'image) et ingrédients (polices, cadres, effets, fonds), licence
 * obligatoire. */
function BibliothequeMiniature() {
  const { toast } = useApp()
  const { data, reload } = useLoad<any[]>('/api/admin/miniatures')
  const [f, setF] = useState({ drawer: 'inspiration', kind: 'image', title: '', keywords: '', source: '', license: '', url: '' })
  const [fichier, setFichier] = useState<File | null>(null)
  const [busy, setBusy] = useState(false)
  const maj = (k: string, v: string) => setF(x => ({ ...x, [k]: v, ...(k === 'drawer' ? { kind: v === 'inspiration' ? 'image' : 'cadre' } : {}) }))
  const ajouter = async (e: React.FormEvent) => {
    e.preventDefault(); setBusy(true)
    try {
      const data = fichier ? await new Promise<string>((ok, ko) => { const r = new FileReader(); r.onload = () => ok(String(r.result)); r.onerror = ko; r.readAsDataURL(fichier) }) : undefined
      await api.post('/api/admin/miniatures', { ...f, url: fichier ? undefined : f.url || undefined, data })
      toast(tr("Ajouté à la bibliothèque miniature")); setF(x => ({ ...x, title: '', keywords: '', source: '', url: '' })); setFichier(null); reload()
    } catch (er: any) { toast(er.message, true) } finally { setBusy(false) }
  }
  const ingr = f.drawer === 'ingredient'
  const [lot, setLot] = useState<{ fait: number; total: number; echecs: string[] } | null>(null)
  const [choix, setChoix] = useState<number[]>([])
  // Import simple (#460, #810) : on choisit ou dépose des images ou un dossier, puis « Importer ». Chaque image devient une
  // inspiration, sans rien remplir : titre tiré du nom du fichier, mots-clés du nom et des sous-dossiers.
  const [prets, setPrets] = useState<Choisi[]>([])
  const [ignores, setIgnores] = useState<string[]>([])
  const [survol, setSurvol] = useState(false)
  const [details, setDetails] = useState(false)
  const enCours = lot !== null && lot.fait < lot.total
  // Les fichiers cachés (.DS_Store, ._photo.jpg de macOS, Thumbs.db) sont écartés sans être listés.
  const cache = (x: Choisi) => x.f.name.startsWith('.') || /^thumbs\.db$/i.test(x.f.name)
  const retenir = (l: Choisi[]) => {
    if (enCours) return
    // Un import fini : la nouvelle sélection repart de zéro.
    const fini = lot !== null
    const avant = fini ? [] : prets, vus = new Set(avant.map(x => x.chemin))
    setPrets([...avant, ...l.filter(x => !cache(x) && IMAGES.test(x.f.name) && !vus.has(x.chemin))])
    setIgnores([...new Set([...(fini ? [] : ignores), ...l.filter(x => !cache(x) && !IMAGES.test(x.f.name)).map(x => x.chemin)])])
    if (fini) setLot(null)
  }
  const depuisListe = (fl: FileList | null) => retenir(Array.from(fl ?? []).map(f => ({ f, chemin: (f as any).webkitRelativePath || f.name })))
  const deposer = async (ev: React.DragEvent) => {
    ev.preventDefault(); setSurvol(false)
    // Les entrées se lisent avant tout await : le navigateur vide le glisser-déposer ensuite.
    const entrees = Array.from(ev.dataTransfer.items ?? []).map(i => (i as any).webkitGetAsEntry?.()).filter(Boolean)
    if (!entrees.length) { depuisListe(ev.dataTransfer.files); return }
    try { retenir((await Promise.all(entrees.map(e => lireEntree(e, '')))).flat()) } catch (er: any) { toast(er.message, true) }
  }
  const importer = async () => {
    const l = prets
    if (!l.length) return
    const echecs: string[] = []
    setLot({ fait: 0, total: l.length, echecs })
    for (const [i, x] of l.entries()) {
      const { titre, mots } = nommer(x.chemin)
      try {
        await api.post('/api/admin/miniatures', { drawer: 'inspiration', kind: 'image', title: titre, keywords: mots, data: await preparerImage(x.f) })
      } catch (er: any) { echecs.push(`${x.chemin} : ${er.message}`) }
      setLot({ fait: i + 1, total: l.length, echecs: [...echecs] })
    }
    setPrets([]); reload()
    toast(tr("{0} inspiration(s) ajoutée(s), {1} en échec, {2} fichier(s) ignoré(s)", [l.length - echecs.length, echecs.length, ignores.length]), echecs.length > 0)
  }
  const retirerChoix = async () => {
    if (!confirm(tr("Retirer {0} élément(s) de la bibliothèque ?", [choix.length]))) return
    for (const id of choix) { try { await api.del(`/api/admin/miniatures/${id}`) } catch (er: any) { toast(er.message, true); break } }
    setChoix([]); reload()
  }
  return <section className="card">
    <CardHead title={tr("Bibliothèque miniature")} sub={tr("Réservée à l’équipe POP. Inspirations : l’IA du client les regarde pour le style, jamais dans l’image. Ingrédients : polices, cadres, effets et fonds libres de droits ou créés par POP, licence obligatoire.")} />
    <div className={'mini-depot' + (survol ? ' on' : '')} onDragOver={e => { e.preventDefault(); setSurvol(true) }} onDragLeave={() => setSurvol(false)} onDrop={deposer}>
      <b>{tr("Importer des images")}</b>
      <span className="small muted">{tr("Déposez ici des images ou un dossier (PNG, JPEG, WebP), puis Importer. Rien à remplir : chaque image devient une inspiration, titre et mots-clés tirés du nom du fichier et des dossiers.")}</span>
      <div className="row" style={{ gap: 8, flexWrap: 'wrap', justifyContent: 'center' }}>
        <label className="btn">{tr("Choisir des fichiers")}<input type="file" multiple accept="image/png,image/jpeg,image/webp" hidden onChange={e => { depuisListe(e.target.files); e.target.value = '' }} /></label>
        <label className="btn">{tr("Choisir un dossier")}<input type="file" multiple hidden {...{ webkitdirectory: '' } as any} onChange={e => { depuisListe(e.target.files); e.target.value = '' }} /></label>
        <button className="btn pri" disabled={!prets.length || enCours} onClick={importer}>{prets.length ? tr("Importer {0} image(s)", [prets.length]) : tr("Importer")}</button>
        {(prets.length > 0 || ignores.length > 0) && !enCours && <button className="linkbtn small" onClick={() => { setPrets([]); setIgnores([]); setLot(null) }}>{tr("Vider")}</button>}
      </div>
      {prets.length > 0 && <span className="small">{tr("Prêtes : {0}", [prets.slice(0, 5).map(x => x.chemin).join(', ') + (prets.length > 5 ? '…' : '')])}</span>}
      {ignores.length > 0 && <span className="small muted">{tr("Ignorés (pas une image PNG, JPEG ou WebP) : {0}", [ignores.slice(0, 10).join(', ') + (ignores.length > 10 ? tr(" et {0} autre(s)", [ignores.length - 10]) : '')])}</span>}
      {lot && <div role="status" style={{ width: '100%' }}>
        <progress max={lot.total} value={lot.fait} style={{ width: '100%' }} />
        <span className="small">{tr("Import {0}/{1}", [lot.fait, lot.total])}</span>
        {lot.echecs.length > 0 && <ul className="small" style={{ margin: '4px 0 0', color: 'var(--red)', textAlign: 'left' }}>{lot.echecs.map((e, i) => <li key={i}>{e}</li>)}</ul>}
      </div>}
    </div>
    <details open={details} onToggle={e => setDetails((e.target as HTMLDetailsElement).open)} style={{ marginBottom: 20 }}>
      <summary className="small" style={{ cursor: 'pointer' }}>{tr("Ajouter avec détails (ingrédient, source, licence, lien)")}</summary>
    <form className="stack" onSubmit={ajouter} style={{ marginTop: 12 }}>
      <div className="grid2">
        <label className="label">{tr("Tiroir")}<select className="field" value={f.drawer} onChange={e => maj('drawer', e.target.value)}><option value="inspiration">{tr("Inspiration")}</option><option value="ingredient">{tr("Ingrédient")}</option></select></label>
        <label className="label">{tr("Sorte")}<select className="field" value={f.kind} disabled={!ingr} onChange={e => maj('kind', e.target.value)}>
          {ingr ? [['cadre', tr("Cadre")], ['effet', tr("Effet")], ['fond', tr("Fond")], ['police', tr("Police")]].map(([k, l]) => <option key={k} value={k}>{l}</option>) : <option value="image">{tr("Image")}</option>}
        </select></label>
      </div>
      <div className="grid2">
        <label className="label">{tr("Titre")}<input className="field" required maxLength={120} value={f.title} onChange={e => maj('title', e.target.value)} placeholder={tr("Ex. : Guess the number, titre jaune en haut")} /></label>
        <label className="label">{tr("Mots-clés")}<input className="field" maxLength={200} value={f.keywords} onChange={e => maj('keywords', e.target.value)} placeholder={tr("guess number devinette jaune")} /></label>
      </div>
      <div className="grid2">
        <label className="label">{tr("Source")}<input className="field" maxLength={300} value={f.source} onChange={e => maj('source', e.target.value)} placeholder={tr("Lien ou origine")} /></label>
        <label className="label">{tr("Licence")}{ingr ? ' *' : ''}<input className="field" required={ingr} maxLength={200} value={f.license} onChange={e => maj('license', e.target.value)} placeholder={ingr ? tr("Ex. : SIL OFL 1.1, CC0, créé par POP") : tr("Facultatif pour une inspiration")} /></label>
      </div>
      <div className="grid2">
        <label className="label">{tr("Fichier")}<input className="field" type="file" accept={f.kind === 'police' ? '.ttf,.otf' : 'image/png,image/jpeg'} onChange={e => setFichier(e.target.files?.[0] ?? null)} /></label>
        <label className="label">{tr("Ou lien https:// d’une image")}<input className="field" type="url" disabled={!!fichier || f.kind === 'police'} value={f.url} onChange={e => maj('url', e.target.value)} placeholder="https://…" /></label>
      </div>
      <div><button className="btn pri" disabled={busy || (!fichier && !f.url)}>{busy ? tr("Envoi…") : tr("Ajouter")}</button></div>
    </form>
    </details>
    {data && data.length > 0 && <div className="row" style={{ gap: 8, marginBottom: 10 }}>
      <button className="btn" onClick={() => setChoix(choix.length === data.length ? [] : data.map(x => x.id))}>{choix.length === data.length ? tr("Tout désélectionner") : tr("Tout sélectionner")}</button>
      <button className="btn" disabled={!choix.length} onClick={retirerChoix}>{tr("Retirer la sélection ({0})", [choix.length])}</button>
      <span className="small muted">{tr("{0} élément(s)", [data.length])}</span>
    </div>}
    {!data ? null : !data.length ? <Empty text={tr("Bibliothèque vide.")} /> : <div className="mini-grille">
      {data.map(x => <div key={x.id} className={'mini-carte' + (choix.includes(x.id) ? ' on' : '')}>
        <label className="row small" style={{ gap: 6 }}><input type="checkbox" checked={choix.includes(x.id)} onChange={e => setChoix(c => e.target.checked ? [...c, x.id] : c.filter(i => i !== x.id))} />{tr("Sélectionner")}</label>
        {x.kind === 'police' ? <div className="mini-police">Aa</div> : x.url ? <img src={x.url} alt="" loading="lazy" /> : <div className="mini-police">?</div>}
        <b className="small">{x.title}</b>
        <span className="small muted">{x.drawer === 'inspiration' ? tr("Inspiration") : tr("Ingrédient")} · {x.kind}{x.license ? ' · ' + x.license : ''}</span>
        {x.keywords && <span className="small muted">{x.keywords}</span>}
        <button className="linkbtn small" onClick={async () => { if (!confirm(tr("Retirer « {0} » de la bibliothèque ?", [x.title]))) return; try { await api.del(`/api/admin/miniatures/${x.id}`); reload() } catch (er: any) { toast(er.message, true) } }}>{tr("Retirer")}</button>
      </div>)}
    </div>}
  </section>
}

/** Annonce en bandeau pour tous les comptes connectés (#67). Une seule à la fois : publier remplace l'ancienne. */
/** Codes promo Forge Pro (#986) : créés chez Stripe, une seule fois par compte (première commande seulement). */
function CodesPromo() {
  const { toast } = useApp()
  const { data, reload } = useLoad<any>('/api/admin/promos')
  const vide = { code: '', type: 'pourcent', valeur: '', duree: 'once', mois: '3', max: '', jours: '' }
  const [f, setF] = useState(vide)
  const [busy, setBusy] = useState(false)
  if (!data) return null
  const reduction = (c: any) => c.pourcent != null ? `${c.pourcent} %` : c.centimes != null ? `${(c.centimes / 100).toLocaleString(LOCALE)} €` : '—'
  const duree = (c: any) => c.duree === 'forever' ? tr("toujours") : c.duree === 'repeating' ? tr("{0} mois", [c.mois]) : tr("premier paiement")
  const creer = async (e: React.FormEvent) => {
    e.preventDefault(); setBusy(true)
    const v = Number(f.valeur.replace(',', '.'))
    try {
      await api.post('/api/admin/promos', {
        code: f.code, duree: f.duree, mois: f.duree === 'repeating' ? Number(f.mois) : undefined,
        pourcent: f.type === 'pourcent' ? v : undefined, euros: f.type === 'euros' ? v : undefined,
        max_utilisations: f.max ? Number(f.max) : undefined, jours: f.jours ? Number(f.jours) : undefined,
      })
      toast(tr("Code créé")); setF(vide); reload()
    } catch (er: any) { toast(er.message, true) } finally { setBusy(false) }
  }
  return <section className="card">
    <CardHead title={tr("Codes promo")} sub={tr("Réductions sur Forge Pro, appliquées par Stripe au paiement. Chaque code ne sert qu’une fois par compte : il est réservé aux comptes qui n’ont encore jamais payé.")} />
    {!data.configured ? <p className="small muted">{tr("Les paiements ne sont pas encore ouverts : les codes promo se créent une fois Stripe configuré.")}</p> : <>
      <form className="stack" onSubmit={creer} style={{ marginBottom: 20 }}>
        <div className="row" style={{ gap: 10, flexWrap: 'wrap' }}>
          <input className="field" style={{ width: 160 }} aria-label={tr("Code")} placeholder={tr("Code (ex. NOEL26)")} value={f.code} onChange={e => setF({ ...f, code: e.target.value.toUpperCase() })} required maxLength={30} />
          <input className="field" style={{ width: 110 }} aria-label={tr("Réduction")} placeholder={tr("Réduction")} inputMode="decimal" value={f.valeur} onChange={e => setF({ ...f, valeur: e.target.value })} required />
          <select className="field" style={{ width: 'auto' }} aria-label={tr("Type de réduction")} value={f.type} onChange={e => setF({ ...f, type: e.target.value })}><option value="pourcent">%</option><option value="euros">€</option></select>
          <select className="field" style={{ width: 'auto' }} aria-label={tr("Durée")} value={f.duree} onChange={e => setF({ ...f, duree: e.target.value })}>
            <option value="once">{tr("Premier paiement")}</option><option value="repeating">{tr("Plusieurs mois")}</option><option value="forever">{tr("Toujours")}</option>
          </select>
          {f.duree === 'repeating' && <input className="field" style={{ width: 90 }} aria-label={tr("Nombre de mois")} type="number" min={1} max={24} value={f.mois} onChange={e => setF({ ...f, mois: e.target.value })} />}
          <input className="field" style={{ width: 200 }} aria-label={tr("Utilisations maximum")} placeholder={tr("Utilisations max (option)")} type="number" min={1} value={f.max} onChange={e => setF({ ...f, max: e.target.value })} />
          <input className="field" style={{ width: 200 }} aria-label={tr("Valable pendant (jours)")} placeholder={tr("Valable (jours, option)")} type="number" min={1} max={730} value={f.jours} onChange={e => setF({ ...f, jours: e.target.value })} />
          <button className="btn pri" disabled={busy}>{tr("Créer le code")}</button>
        </div>
      </form>
      {!data.codes.length ? <Empty text={tr("Aucun code pour l’instant.")} /> : <table className="tbl"><thead><tr>
        <th>{tr("Code")}</th><th>{tr("Réduction")}</th><th>{tr("Durée")}</th><th>{tr("Utilisations")}</th><th>{tr("Fin")}</th><th />
      </tr></thead><tbody>{data.codes.map((c: any) => <tr key={c.id} style={c.active ? undefined : { opacity: .5 }}>
        <td><b>{c.code}</b></td><td>{reduction(c)}</td><td>{duree(c)}</td>
        <td>{c.utilisations}{c.max ? ` / ${c.max}` : ''}</td>
        <td>{c.fin ? new Date(c.fin * 1000).toLocaleDateString(LOCALE) : '—'}</td>
        <td>{c.active ? <button className="btn sm" onClick={async () => { if (!confirm(tr("Désactiver le code {0} ? Il ne pourra plus être utilisé.", [c.code]))) return; try { await api.post(`/api/admin/promos/${c.id}/desactiver`); toast(tr("Code désactivé")); reload() } catch (er: any) { toast(er.message, true) } }}>{tr("Désactiver")}</button> : <span className="small muted">{tr("Désactivé")}</span>}</td>
      </tr>)}</tbody></table>}
    </>}
  </section>
}

function AnnounceAdmin() {
  const { toast } = useApp()
  const { data, reload } = useLoad<any>('/api/admin/announcement')
  const [text, setText] = useState(''); const [level, setLevel] = useState('info'); const [end, setEnd] = useState('')
  if (!data) return null
  const a = data.announcement
  return <section className="card">
    <CardHead title={tr("Annonce")} sub={tr("Un bandeau en haut de POP pour tous les comptes connectés, au prochain chargement de page. Chacun peut le fermer.")} />
    {a ? <div className="stack" style={{ marginBottom: 20 }}>
      <div className={'warn announce' + (a.level === 'important' ? ' important' : '')}><span style={{ flex: 1, overflowWrap: 'anywhere' }}>{a.text}</span></div>
      <span className="small muted">{tr("Publiée {0}", [ago(a.created_at)])}{a.ends_at ? ' · ' + tr("jusqu’au {0}", [new Date(a.ends_at.replace(' ', 'T') + 'Z').toLocaleString(LOCALE)]) : ''} · {tr("fermée par {0} compte(s)", [a.closed])}</span>
      <div><button className="btn" onClick={async () => { try { await api.del('/api/admin/announcement'); toast(tr("Annonce retirée")); reload() } catch (er: any) { toast(er.message, true) } }}>{tr("Retirer l’annonce")}</button></div>
    </div> : <p className="small muted" style={{ marginBottom: 20 }}>{tr("Aucune annonce en cours.")}</p>}
    <form className="stack" onSubmit={async e => {
      e.preventDefault()
      try { await api.post('/api/admin/announcement', { text, level, ends_at: end ? new Date(end).toISOString() : null }); toast(tr("Annonce publiée")); setText(''); setEnd(''); reload() } catch (er: any) { toast(er.message, true) }
    }}>
      <label className="label">{a ? tr("Nouvelle annonce (remplace celle en cours)") : tr("Nouvelle annonce")}<textarea className="field" rows={2} maxLength={300} required value={text} onChange={e => setText(e.target.value)} placeholder={tr("Ex. : maintenance ce soir de 22 h à 23 h, POP sera indisponible.")} /></label>
      <div className="grid2">
        <label className="label">{tr("Niveau")}<select className="field" value={level} onChange={e => setLevel(e.target.value)}><option value="info">{tr("Information")}</option><option value="important">{tr("Important")}</option></select></label>
        <label className="label">{tr("Fin (facultatif)")}<input className="field" type="datetime-local" value={end} onChange={e => setEnd(e.target.value)} /></label>
      </div>
      <div><button className="btn pri">{tr("Publier")}</button></div>
    </form>
  </section>
}

const pct = (v?: number | null) => v == null ? '—' : `${Math.round(v * 100)} %`

/** Noms des signaux du modèle « chance de percer » (#71). */
const SIGNAL: Record<string, string> = {
  players: tr("Joueurs des premiers jours"), minutes: tr("Temps de jeu"), d1: tr("Retour le lendemain (J+1)"), growth: tr("Progression des premiers jours"),
  no_d1: tr("J+1 inconnu"), plays_pp: tr("Parties par joueur"), fav_pp: tr("Favoris par joueur"), rec_pp: tr("Recommandations par joueur"),
  d7: tr("Retour une semaine après (J+7)"), no_d7: tr("J+7 inconnu"), creator: tr("Le créateur a déjà percé"), weekend: tr("Sortie en fin de semaine"),
  genre: tr("Réussite du genre"), hourly: tr("Montée heure par heure"), updates: tr("Mises à jour de la map"),
  discover: tr("Mise en avant dans Discover"), discover_jump: tr("Bond de joueurs en une heure"), discover_peak: tr("Pic de joueurs des premiers jours"), no_discover: tr("Pas de relevé heure par heure"), impressions: tr("Impressions des 3 premiers jours (avec accord)"), ctr: tr("Taux de clic des 3 premiers jours"), no_impressions: tr("Pas de chiffres privés partagés"),
}

/** Apprentissage de l'IA (#70) : versions du modèle « chance de percer », précision mesurée sur des maps qu'il n'a
 * jamais vues, et prédictions vérifiées après les 14 jours de test d'Epic. */
function Learning() {
  const { data } = useLoad<any>('/api/admin/ia')
  if (!data) return null
  // Deux modèles par entraînement (#72) : régression logistique et arbres ; « last » est celui utilisé.
  const parType = (k: string) => [...data.models].reverse().filter((m: any) => (m.kind ?? 'logistique') === k)
  const models = parType('logistique')
  const arbres = parType('arbres')
  const last = data.models.find((m: any) => m.used) ?? data.models[0]
  const NOM: Record<string, string> = { logistique: tr("Régression logistique"), arbres: tr("Arbres (gradient boosting)") }
  const W = 640, H = 160, P = 28
  const x = (i: number) => P + (models.length < 2 ? (W - 2 * P) / 2 : (i * (W - 2 * P)) / (models.length - 1))
  const yv = (v: number) => H - P - (Math.max(0.5, Math.min(1, v)) - 0.5) * 2 * (H - 2 * P)
  return <>
    <div className="tiles">
      <div className="card"><div className="lab">{tr("Précision sur l’avenir")}</div><div className="num">{last ? pct(last.auc) : '—'}</div><div className="muted">{tr("50 % = au hasard, 100 % = parfait")}</div></div>
      <div className="card"><div className="lab">{tr("Maps apprises")}</div><div className="num">{last ? n(last.n) : 0}</div><div className="muted">{last ? tr("dont {0} qui ont percé", [n(last.positives)]) : tr("pas encore assez")}</div></div>
      <div className="card"><div className="lab">{tr("Prédictions gardées")}</div><div className="num">{n(data.predictions)}</div><div className="muted">{tr("{0} déjà vérifiées", [n(data.graded)])}</div></div>
      <div className="card"><div className="lab">{tr("Dernier entraînement")}</div><div className="num" style={{ fontSize: 22 }}>{last ? ago(last.at) : '—'}</div><div className="muted">{tr("chaque jour, automatiquement")}</div></div>
      <div className="card"><div className="lab">{tr("Modèle utilisé")}</div><div className="num" style={{ fontSize: 22 }}>{last ? NOM[last.kind ?? 'logistique'] : '—'}</div><div className="muted">{tr("le plus précis sur l’avenir au dernier entraînement")}</div></div>
    </div>
    <section className="card">
      <CardHead title={tr("Précision jour après jour")} sub={tr("Chaque jour, l’IA apprend sur les maps les plus anciennes et se teste sur les plus récentes, qu’elle n’a jamais vues. « Percer » = dépasser {0} joueurs par jour pendant les 14 jours de test d’Epic.", [n(data.threshold)])} />
      {models.length === 0 ? <Empty text={tr("Pas encore de version entraînée : il faut au moins 40 nouvelles maps sorties depuis plus de 15 jours, dont 5 qui ont percé.")} /> :
        <svg viewBox={`0 0 ${W} ${H}`} style={{ width: '100%', maxWidth: W, height: 'auto' }} role="img" aria-label={tr("Précision de l’IA à chaque entraînement")}>
          {[0.5, 0.75, 1].map(v => <g key={v}><line x1={P} x2={W - P} y1={yv(v)} y2={yv(v)} stroke="var(--border)" /><text x={2} y={yv(v) + 4} fontSize="11" fill="var(--text2)">{Math.round(v * 100)}</text></g>)}
          <polyline fill="none" stroke="var(--text)" strokeWidth="2" points={models.map((m: any, i: number) => `${x(i)},${yv(m.auc ?? 0.5)}`).join(' ')} />
          {arbres.length > 0 && <polyline fill="none" stroke="var(--text2)" strokeWidth="2" strokeDasharray="5 4" points={arbres.map((m: any, i: number) => `${x(i)},${yv(m.auc ?? 0.5)}`).join(' ')}><title>{NOM.arbres}</title></polyline>}
          {models.map((m: any, i: number) => <circle key={m.id} cx={x(i)} cy={yv(m.auc ?? 0.5)} r="3.5" fill="var(--text)"><title>{`${frDate(m.at)} : ${pct(m.auc)} (${m.n} maps)`}</title></circle>)}
          {models.length > 0 && <><text x={P} y={H - 6} fontSize="11" fill="var(--text2)">{frDate(models[0].at)}</text><text x={W - P} y={H - 6} fontSize="11" fill="var(--text2)" textAnchor="end">{frDate(models[models.length - 1].at)}</text></>}
        </svg>}
      {arbres.length > 0 && <p className="small muted" style={{ margin: '6px 0 0' }}>{tr("Trait plein : régression logistique · pointillés : arbres. Chaque jour, le plus précis des deux est utilisé.")}</p>}
    </section>
    {(data.signaux?.length > 0 || data.poids?.length > 0) && <section className="card">
      <CardHead title={tr("Signaux utilisés")} sub={tr("Chaque signal n’est gardé que s’il améliore la précision sur l’avenir (base : {0}).", [pct(data.auc_base)])} />
      <div className="grid2">
        <div><b className="small">{data.kind === 'arbres' ? tr("Utilisés par les arbres, avec leur importance") : tr("Retenus, avec leur poids")}</b>
          <table className="tbl"><tbody>{(data.poids ?? []).map((p: any) => <tr key={p.key}><td>{SIGNAL[p.key] ?? p.key}</td><td style={{ textAlign: 'right' }}>{data.kind === 'arbres' ? pct(p.weight) : `${p.weight > 0 ? '+' : ''}${p.weight.toFixed(2)}`}</td></tr>)}</tbody></table></div>
        <div><b className="small">{tr("Essayés")}</b>
          <table className="tbl"><tbody>{(data.signaux ?? []).map((c: any) => <tr key={c.key}><td>{SIGNAL[c.key] ?? c.key}</td>
            <td>{c.kept ? <span className="badge b-g">{tr("Retenu")}</span> : <span className="badge" title={c.why}>{tr("Écarté")}</span>}</td>
            <td className="small muted" style={{ textAlign: 'right' }}>{c.gain == null ? (c.why ?? '') : `${c.gain > 0 ? '+' : ''}${(c.gain * 100).toFixed(1)} pt`}</td></tr>)}</tbody></table></div>
      </div>
    </section>}
    <div className="grid2">
      <section className="card"><CardHead title={tr("Prédictions vérifiées, par semaine")} sub={tr("Chance annoncée au 3e jour de la map, comparée à ce qui s’est passé.")} />
        {data.weeks.length === 0 ? <p className="small muted">{tr("Les premières prédictions seront vérifiées 15 jours après leur enregistrement.")}</p> :
          <table className="tbl"><thead><tr><th>{tr("Semaine")}</th><th>{tr("Maps")}</th><th>{tr("Bonnes réponses")}</th><th>{tr("Précision")}</th></tr></thead>
            <tbody>{[...data.weeks].reverse().map((w: any) => <tr key={w.week}><td>{w.week.replace('-', ' · S')}</td><td>{w.n}</td><td>{pct(w.accuracy)}</td><td>{pct(w.auc)}</td></tr>)}</tbody></table>}
      </section>
      <section className="card"><CardHead title={tr("Dernières prédictions vérifiées")} />
        {data.recent.length === 0 ? <p className="small muted">{tr("Rien pour l’instant.")}</p> :
          <div className="list">{data.recent.map((r: any) => <div key={r.code} className="li">
            <span style={{ flex: 1, minWidth: 0 }}><b style={{ fontWeight: 500 }}>{r.title || r.code}</b><span className="small muted">{' '}{tr("annoncée {0}, max {1} joueurs", [pct(r.prob), n(r.best ?? 0)])}</span></span>
            {r.outcome == null ? <span className="badge">{tr("Non mesurée")}</span> : (r.prob >= 0.5) === (r.outcome === 1) ? <span className="badge b-g">{tr("Juste")}</span> : <span className="badge b-o">{tr("Fausse")}</span>}
          </div>)}</div>}
      </section>
    </div>
  </>
}
