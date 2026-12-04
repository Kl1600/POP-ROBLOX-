// Brief de style de la map (#816) : ce que l'IA lit avant de dessiner le plan ou de construire. L'expérience en
// entrant, le thème, le kit Fortnite principal (et un secondaire), la palette, l'ambiance, les interdits et 2 à 6
// images de référence fournies par l'humain.
import { useEffect, useRef, useState } from 'react'
import { LayoutGrid, Paintbrush, Pencil, Plus, Trash2 } from '../icons'
import { api } from '../api'
import { useApp, useLive, useLoad } from '../state'
import { CardHead } from './ui'
import { tr } from '../i18n/t'

type Ref = { id: number; name: string; url: string | null }
type Brief = {
  written: boolean; experience: string; theme: string; kit_main: string; kit_second: string; palette: string[]
  ambiance: string; forbidden: string[]; refs: Ref[]; updated_by?: string | null
}

type Apercu = {
  kit: string; title: string; mood: string; palette: string[]; images: string[]
  match?: { score: number; reason: string }
}

// Au plus 4 kits suggérés en tête de galerie (#913).
const MAX_SUGGERES = 4

const COULEUR = /^#[0-9a-fA-F]{6}$/
const MAX_COULEURS = 5

// Palette en édition (#887) : une pastille par couleur qui ouvre le sélecteur de couleur, le code #RRGGBB modifiable
// à la main à côté (signalé s'il est invalide), et de quoi ajouter (5 au plus) ou retirer une couleur.
function Palette({ couleurs, onChange }: { couleurs: string[]; onChange: (c: string[]) => void }) {
  const changer = (i: number, c: string) => onChange(couleurs.map((x, j) => j === i ? c : x))
  return (
    <div className="label">{tr("Palette (3 à 5 couleurs)")}
      <div className="brief-palette-edit">
        {couleurs.map((c, i) => {
          const ok = COULEUR.test(c.trim())
          return (
            <div key={i} className={'brief-couleur' + (ok ? '' : ' faux')}>
              <input type="color" value={ok ? c.trim().toLowerCase() : '#000000'} title={tr("Choisir la couleur")}
                aria-label={tr("Choisir la couleur {0}", [i + 1])} onChange={e => changer(i, e.target.value.toUpperCase())} />
              <input className="field" value={c} maxLength={7} spellCheck={false} aria-invalid={!ok}
                aria-label={tr("Code de la couleur {0}", [i + 1])} onChange={e => changer(i, e.target.value)} />
              <button type="button" className="btn icon" title={tr("Retirer la couleur")} aria-label={tr("Retirer la couleur")}
                onClick={() => onChange(couleurs.filter((_, j) => j !== i))}><Trash2 size={14} strokeWidth={1.5} /></button>
            </div>
          )
        })}
        {couleurs.length < MAX_COULEURS && (
          <button type="button" className="btn" onClick={() => onChange([...couleurs, '#808080'])}>
            <Plus size={16} strokeWidth={1.5} />{tr("Ajouter une couleur")}
          </button>
        )}
      </div>
      {couleurs.some(c => !COULEUR.test(c.trim())) && <span className="small brief-erreur">{tr("Code invalide : format attendu #RRGGBB.")}</span>}
    </div>
  )
}

// Galerie des kits (#894) : le bâtiment témoin de chaque kit Fortnite posé sur le vrai UEFN (vue de trois quarts, vue
// de face au survol), son ambiance et la palette tirée de ses captures. « Kit principal » remplit aussi la palette.
// Les kits qui vont avec le thème en cours d'écriture passent en tête (#913), avec la raison (classement du serveur,
// le même que list_kits).
function GalerieKits({ principal, second, texte, choisir }: {
  principal: string; second: string; texte: string; choisir: (a: Apercu, role: 'principal' | 'second') => void
}) {
  // Le classement suit le texte du brief, une fois la frappe arrêtée.
  const [q, setQ] = useState(texte)
  useEffect(() => { const t = setTimeout(() => setQ(texte), 400); return () => clearTimeout(t) }, [texte])
  const { data } = useLoad<{ kits: Apercu[] }>(`/api/kits?q=${encodeURIComponent(q.trim())}`, [q])
  const [vue, setVue] = useState<string | null>(null)
  if (!data) return <p className="small muted">{tr("Chargement des kits…")}</p>
  const suggeres = data.kits.filter(a => (a.match?.score ?? 0) > 0).slice(0, MAX_SUGGERES)
  const autres = data.kits.filter(a => !suggeres.includes(a))
  const carte = (a: Apercu) => {
    const role = a.kit === principal ? tr("Kit principal") : a.kit === second ? tr("Kit secondaire") : null
    return (
      <article key={a.kit} className={'kit-carte' + (role ? ' choisi' : '') + (suggeres.includes(a) ? ' suggere' : '')}>
        <img src={vue === a.kit ? a.images[1] : a.images[0]} alt={tr("Bâtiment témoin du kit {0}", [a.title])} loading="lazy"
          onMouseEnter={() => setVue(a.kit)} onMouseLeave={() => setVue(null)} />
        <div className="kit-corps">
          <div className="kit-titre"><strong>{a.title}</strong><span className="small muted">{a.kit}</span></div>
          <p className="small">{a.mood}</p>
          {suggeres.includes(a) && a.match?.reason && <p className="small kit-raison">{tr("Pour votre thème : {0}", [a.match.reason])}</p>}
          <div className="brief-palette">{a.palette.map(c => <span key={c} title={c} style={{ background: c }} />)}</div>
          {role && <span className="small kit-role">{role}</span>}
          <div className="row">
            <button type="button" className="btn pri" onClick={() => choisir(a, 'principal')}>{tr("Kit principal")}</button>
            <button type="button" className="btn" onClick={() => choisir(a, 'second')}>{tr("Secondaire")}</button>
          </div>
        </div>
      </article>
    )
  }
  return (
    <div className="kits-bloc">
      {suggeres.length > 0 && <>
        <div className="small kits-titre">{tr("Suggérés pour votre thème")}</div>
        <div className="kits-galerie">{suggeres.map(carte)}</div>
        <div className="small kits-titre">{tr("Tous les autres kits")}</div>
      </>}
      <div className="kits-galerie">{autres.map(carte)}</div>
    </div>
  )
}

export function BriefStyle({ mapId }: { mapId: number }) {
  const { toast } = useApp()
  const { data, reload } = useLoad<Brief>(`/api/maps/${mapId}/brief`, [mapId])
  useLive(['brief'], reload)
  const [edition, setEdition] = useState<Brief | null>(null)
  const [envoi, setEnvoi] = useState(false)
  const [galerie, setGalerie] = useState(false)
  const fichier = useRef<HTMLInputElement>(null)
  if (!data) return null

  const enregistrer = async () => {
    if (!edition) return
    const fausses = edition.palette.map(c => c.trim()).filter(c => c && !COULEUR.test(c))
    if (fausses.length) { toast(tr("Palette : code invalide ({0}). Format attendu : #RRGGBB.", [fausses.join(', ')]), true); return }
    try {
      await api.put(`/api/maps/${mapId}/brief`, {
        experience: edition.experience, theme: edition.theme, kit_main: edition.kit_main, kit_second: edition.kit_second,
        ambiance: edition.ambiance,
        palette: edition.palette.map(c => c.trim().toUpperCase()).filter(Boolean),
        forbidden: edition.forbidden.map(c => c.trim()).filter(Boolean),
      })
      setEdition(null); reload()
    } catch (e: any) { toast(e.message, true) }
  }

  const ajouter = async (f: File) => {
    setEnvoi(true)
    try {
      const r = await api.post<{ id: number; url: string }>(`/api/maps/${mapId}/brief/refs`, { name: f.name, type: f.type })
      const res = await fetch(r.url, { method: 'PUT', body: f, headers: { 'content-type': f.type } })
      if (!res.ok) {
        await api.del(`/api/maps/${mapId}/brief/refs/${r.id}`)
        throw new Error(tr("Envoi de l’image refusé par le stockage ({0}).", [res.status]))
      }
      reload()
    } catch (e: any) { toast(e.message, true) } finally { setEnvoi(false) }
  }

  const retirer = async (id: number) => {
    try { await api.del(`/api/maps/${mapId}/brief/refs/${id}`); reload() } catch (e: any) { toast(e.message, true) }
  }

  const b = edition ?? data
  const champ = (k: 'experience' | 'theme' | 'kit_main' | 'kit_second' | 'ambiance', label: string, aide: string) => (
    <label className="label">{label}
      <input className="field" value={b[k]} placeholder={aide} onChange={e => setEdition({ ...b, [k]: e.target.value })} />
    </label>
  )

  return (
    <section className="card brief-style">
      <CardHead icon={<Paintbrush size={22} strokeWidth={1.5} />} title={tr("Brief de style")}
        sub={tr("Ce que les IA lisent avant de dessiner le plan et de construire")} />
      {edition ? (
        <div className="brief-form">
          {champ('experience', tr("L’expérience en entrant"), tr("Une phrase : « un hall gigantesque, où l’on entre par une réception »"))}
          {champ('theme', tr("Thème"), tr("Ex. banque Art déco des années 30"))}
          <div className="brief-ligne">
            {champ('kit_main', tr("Kit Fortnite principal"), 'ArtDeco_Bank')}
            {champ('kit_second', tr("Kit secondaire (facultatif)"), 'HLOD_City')}
          </div>
          <button type="button" className="btn" onClick={() => setGalerie(!galerie)}>
            <LayoutGrid size={16} strokeWidth={1.5} />{galerie ? tr("Fermer la galerie des kits") : tr("Choisir dans la galerie des kits")}
          </button>
          {galerie && <GalerieKits principal={b.kit_main} second={b.kit_second}
            texte={`${b.theme} ${b.experience} ${b.ambiance}`} choisir={(a, role) => setEdition(role === 'principal'
            ? { ...b, kit_main: a.kit, kit_second: b.kit_second === a.kit ? '' : b.kit_second, palette: a.palette.map(c => c.toUpperCase()) }
            : { ...b, kit_second: a.kit === b.kit_main ? b.kit_second : a.kit })} />}
          {champ('ambiance', tr("Ambiance"), tr("Heure, lumière : fin d’après-midi dorée"))}
          <Palette couleurs={b.palette} onChange={palette => setEdition({ ...b, palette })} />
          <label className="label">{tr("Interdits (un par ligne)")}
            <textarea className="field" rows={3} value={b.forbidden.join('\n')} onChange={e => setEdition({ ...b, forbidden: e.target.value.split('\n') })} />
          </label>
          <div className="row">
            <button className="btn pri" onClick={enregistrer}>{tr("Enregistrer")}</button>
            <button className="btn" onClick={() => setEdition(null)}>{tr("Annuler")}</button>
          </div>
        </div>
      ) : !data.written ? (
        <div className="brief-vide">
          <p className="muted">{tr("Pas encore de brief : écrivez-le avant que les IA ne dessinent le plan. Trois lignes suffisent.")}</p>
          <button className="btn pri" onClick={() => setEdition({ ...data })}><Pencil size={16} strokeWidth={1.5} />{tr("Écrire le brief")}</button>
        </div>
      ) : (
        <div className="brief-lu">
          {data.experience && <p className="brief-exp">{tr("« {0} »", [data.experience])}</p>}
          <dl>
            {data.theme && <><dt>{tr("Thème")}</dt><dd>{data.theme}</dd></>}
            {data.kit_main && <><dt>{tr("Kit")}</dt><dd>{data.kit_main}{data.kit_second ? ` · ${data.kit_second}` : ''}</dd></>}
            {data.ambiance && <><dt>{tr("Ambiance")}</dt><dd>{data.ambiance}</dd></>}
            {data.palette.length > 0 && <><dt>{tr("Palette")}</dt><dd className="brief-palette">{data.palette.map(c => <span key={c} title={c} style={{ background: c }} />)}</dd></>}
            {data.forbidden.length > 0 && <><dt>{tr("Interdits")}</dt><dd>{data.forbidden.join(' · ')}</dd></>}
          </dl>
          <button className="btn" onClick={() => setEdition({ ...data })}><Pencil size={16} strokeWidth={1.5} />{tr("Modifier")}</button>
        </div>
      )}
      <div className="brief-refs">
        <div className="small muted">{tr("Images de référence ({0} / 6)", [data.refs.length])}</div>
        <div className="brief-vignettes">
          {data.refs.map(r => (
            <figure key={r.id}>
              {r.url ? <img src={r.url} alt={r.name} /> : <div className="muted small">{r.name}</div>}
              <button className="btn icon" title={tr("Retirer")} aria-label={tr("Retirer")} onClick={() => retirer(r.id)}><Trash2 size={14} strokeWidth={1.5} /></button>
            </figure>
          ))}
          {data.refs.length < 6 && (
            <button className="btn brief-ajout" disabled={envoi} onClick={() => fichier.current?.click()}>
              <Plus size={18} strokeWidth={1.5} />{envoi ? tr("Envoi…") : tr("Ajouter une image")}
            </button>
          )}
        </div>
        <input ref={fichier} type="file" accept="image/png,image/jpeg,image/webp" hidden
          onChange={e => { const f = e.target.files?.[0]; e.target.value = ''; if (f) ajouter(f) }} />
      </div>
    </section>
  )
}
