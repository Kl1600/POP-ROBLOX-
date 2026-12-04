// Audit d'habillage (#819), dans les Vérifications de Forge : score par zone du plan (ce que son kit demande et ce qui
// manque) et constats du niveau (prop qui flotte, chaise loin de sa table, devant tourné vers un mur, prop sur un
// passage, escalier qui débouche sur le vide, appareil Verse visible, classe refusée par Epic), avec la correction.
import { useState } from 'react'
import { CircleCheck, CircleAlert, RefreshCw, Crosshair } from '../icons'
import { ago, api } from '../api'
import { useApp, useLive, useLoad } from '../state'
import { tr, tx } from '../i18n/t'

type Constat = { rule: string; actor: string; id: string; position: number[]; message: string; fix: any }
type Zone = { id: number; name: string; kit: string | null; m2: number; missing: { category: string; have: number; need: number }[]; issues: Constat[]; ok: boolean }
type Audit = { at?: string; zones: Zone[]; outside: Constat[]; score: { ok: number; total: number }; ok: boolean } | null

const REGLES: Record<string, string> = {
  flotte: tr("flotte"), mural_loin: tr("loin du mur"), chaise_loin: tr("chaise loin de sa table"), chaise_seule: tr("chaise sans table"),
  regarde_un_mur: tr("regarde un mur"), bloque: tr("sur un passage"), escalier_vide: tr("escalier vers le vide"),
  verse_visible: tr("appareil Verse visible"), classe_refusee: tr("refusé par Epic"),
}

/** Correction lisible : position, lacet ou conseil. */
function correction(f: any): string {
  if (f?.rotation) return tr("lacet {0}°", [Math.round(f.rotation[1])])
  if (f?.location) return tr("position {0}", [f.location.map((v: number) => Math.round(v)).join(', ')])
  return f?.help ? tx(f.help) : ''
}

export function ForgeAudit({ mapId }: { mapId: number }) {
  const app = useApp()
  const { data, reload } = useLoad<{ audit: Audit }>(`/api/maps/${mapId}/audit`, [mapId])
  useLive(['audit'], reload)
  const [occupe, setOccupe] = useState(false)
  const lancer = async () => {
    setOccupe(true)
    try { await api.post(`/api/maps/${mapId}/audit`); reload() } catch (e: any) { app.toast(e.message, true) }
    setOccupe(false)
  }
  const voir = async (id: string) => {
    try { await api.post(`/api/maps/${mapId}/uefn/action`, { action: 'actor_select', args: { ids: [id] } }); app.toast(tr("Acteur sélectionné dans UEFN")) }
    catch (e: any) { app.toast(e.message, true) }
  }
  const a = data?.audit
  const ligne = (c: Constat, i: number) => (
    <li key={c.id + c.rule + i} className="audit-constat">
      <CircleAlert size={16} strokeWidth={1.5} />
      <span title={c.message}><b>{REGLES[c.rule] ?? c.rule}</b> · {c.actor}{correction(c.fix) && <span className="muted"> → {correction(c.fix)}</span>}</span>
      {c.id && <button className="iconbtn" aria-label={tr("Sélectionner dans UEFN")} data-tip={tr("Sélectionner dans UEFN")} onClick={() => voir(c.id)}><Crosshair size={16} strokeWidth={1.5} /></button>}
    </li>
  )
  return (
    <section className="card audit-habillage">
      <div className="row" style={{ alignItems: 'center', gap: 10 }}>
        <h2 style={{ flex: 1 }}>{tr("Audit d'habillage")}</h2>
        {a && <span className={'chip' + (a.ok ? ' on' : '')}>{tr("{0} / {1} zones conformes", [a.score.ok, a.score.total])}</span>}
        <button className="btn" disabled={occupe} onClick={lancer}><RefreshCw size={16} strokeWidth={1.5} />{occupe ? tr("Audit…") : tr("Lancer l'audit")}</button>
      </div>
      <p className="muted small" style={{ margin: '6px 0 12px' }}>
        {a?.at ? tr("Dernier audit {0}. Il mesure ce que contient chaque zone du plan, pas si elle est belle.", [ago(a.at)]) : tr("Aucun audit : il mesure ce que contient chaque zone du plan face à son usage, et ce qui flotte, bloque un passage ou tourne le dos à la pièce.")}
      </p>
      {a && <>
        <ul className="audit-zones">
          {a.zones.map(z => (
            <li key={z.id}>
              <div className="row" style={{ gap: 8, alignItems: 'center' }}>
                {z.ok ? <CircleCheck size={18} strokeWidth={1.5} /> : <CircleAlert size={18} strokeWidth={1.5} />}
                <b>{z.name}</b><span className="muted small">{z.kit ?? tr("sans usage")} · {tr("{0} m²", [z.m2])}</span>
              </div>
              {z.missing.length > 0 && <div className="small muted">{tr("Manque : {0}", [z.missing.map(m => `${m.category} ${m.have}/${m.need}`).join(' · ')])}</div>}
              {z.issues.length > 0 && <ul>{z.issues.map(ligne)}</ul>}
            </li>
          ))}
        </ul>
        {a.outside.length > 0 && <>
          <div className="small muted" style={{ marginTop: 10 }}>{tr("Hors des zones du plan")}</div>
          <ul>{a.outside.map(ligne)}</ul>
        </>}
      </>}
    </section>
  )
}
