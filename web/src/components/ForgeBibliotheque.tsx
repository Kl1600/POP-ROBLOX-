import { useRef, useState } from 'react'
import { Download, Lock, Globe, PackagePlus, Upload, Box, Music, Image as ImageIcon, FolderOpen } from '../icons'
import { api } from '../api'
import { useApp, useLoad } from '../state'
import { tr } from '../i18n/t'

// Bibliothèque de Forge (#382, #462) : tout asset est public (décision du 27/11) ; « Public » montre ceux de tous,
// « Mes assets » les vôtres, même publics. On les ajoute au projet UEFN de n'importe laquelle de ses maps.
// #92 : aperçus (image affichée, son écoutable, 3D : nom et taille) et envoi avec déclaration de droits.
type Onglet = 'public' | 'mine'

function taille(o: number) {
  return o >= 1048576 ? `${(o / 1048576).toFixed(1)} Mo` : `${Math.max(1, Math.round(o / 1024))} Ko`
}

const IMAGES = ['png', 'jpg', 'jpeg']
const SONS = ['wav', 'ogg', 'mp3']

/** Aperçu d'un asset : l'image elle-même, un lecteur pour un son ; la 3D (et le TGA, que le navigateur n'affiche pas) a une icône. */
function Apercu({ a }: { a: any }) {
  const k = String(a.kind).toLowerCase()
  if (IMAGES.includes(k)) return <img className="asset-img" src={`/api/assets/${a.id}/download`} alt={a.title || a.name} loading="lazy" />
  // Modèle Blender publié depuis Forge (#955) : son aperçu rendu.
  if (a.apercu != null) return <img className="asset-img" src={`/api/assets/${a.id}/files/${a.apercu}`} alt={a.title || a.name} title={a.description || undefined} loading="lazy" />
  const Icone = SONS.includes(k) ? Music : k === 'tga' ? ImageIcon : Box
  return <div className="asset-img asset-ico" aria-hidden="true"><Icone size={26} strokeWidth={1.25} /></div>
}

// Types acceptés (#779) : importables dans UEFN ; dans un dossier, aussi leurs compagnons (#804 : .mtl d'un OBJ, glTF),
// gardés dans POP mais pas importés. Le reste d'un dossier (licences, .blend, .uasset, Thumbs.db…) est ignoré.
const TYPES = ['fbx', 'obj', 'png', 'jpg', 'jpeg', 'tga', 'wav', 'ogg', 'mp3']
const COMPAGNONS = ['mtl', 'glb', 'gltf', 'bin']
const ext = (n: string) => n.includes('.') ? n.split('.').pop()!.toLowerCase() : ''

/** Fichier à envoyer, avec son chemin relatif (dossier choisi : webkitRelativePath). */
type AEnvoyer = { f: File; path: string }
/** Un asset à envoyer (#804) : un dossier d'assets en donne un par sous-dossier. `refus` : pas envoyable (raison). */
type Lot = { id: number; titre: string; fs: AEnvoyer[]; dossier: boolean; etat?: string; refus?: string }

const poids = (fs: AEnvoyer[]) => fs.reduce((s, x) => s + x.f.size, 0)

/** Range les fichiers d'un dossier choisi (#804). Le dossier a des fichiers importables à sa racine (ou pas de
 * sous-dossier) : un seul asset. Sinon : un asset par sous-dossier, titré de son nom ; les fichiers posés à la racine
 * sont ignorés. Fichiers cachés, `__MACOSX` et types inconnus : ignorés, listés. */
function ranger(tous: File[]): { lots: Lot[]; ignores: string[] } {
  const ignores: string[] = []
  const gardes: { f: File; segs: string[] }[] = []
  for (const f of tous) {
    const segs = String((f as any).webkitRelativePath || f.name).split(/[\\/]/).filter(Boolean)
    const e = ext(f.name)
    if (segs.some(c => c.startsWith('.') || c === '__MACOSX')) ignores.push(segs.join('/'))
    else if (!TYPES.includes(e) && !COMPAGNONS.includes(e)) ignores.push(segs.join('/'))
    else gardes.push({ f, segs })
  }
  const haut = gardes[0]?.segs[0] ?? ''
  const racine = gardes.filter(g => g.segs.length <= 2)
  const unSeul = !gardes.some(g => g.segs.length > 2) || racine.some(g => TYPES.includes(ext(g.f.name)))
  if (unSeul) {
    if (!gardes.length) return { lots: [], ignores }
    return { lots: [{ id: 0, titre: haut, dossier: true, fs: gardes.map(g => ({ f: g.f, path: g.segs.join('/') })) }], ignores }
  }
  const groupes = new Map<string, AEnvoyer[]>()
  for (const g of gardes) {
    if (g.segs.length <= 2) { ignores.push(g.segs.join('/')); continue }
    const nom = g.segs[1]
    if (!groupes.has(nom)) groupes.set(nom, [])
    groupes.get(nom)!.push({ f: g.f, path: g.segs.slice(1).join('/') })
  }
  const lots = [...groupes.entries()].sort((x, y) => x[0].localeCompare(y[0])).map(([nom, fs], id) => ({
    id, titre: nom, fs, dossier: true,
    refus: fs.some(x => TYPES.includes(ext(x.path))) ? undefined : tr("Aucun fichier importable (FBX, OBJ, image ou son) : pas envoyé."),
  }))
  return { lots, ignores }
}

/** Envoi d'assets (#92, #779, #804) : un fichier, un dossier, ou un dossier d'assets (un asset par sous-dossier), par
 * POP en morceaux ; titre obligatoire ; refusé sans déclaration de droits ni accord de partage public (#462). Les
 * assets partent l'un après l'autre ; un échec n'arrête pas les suivants et reste affiché avec sa raison. */
function Envoi({ studioId, fini }: { studioId: number; fini: () => void }) {
  const app = useApp()
  const fichier = useRef<HTMLInputElement>(null)
  const dossier = useRef<HTMLInputElement>(null)
  const [lots, setLots] = useState<Lot[]>([])
  const [ignores, setIgnores] = useState<string[]>([])
  const [droits, setDroits] = useState('')
  const [partage, setPartage] = useState(false)
  const [occupe, setOccupe] = useState(false)
  const [progres, setProgres] = useState('')
  const [bilan, setBilan] = useState('')
  const maj = (id: number, p: Partial<Lot>) => setLots(ls => ls.map(l => l.id === id ? { ...l, ...p } : l))
  const choisir = (liste: FileList | null, enDossier: boolean) => {
    const tous = Array.from(liste ?? [])
    setBilan('')
    if (!enDossier) {
      setIgnores([])
      setLots(tous.slice(0, 1).map(f => ({ id: 0, titre: f.name.replace(/\.[^.]+$/, ''), dossier: false, fs: [{ f, path: f.name }] })))
      return
    }
    const r = ranger(tous)
    setLots(r.lots); setIgnores(r.ignores)
    if (!r.lots.length) app.toast(tr("Aucun fichier accepté dans ce dossier (FBX, OBJ, PNG, JPG, TGA, WAV, OGG, MP3, et MTL, GLB, GLTF, BIN à côté)."), true)
  }
  const vider = () => {
    setLots([]); setIgnores([]); setProgres('')
    if (fichier.current) fichier.current.value = ''
    if (dossier.current) dossier.current.value = ''
  }
  const envoyables = lots.filter(l => !l.refus)
  /** Un asset : fiche, morceaux de chaque fichier, confirmation. Rend les fichiers que POP a ignorés. */
  const envoyerLot = async (l: Lot, rang: string) => {
    const base = { title: l.titre.trim(), rights: droits.trim(), partage_public: partage }
    const r = await api.post(`/api/studios/${studioId}/assets`, l.dossier
      ? { ...base, files: l.fs.map(x => ({ path: x.path, size: x.f.size })) }
      : { ...base, name: l.fs[0].f.name, size: l.fs[0].f.size })
    const morceau: number = r.morceau || 8 * 1048576
    // POP rend les fichiers gardés, avec leur rang : il peut en ignorer (nom illisible, en double, trop gros).
    const parChemin = new Map(l.fs.map(x => [x.path, x]))
    const fichiers: { n: number; path: string; x: AEnvoyer }[] = (r.files || []).map((f: any, i: number) =>
      ({ n: f.n, path: f.path, x: l.dossier ? (parChemin.get(f.path) ?? l.fs[i]) : l.fs[0] }))
    const total = fichiers.reduce((s, f) => s + f.x.f.size, 0) || 1
    let envoye = 0
    for (const { n, x } of fichiers) {
      for (let o = 0; o < x.f.size; o += morceau) {
        const bout = x.f.slice(o, Math.min(o + morceau, x.f.size))
        await api.putRaw(`/api/assets/${r.id}/files/${n}?offset=${o}`, bout)
        envoye += bout.size
        setProgres(`${rang}${Math.round((envoye / total) * 100)} %`)
      }
    }
    await api.post(`/api/assets/${r.id}/confirm`)
    return (r.ignores || []) as string[]
  }
  const envoyer = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!envoyables.length) return
    if (envoyables.some(l => !l.titre.trim())) { app.toast(tr("Donnez un titre à chaque asset."), true); return }
    if (!droits.trim()) { app.toast(tr("Déclarez d'où vient ce fichier et vos droits dessus."), true); return }
    setOccupe(true); setBilan('')
    let ok = 0
    const echecs: number[] = []
    const ignoresPop: string[] = []
    for (const [i, l] of envoyables.entries()) {
      const rang = envoyables.length > 1 ? tr("{0}/{1} · ", [i + 1, envoyables.length]) : ''
      setProgres(rang)
      maj(l.id, { etat: tr("Envoi…") })
      try {
        ignoresPop.push(...await envoyerLot(l, rang))
        ok++
        maj(l.id, { etat: tr("Publié") })
      } catch (er: any) {
        echecs.push(l.id)
        maj(l.id, { etat: tr("Échec : {0}", [er?.message || String(er)]) })
      }
    }
    setOccupe(false); setProgres('')
    const morceaux = [
      ok ? tr("{0} asset(s) publié(s) dans la bibliothèque.", [ok]) : '',
      echecs.length ? tr("{0} en échec : corrigez ou réessayez ci-dessous.", [echecs.length]) : '',
      lots.some(l => l.refus) ? tr("Pas envoyé(s), sans fichier importable : {0}.", [lots.filter(l => l.refus).map(l => l.titre).join(', ')]) : '',
      ignoresPop.length ? tr("Ignorés par POP : {0}.", [ignoresPop.join(', ')]) : '',
    ].filter(Boolean)
    setBilan(morceaux.join(' '))
    if (ok) fini()
    if (!echecs.length) { app.toast(envoyables.length === 1 ? tr("{0} est publié dans la bibliothèque", [envoyables[0].titre.trim()]) : morceaux[0]); vider() }
    else {
      app.toast(morceaux.slice(0, 2).join(' '), true)
      // Restent les assets en échec (et ceux non envoyables), avec leur raison : on peut corriger et renvoyer.
      setLots(ls => ls.filter(l => echecs.includes(l.id) || l.refus))
    }
  }
  const plusieurs = lots.length > 1
  const resume = !lots.length ? tr("Un fichier (FBX, OBJ, PNG, JPG, TGA, WAV, OGG ou MP3), un dossier (mesh et textures), ou un dossier d'assets (un asset par sous-dossier)")
    : plusieurs ? tr("{0} assets (un par sous-dossier), {1}", [lots.length, taille(poids(lots.flatMap(l => l.fs)))])
    : lots[0].dossier ? tr("{0} : {1} fichier(s), {2}", [lots[0].titre, lots[0].fs.length, taille(poids(lots[0].fs))])
    : `${lots[0].fs[0].f.name} · ${taille(lots[0].fs[0].f.size)}`
  return <form className="card stack" style={{ padding: 16, gap: 10 }} onSubmit={envoyer}>
    <div style={{ display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap' }}>
      <input ref={fichier} type="file" hidden accept=".fbx,.obj,.png,.jpg,.jpeg,.tga,.wav,.ogg,.mp3" onChange={e => choisir(e.target.files, false)} aria-label={tr("Fichier")} />
      <input ref={dossier} type="file" hidden multiple {...({ webkitdirectory: '', directory: '' } as any)} onChange={e => choisir(e.target.files, true)} aria-label={tr("Dossier")} />
      <button type="button" className="btn" disabled={occupe} onClick={() => fichier.current?.click()}><Upload size={16} strokeWidth={1.5} />{tr("Choisir un fichier")}</button>
      <button type="button" className="btn" disabled={occupe} onClick={() => dossier.current?.click()} title={tr("Un dossier qui contient un sous-dossier par asset donne un asset par sous-dossier.")}><FolderOpen size={16} strokeWidth={1.5} />{tr("Choisir un dossier")}</button>
      <span className={lots.length ? '' : 'muted'} style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{resume}</span>
    </div>
    {plusieurs ? <div className="stack" style={{ gap: 6 }}>
      {lots.map(l => <div key={l.id} style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
        <input className="field" style={{ height: 32, flex: '1 1 220px' }} value={l.titre} maxLength={120} disabled={!!l.refus || occupe}
          onChange={e => maj(l.id, { titre: e.target.value })} aria-label={tr("Titre de l'asset")} />
        <small className="muted">{tr("{0} fichier(s), {1}", [l.fs.length, taille(poids(l.fs))])}</small>
        {!occupe && <button type="button" className="btn" style={{ height: 32 }} onClick={() => setLots(ls => ls.filter(x => x.id !== l.id))}>{tr("Retirer")}</button>}
        {(l.refus || l.etat) && <small style={{ flexBasis: '100%' }} className={l.refus || l.etat?.startsWith(tr("Échec")) ? '' : 'muted'}>{l.refus || l.etat}</small>}
      </div>)}
    </div>
    : <input className="field" style={{ height: 36 }} value={lots[0]?.titre ?? ''} maxLength={120} required disabled={!lots.length}
        onChange={e => lots[0] && maj(lots[0].id, { titre: e.target.value })}
        placeholder={tr("Titre (obligatoire) : ex. « Brainrot géant »")} aria-label={tr("Titre")} />}
    {!plusieurs && (lots[0]?.refus || lots[0]?.etat) && <small>{lots[0].refus || lots[0].etat}</small>}
    {ignores.length > 0 && <details className="small muted">
      <summary>{tr("{0} fichier(s) ignoré(s) : type non accepté, caché, ou posé à la racine du dossier d'assets", [ignores.length])}</summary>
      <div style={{ maxHeight: 120, overflow: 'auto', marginTop: 4 }}>{ignores.map(i => <div key={i}>{i}</div>)}</div>
    </details>}
    <input className="field" style={{ height: 36 }} value={droits} maxLength={300} onChange={e => setDroits(e.target.value)}
      placeholder={tr("Droits : ex. « Créé par moi », « Acheté sur Fab, licence standard »")} aria-label={tr("Déclaration de droits")} />
    <label className="row small" style={{ gap: 8, alignItems: 'flex-start' }}><input type="checkbox" checked={partage} onChange={e => setPartage(e.target.checked)} style={{ marginTop: 2 }} />
      <span>{tr("Tout asset est public dans POP : je confirme avoir le droit de partager ce fichier avec tous les utilisateurs (créé par moi, ou licence libre).")}</span></label>
    {bilan && <small>{bilan}</small>}
    <div><button className="btn pri" disabled={!envoyables.length || envoyables.some(l => !l.titre.trim()) || occupe || !partage}>
      {occupe ? tr("Envoi {0}", [progres]) : envoyables.length > 1 ? tr("Envoyer les {0} assets", [envoyables.length]) : tr("Envoyer")}</button></div>
  </form>
}

export function ForgeBibliotheque({ mapId, studioId }: { mapId: number | null; studioId: number | null }) {
  const app = useApp()
  const [onglet, setOnglet] = useState<Onglet>('public')
  const [q, setQ] = useState('')
  // Recherche par titre (#779) : côté serveur (q), et filtre immédiat ici en attendant la réponse.
  const url = `/api/me/assets?tab=${onglet}&q=${encodeURIComponent(q.trim())}`
  const { data, reload } = useLoad<any>(url, [url])
  const [occupe, setOccupe] = useState<number | null>(null)

  // Un ancien asset privé ou « studio » (d'avant le 27/11) peut seulement devenir public.
  const publier = async (a: any) => {
    if (!confirm(tr("Publier « {0} » ? Tous les utilisateurs de POP pourront le voir et l'importer.", [a.title || a.name]))) return
    try { await api.post(`/api/assets/${a.id}/visibility`, { visibility: 'public' }); app.toast(tr("{0} est public", [a.title || a.name])); reload() }
    catch (e: any) { app.toast(e.message, true) }
  }
  const ajouter = async (a: any) => {
    if (!mapId) { app.toast(tr("Choisissez une map."), true); return }
    setOccupe(a.id)
    try { await api.post(`/api/maps/${mapId}/uefn/action`, { action: 'asset_import', args: { asset_id: a.id } }); app.toast(tr("{0} : import envoyé à UEFN", [a.title || a.name])) }
    catch (e: any) { app.toast(e.message, true) }
    setOccupe(null)
  }

  const liste: any[] = (data?.assets ?? []).filter((a: any) => !q || `${a.title} ${a.name}`.toLowerCase().includes(q.toLowerCase().trim()))
  const onglets: [Onglet, string][] = [['public', tr("Public")], ['mine', tr("Mes assets")]]
  return <div className="stack" style={{ gap: 18 }}>
    <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
      <div className="tabs" role="tablist">
        {onglets.map(([k, l]) => <button key={k} role="tab" aria-selected={onglet === k} className={onglet === k ? 'on' : ''} onClick={() => setOnglet(k)}>{l}</button>)}
      </div>
      <div style={{ flex: 1 }} />
      <input className="field" style={{ width: 240, height: 36 }} placeholder={tr("Rechercher")} value={q} onChange={e => setQ(e.target.value)} aria-label={tr("Rechercher")} />
    </div>
    {onglet === 'mine' && studioId && <Envoi studioId={studioId} fini={reload} />}
    <p className="muted" style={{ margin: 0 }}>{onglet === 'mine' ? tr("Tout ce que vous envoyez, ou que POP crée pour vous, est public : chacun peut le réutiliser. Ici, seulement les vôtres.") : tr("Les assets de tous les utilisateurs de POP, à ajouter à vos projets.")}</p>
    {data && liste.length === 0 && <div className="card muted" style={{ padding: 24, textAlign: 'center' }}>
      {onglet === 'mine' ? tr("Aucun asset pour l'instant. Ceux que vous envoyez, ou que POP crée pour vous, arrivent ici.") : tr("Aucun asset.")}
    </div>}
    <div className="stack" style={{ gap: 8 }}>
      {liste.map(a => {
        const prive = a.visibility && a.visibility !== 'public'
        const Icone = prive ? Lock : Globe
        return <div key={a.id} className="card" style={{ display: 'flex', alignItems: 'center', gap: 12, padding: '10px 16px 10px 10px' }}>
          <Apercu a={a} />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', display: 'flex', gap: 6, alignItems: 'center' }}><Icone size={14} strokeWidth={1.5} aria-hidden="true" />{a.title || a.name}</div>
            <small className="muted">{[a.title && a.title !== a.name ? a.name : '', a.files > 1 ? tr("dossier, {0} fichiers", [a.files]) : a.kind, taille(a.size), a.pop ? 'POP' : ''].filter(Boolean).join(' · ')}</small>
            {SONS.includes(String(a.kind).toLowerCase()) && <audio controls preload="none" src={`/api/assets/${a.id}/download`} style={{ display: 'block', height: 32, marginTop: 6, maxWidth: '100%' }} />}
          </div>
          {a.mine && prive && <button className="btn" onClick={() => publier(a)}>{tr("Rendre public")}</button>}
          <a className="iconbtn" href={`/api/assets/${a.id}/download`} title={tr("Télécharger")} aria-label={tr("Télécharger")}><Download size={18} strokeWidth={1.5} /></a>
          <button className="btn" disabled={occupe === a.id || !mapId} onClick={() => ajouter(a)} title={mapId ? '' : tr("Choisissez une map.")}>
            <PackagePlus size={16} strokeWidth={1.5} />{occupe === a.id ? tr("Ajout…") : tr("Ajouter au projet")}
          </button>
        </div>
      })}
    </div>
  </div>
}
