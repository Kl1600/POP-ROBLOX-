// Paramètres → Compte Roblox (#4) : fonctions activées, permissions exactes à cocher, clé Open Cloud (rangée dans le
// trousseau du système, jamais renvoyée par le serveur), expérience et places liées à la map, journal Roblox.
import { useEffect, useState } from 'react'
import { KeyRound, ShieldCheck, Trash2, RefreshCw, Undo2, Check, Copy } from '../icons'
import { ago, api } from '../api'
import { useApp, useLoad } from '../state'
import { CardHead } from './ui'
import { tr, tx } from '../i18n/t'

type Fonction = { id: string; nom: string; explication: string; issue: number; permissions: string[] }
type Portee = { type: 'sans_experience' } | { type: 'toutes' } | { type: 'experiences'; ids: number[] }
type Bilan = { manquantes: string[]; en_trop: string[]; hors_experience: [string, number][]; toutes_experiences: string[]; ok: boolean }
type Compte = {
  coffre: string
  catalogue: Fonction[]
  fonctions: string[]
  requises: string[]
  cle: null | {
    nom: string | null; proprietaire: number | null; expiration: string | null; active: boolean | null; expiree: boolean | null
    verifiee_at: string | null; enregistree_at: string; permissions: { permission: string; portee: Portee }[]; bilan: Bilan
  }
  experiences: { map_id: number; map_nom: string; universe_id: number; universe_nom: string | null }[]
}

const portee = (p: Portee) => p.type === 'toutes' ? tr("toutes les expériences") : p.type === 'experiences' ? tr("expériences {0}", [p.ids.join(', ')]) : ''

export function RobloxCompte() {
  const { map, toast } = useApp()
  const { data: c, reload, setData: maj } = useLoad<Compte>('/api/roblox/compte')
  const [cle, setCle] = useState('')
  const [occupe, setOccupe] = useState(false)
  const [copie, setCopie] = useState(false)
  if (!c) return null
  const actives = new Set(c.fonctions)
  const basculer = async (id: string) => {
    const f = actives.has(id) ? c.fonctions.filter(x => x !== id) : [...c.fonctions, id]
    try { maj(await api.put('/api/roblox/fonctions', { fonctions: f })) } catch (e: any) { toast(e.message, true) }
  }
  const enregistrer = async () => {
    setOccupe(true)
    try { maj(await api.post('/api/roblox/cle', { cle })); setCle(''); toast(tr("Clé vérifiée par Roblox et rangée dans le trousseau.")) }
    catch (e: any) { toast(e.message, true) } finally { setOccupe(false) }
  }
  const verifier = async () => {
    setOccupe(true)
    try { maj(await api.post('/api/roblox/cle/verifier')); toast(tr("Clé vérifiée.")) } catch (e: any) { toast(e.message, true) } finally { setOccupe(false) }
  }
  const supprimer = async () => {
    if (!confirm(tr("Supprimer la clé Open Cloud du trousseau ? POP Roblox ne pourra plus rien faire sur Roblox tant que vous n’en collez pas une autre. Pensez aussi à la supprimer sur le Creator Hub."))) return
    try { maj(await api.del('/api/roblox/cle')); toast(tr("Clé supprimée.")) } catch (e: any) { toast(e.message, true) }
  }
  const b = c.cle?.bilan
  return <>
    <section className="card">
      <CardHead icon={<ShieldCheck size={18} />} title={tr("Fonctions Roblox")} sub={tr("Cochez seulement ce dont vous avez besoin : la clé ne doit avoir que les permissions de ces fonctions.")} />
      <div className="list">{c.catalogue.map(f => <label key={f.id} className="li" style={{ cursor: 'pointer', alignItems: 'flex-start' }}>
        <input type="checkbox" checked={actives.has(f.id)} onChange={() => basculer(f.id)} style={{ marginTop: 4 }} />
        <span style={{ flex: 1 }}><span style={{ fontWeight: 500 }}>{tr(f.nom)}</span>
          <span className="small muted" style={{ display: 'block' }}>{tr(f.explication)}</span>
          <span className="small" style={{ display: 'block', fontFamily: 'Geist Mono, monospace' }}>{f.permissions.join(' · ')}</span></span>
      </label>)}</div>
      <div className="dsec">{tr("Permissions à cocher sur le Creator Hub")}</div>
      {c.requises.length === 0 ? <p className="small muted">{tr("Aucune fonction activée : aucune permission à donner.")}</p> : <>
        <ol className="small" style={{ paddingLeft: 18, lineHeight: 1.6 }}>
          <li>{tr("Creator Hub → Open Cloud → Clés API → Créer une clé API.")}</li>
          <li>{tr("Ajoutez chaque API ci-dessous avec exactement ces opérations, et limitez-la aux expériences liées à vos maps (pas « toutes les expériences »).")}</li>
          <li>{tr("Restriction d’adresse IP : facultative (POP Roblox appelle Roblox depuis votre PC). Expiration : facultative ; une clé inutilisée 60 jours expire seule.")}</li>
          <li>{tr("Copiez la clé et collez-la ci-dessous : elle ne s’affiche qu’une fois sur le Creator Hub.")}</li>
        </ol>
        <div className="b-code" style={{ whiteSpace: 'pre-wrap' }}>{c.requises.join('\n')}</div>
        <button className="btn" style={{ height: 34, marginTop: 8 }} onClick={() => { navigator.clipboard?.writeText(c.requises.join('\n')); setCopie(true); setTimeout(() => setCopie(false), 1500) }}>{copie ? <Check size={14} /> : <Copy size={14} />}{tr("Copier la liste")}</button>
      </>}
    </section>

    <section className="card">
      <CardHead icon={<KeyRound size={18} />} title={tr("Clé Open Cloud")} sub={tr("Rangée chiffrée dans : {0}. Jamais dans un fichier, la base ou le journal ; les agents IA ne la voient jamais.", [c.coffre])} />
      {c.cle ? <>
        <p style={{ margin: '0 0 8px' }}>
          <span style={{ fontWeight: 500 }}>{c.cle.nom || tr("Clé sans nom")}</span>
          <span className="small muted">{' · '}{tr("propriétaire Roblox n° {0}", [c.cle.proprietaire ?? '?'])}{' · '}{c.cle.expiration ? tr("expire le {0}", [new Date(c.cle.expiration).toLocaleDateString()]) : tr("sans date d’expiration")}{c.cle.verifiee_at ? ' · ' + tr("vérifiée {0}", [ago(c.cle.verifiee_at)]) : ''}</span>
        </p>
        {(c.cle.active === false || c.cle.expiree) && <p className="err">{tr("Roblox indique que cette clé est désactivée ou expirée.")}</p>}
        {b && b.ok && b.toutes_experiences.length === 0 && <p><span className="badge b-g"><Check size={12} />{tr("Permissions exactes : rien ne manque, rien en trop.")}</span></p>}
        {b && b.manquantes.length > 0 && <Liste classe="b-r" titre={tr("Permissions manquantes (à ajouter sur le Creator Hub)")} items={b.manquantes} />}
        {b && b.en_trop.length > 0 && <Liste classe="b-o" titre={tr("Permissions en trop (à retirer sur le Creator Hub)")} items={b.en_trop} />}
        {b && b.hors_experience.length > 0 && <Liste classe="b-o" titre={tr("Expérience liée non couverte par la permission")} items={b.hors_experience.map(([p, u]) => tr("{0} → expérience {1}", [p, u]))} />}
        {b && b.toutes_experiences.length > 0 && <Liste classe="" titre={tr("Permissions sur toutes les expériences (mieux : seulement celles liées à vos maps)")} items={b.toutes_experiences} />}
        <details style={{ marginTop: 8 }}><summary className="small muted">{tr("Permissions de la clé ({0})", [c.cle.permissions.length])}</summary>
          <ul className="small" style={{ fontFamily: 'Geist Mono, monospace' }}>{c.cle.permissions.map((p, i) => <li key={i}>{p.permission}{portee(p.portee) && <span className="muted"> · {portee(p.portee)}</span>}</li>)}</ul>
        </details>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginTop: 12 }}>
          <button className="btn" disabled={occupe} onClick={verifier}><RefreshCw size={14} />{tr("Vérifier de nouveau")}</button>
          <button className="btn" onClick={supprimer}><Trash2 size={14} />{tr("Supprimer la clé")}</button>
        </div>
      </> : <p className="muted">{tr("Aucune clé enregistrée.")}</p>}
      <div className="dsec">{c.cle ? tr("Remplacer la clé") : tr("Coller la clé")}</div>
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
        <input className="field" type="password" autoComplete="off" spellCheck={false} style={{ flex: 1, minWidth: 240 }} value={cle} onChange={e => setCle(e.target.value)} placeholder={tr("Clé API Open Cloud")} aria-label={tr("Clé API Open Cloud")} />
        <button className="btn pri" disabled={occupe || cle.trim().length < 16} onClick={enregistrer}>{c.cle ? tr("Vérifier et remplacer") : tr("Vérifier et enregistrer")}</button>
      </div>
      <p className="small muted" style={{ marginBottom: 0 }}>{tr("La clé est d’abord vérifiée par Roblox (introspection) ; une clé refusée, désactivée ou expirée n’est pas gardée.")}</p>
    </section>

    {map ? <LienExperience mapId={map.id} mapNom={map.name} onChange={reload} /> : <section className="card"><p className="muted" style={{ margin: 0 }}>{tr("Ouvrez une map pour lui lier une expérience Roblox.")}</p></section>}
    {c.experiences.length > 0 && <section className="card">
      <CardHead title={tr("Expériences liées")} />
      <div className="list">{c.experiences.map(e => <div key={e.map_id} className="li"><span style={{ flex: 1 }}>{e.map_nom}</span><span className="small muted">{e.universe_nom ? `${e.universe_nom} · ` : ''}{tr("expérience {0}", [e.universe_id])}</span></div>)}</div>
    </section>}
    {map && <JournalRoblox mapId={map.id} />}
  </>
}

const Liste = ({ classe, titre, items }: { classe: string; titre: string; items: string[] }) => <div style={{ margin: '8px 0' }}>
  <div className="small" style={{ fontWeight: 500, marginBottom: 4 }}>{titre}</div>
  <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>{items.map(i => <span key={i} className={'badge ' + classe} style={{ fontFamily: 'Geist Mono, monospace' }}>{i}</span>)}</div>
</div>

function LienExperience({ mapId, mapNom, onChange }: { mapId: number; mapNom: string; onChange: () => void }) {
  const { toast } = useApp()
  const { data, reload } = useLoad<{ lien: null | { universe_id: number; universe_nom: string | null; places: { id: number; nom: string | null; principale: boolean }[] } }>(`/api/maps/${mapId}/roblox`, [mapId])
  const [universe, setUniverse] = useState('')
  const [places, setPlaces] = useState('')
  useEffect(() => {
    const l = data?.lien
    setUniverse(l ? String(l.universe_id) : '')
    // La place principale d'abord.
    setPlaces(l ? [...l.places].sort((a, b) => Number(b.principale) - Number(a.principale)).map(p => p.id).join(', ') : '')
  }, [data])
  const enregistrer = async () => {
    const u = Number(universe.trim())
    const ids = places.split(/[\s,;]+/).filter(Boolean).map(Number)
    if (!Number.isInteger(u) || u <= 0 || ids.some(x => !Number.isInteger(x) || x <= 0)) { toast(tr("Identifiants invalides : des nombres seulement."), true); return }
    try {
      const r = await api.put(`/api/maps/${mapId}/roblox`, { universe_id: u, places: ids.map((id, i) => ({ id, principale: i === 0 })) })
      if (r.avertissements?.length) toast(tr("Expérience liée. Noms non lus sur Roblox : {0}", [r.avertissements.map((a: string) => tx(a)).join(' ; ')]), true)
      else toast(tr("Expérience liée."))
      reload(); onChange()
    } catch (e: any) { toast(e.message, true) }
  }
  const retirer = async () => {
    try { await api.del(`/api/maps/${mapId}/roblox`); reload(); onChange() } catch (e: any) { toast(e.message, true) }
  }
  const l = data?.lien
  return <section className="card">
    <CardHead title={tr("Expérience Roblox de « {0} »", [mapNom])} sub={tr("L’identifiant de l’expérience (universe) et de ses places : dans l’adresse de l’expérience sur le Creator Hub, ou dans Studio (game.GameId, game.PlaceId).")} />
    {l && <p className="small" style={{ marginTop: 0 }}>{l.universe_nom ? tr("Liée à « {0} »", [l.universe_nom]) : tr("Liée à l’expérience {0}", [l.universe_id])}{l.places.length > 0 && ' · ' + l.places.map(p => (p.nom ? `${p.nom} (${p.id})` : String(p.id)) + (p.principale ? ' ★' : '')).join(', ')}</p>}
    <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
      <input className="field" inputMode="numeric" style={{ width: 200 }} value={universe} onChange={e => setUniverse(e.target.value)} placeholder={tr("Expérience (universe)")} aria-label={tr("Expérience (universe)")} />
      <input className="field" style={{ flex: 1, minWidth: 200 }} value={places} onChange={e => setPlaces(e.target.value)} placeholder={tr("Places (la principale d’abord), séparées par des virgules")} aria-label={tr("Places")} />
      <button className="btn pri" onClick={enregistrer}>{tr("Lier")}</button>
      {l && <button className="btn" onClick={retirer}>{tr("Délier")}</button>}
    </div>
  </section>
}

const STATUT: Record<string, [string, string]> = {
  envoyee: [tr("envoyée"), ''], faite: [tr("faite"), 'b-g'], echouee: [tr("échouée"), 'b-r'], annulee: [tr("annulée"), ''],
}

function JournalRoblox({ mapId }: { mapId: number }) {
  const { toast } = useApp()
  const { data, reload } = useLoad<{ lignes: any[] }>(`/api/roblox/journal?map_id=${mapId}`, [mapId])
  if (!data || data.lignes.length === 0) return null
  return <section className="card">
    <CardHead title={tr("Journal Roblox")} sub={tr("Chaque action faite sur Roblox, avec de quoi l’annuler ou l’action qui la compense.")} />
    <div className="list">{data.lignes.map(l => <div key={l.id} className="li" style={{ flexWrap: 'wrap' }}>
      <span style={{ flex: 1, minWidth: 220 }}>{tx(l.resume)}
        <span className="small muted" style={{ display: 'block' }}>{l.source === 'mcp' ? tr("agent IA") : l.source === 'annulation' ? tr("annulation") : tr("vous")} · {ago(l.at)} · {l.permission}</span>
        {l.erreur && <span className="small err" style={{ display: 'block' }}>{tx(l.erreur)}</span>}
        {!l.annulable && l.compense && l.statut === 'faite' && <span className="small muted" style={{ display: 'block' }}>{tr("Ne peut pas être défaite. Pour compenser : {0}", [tx(l.compense)])}</span>}
      </span>
      <span className={'badge ' + (STATUT[l.statut]?.[1] ?? '')}>{STATUT[l.statut]?.[0] ?? l.statut}</span>
      {l.annulable && <button className="btn" style={{ height: 32 }} title={l.annulation ?? ''} onClick={async () => {
        if (!confirm(tr("Annuler sur Roblox : {0} ?", [l.annulation ?? l.resume]))) return
        try { await api.post(`/api/roblox/journal/${l.id}/annuler`); toast(tr("Action annulée sur Roblox.")); reload() } catch (e: any) { toast(e.message, true); reload() }
      }}><Undo2 size={14} />{tr("Annuler")}</button>}
    </div>)}</div>
  </section>
}
