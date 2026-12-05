// Écrans hors de l'application : sans session (POP Roblox s'ouvre seul sur le compte local), premier studio,
// page partagée en lecture.
import { useEffect, useState } from 'react'
import { api } from '../api'
import { useApp } from '../state'
import { BlockView } from './Pages'
import { tr } from '../i18n/t'

/** Pas de session : POP Roblox ouvre le compte local tout seul au lancement de l'application. */
export function HorsApplication() {
  return (
    <div className="auth app">
      <div className="card stack" style={{ gap: 12 }}>
        <img src="/logo.png" alt="POP Roblox" style={{ filter: 'invert(1)' }} />
        <h1 style={{ margin: 0, fontSize: 24, fontWeight: 400 }}>{tr("POP Roblox")}</h1>
        <p className="muted" style={{ margin: 0 }}>{tr("Ouvrez l’application POP Roblox sur votre PC : elle vous connecte toute seule à votre compte local.")}</p>
      </div>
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
