// Blender dans Forge (#351) : installé au premier usage, après accord (taille annoncée), puis un essai de script isolé
// (aperçu PNG et nombre de triangles). Base des outils Texte 3D/2D, Low Mesh et 3D Studio.
// Galerie (#954) : chaque modèle (essai ou blender_build d'un agent) reste sur le PC ; aperçu 3D, envoi sur Roblox,
// insertion dans la place ouverte dans Studio, suppression.
import { lazy, Suspense, useEffect, useRef, useState } from 'react'
import { Box, Download, Play, Trash2, Upload } from '../icons'
import { useApp } from '../state'
import { api } from '../api'
import { Layer, Modal } from './ui'
import { tr } from '../i18n/t'

const Apercu3D = lazy(() => import('./ForgeBlenderApercu3D'))

type Invoke = <T = any>(cmd: string, args?: Record<string, unknown>) => Promise<T>
type Disque = { lettre: string; dossier: string; libre: number | null; actuel: boolean }
type Etat = { installe: boolean; version: string; ancienne?: string | null; taille: number; recu: number | null; decompression: boolean; disponible: boolean; raison?: string | null; dossier?: string; disques?: Disque[]; besoin?: number }

const mo = (o: number) => Math.round(o / 1_000_000)
const go = (o: number) => (o / 1e9).toFixed(1).replace('.', ',')
export const SCRIPT_ESSAI = `import bpy
# Un cube de 2 m, biseauté.
bpy.ops.mesh.primitive_cube_add(size=2)
bpy.ops.object.modifier_add(type='BEVEL')
bpy.context.object.modifiers["Bevel"].width = 0.1
`

export function ForgeBlender({ invoke, mapId, retour, allerBibliotheque }: { invoke: Invoke | null; mapId: number; retour: () => void; allerBibliotheque?: () => void }) {
  const app = useApp()
  const [etat, setEtat] = useState<Etat | null>(null)
  const [script, setScript] = useState(SCRIPT_ESSAI)
  const [nom, setNom] = useState('')
  const [galerie, setGalerie] = useState(0)
  const [essai, setEssai] = useState<{ apercu: string; triangles: number; objets: number; taille: number } | null>(null)
  const [erreur, setErreur] = useState('')
  const [occupe, setOccupe] = useState(false)
  // Disque choisi pour l'installation (#770) : par défaut celui de l'emplacement actuel.
  const [disque, setDisque] = useState('')
  const suivi = useRef<number | null>(null)
  const lire = async () => { try { const e = await invoke!<Etat>('blender_etat'); setEtat(e); return e } catch (er: any) { setErreur(/not allowed|not found|unknown/i.test(String(er)) ? tr("Mettez Forge à jour (Réglages → Vérifier les mises à jour) pour utiliser Blender.") : String(er)); return null } }
  const suivre = () => {
    if (suivi.current) return
    suivi.current = window.setInterval(async () => { const e = await lire(); if (!e || e.recu == null) { clearInterval(suivi.current!); suivi.current = null } }, 700)
  }
  useEffect(() => { if (invoke) lire().then(e => { if (e?.recu != null) suivre() }); return () => { if (suivi.current) clearInterval(suivi.current) } }, [])
  const installer = async () => {
    setErreur(''); suivre()
    // Mise à jour (#964) : même disque que l'installation existante, sans choix.
    try { await invoke!('blender_installer', !maj && choisi?.lettre ? { disque: choisi.lettre } : {}); app.toast(maj ? tr("Blender est à jour.") : tr("Blender est installé.")) } catch (er: any) { setErreur(String(er)) }
    lire()
  }
  const maj = !!etat?.ancienne
  const disques = maj ? [] : etat?.disques ?? []
  const choisi = disques.find(d => d.lettre === disque) ?? disques.find(d => d.actuel) ?? disques[0]
  const tropPetit = !!(choisi && choisi.libre != null && etat?.besoin && choisi.libre < etat.besoin)
  const tester = async () => {
    setErreur(''); setEssai(null); setOccupe(true)
    try { setEssai(await invoke!('blender_tester', { script, nom: nom.trim() || null })) } catch (er: any) { setErreur(String(er)) }
    setOccupe(false); setGalerie(n => n + 1)
  }
  return <div className="stack" style={{ gap: 16, maxWidth: 820 }}>
    <div className="row" style={{ gap: 10, alignItems: 'center' }}>
      <button className="btn" onClick={retour}>{tr("← Outils")}</button>
      <h1 className="forge-h1" style={{ margin: 0 }}>{tr("Blender")}</h1>
    </div>
    {!invoke ? <p className="muted">{tr("Blender se lance depuis POP Roblox, sur votre PC.")}</p>
      : !etat ? (erreur ? <p className="small" role="alert">{erreur}</p> : <p className="muted">{tr("Chargement…")}</p>)
      : !etat.disponible ? <p className="muted">{etat.raison ?? tr("Blender n’est proposé que sous Windows.")}</p>
      : !etat.installe ? <section className="card stack" style={{ gap: 10 }}>
        {maj ? <p style={{ margin: 0 }}>{tr("Blender {0} est installé, mais Forge utilise maintenant Blender {1} LTS. Mettez-le à jour : il s’installe sur le même disque ({2}). L’ancienne version n’est pas effacée : vous pouvez supprimer son dossier ensuite si vous ne vous en servez plus.", [etat.ancienne!, etat.version, etat.dossier ?? ''])}</p>
          : <p style={{ margin: 0 }}>{tr("Les outils 3D de Forge (texte 3D, Low Mesh, 3D Studio) utilisent Blender, logiciel libre de la Blender Foundation (licence GPL). Il n’est pas inclus dans Forge : il s’installe une seule fois, si vous le voulez.")}</p>}
        <p className="small muted" style={{ margin: 0 }}>{tr("Blender {0} LTS · téléchargé depuis download.blender.org, vérifié par son empreinte officielle, installé sur le disque choisi. Les scripts tournent isolés : sans Internet, sans accès à vos fichiers, 2 minutes au plus.", [etat.version])}</p>
        {etat.recu == null && disques.length > 0 && <div className="stack" style={{ gap: 4 }}>
          <label className="small" htmlFor="blender-disque">{tr("Disque d’installation")}</label>
          <select id="blender-disque" className="field" value={choisi?.lettre ?? ''} onChange={e => setDisque(e.target.value)} disabled={disques.length < 2}>
            {disques.map(d => <option key={d.lettre || d.dossier} value={d.lettre}>
              {(d.lettre || tr("Dossier de Forge")) + (d.libre != null ? tr(" · {0} Go libres", [go(d.libre)]) : '') + (etat.besoin && d.libre != null && d.libre < etat.besoin ? tr(" (pas assez de place)") : '')}
            </option>)}
          </select>
          {choisi && <span className="small muted">{tr("Blender sera installé dans {0}.", [choisi.dossier])}</span>}
          {tropPetit && <span className="small" role="alert" style={{ color: 'var(--danger, #c0392b)' }}>{tr("Il faut environ {0} Go libres sur le disque {1} pour installer Blender (il en reste {2} Go). Choisissez un autre disque ou libérez de la place.", [go(etat.besoin!), choisi!.lettre, go(choisi!.libre!)])}</span>}
        </div>}
        {etat.recu != null ? <div role="status">
          <progress max={etat.taille || 1} value={etat.decompression ? etat.taille : etat.recu} style={{ width: '100%' }} />
          <p className="small" style={{ margin: '4px 0 0' }}>{etat.decompression ? tr("Décompression et préparation de l’isolation…") : tr("Téléchargement : {0} / {1} Mo", [mo(etat.recu), mo(etat.taille)])}</p>
        </div> : <div className="row" style={{ justifyContent: 'flex-end' }}>
          <button className="btn pri" disabled={tropPetit} onClick={installer}><Download size={16} strokeWidth={1.6} />{maj ? (etat.taille ? tr("Mettre à jour Blender ({0} Mo)", [mo(etat.taille)]) : tr("Mettre à jour Blender")) : etat.taille ? tr("Installer Blender ({0} Mo)", [mo(etat.taille)]) : tr("Installer Blender")}</button>
        </div>}
      </section>
      : <section className="card stack" style={{ gap: 10 }}>
        <p style={{ margin: 0 }}>{tr("Blender {0} LTS est installé.", [etat.version])} {etat.dossier && <span className="small muted">({etat.dossier})</span>} <span className="small muted">{tr("Essayez un script : il tourne isolé et rend un modèle glTF et son aperçu.")}</span></p>
        <textarea className="field" rows={8} spellCheck={false} value={script} onChange={e => setScript(e.target.value)} aria-label={tr("Script Blender (Python)")} style={{ fontFamily: 'ui-monospace, Consolas, monospace', fontSize: 13 }} />
        <div className="row" style={{ justifyContent: 'flex-end', gap: 8 }}>
          <input className="field" style={{ maxWidth: 260 }} value={nom} maxLength={60} onChange={e => setNom(e.target.value)} placeholder={tr("Nom du modèle (Essai)")} aria-label={tr("Nom du modèle")} />
          <button className="btn pri" disabled={occupe || !script.trim()} onClick={tester}><Play size={16} strokeWidth={1.6} />{occupe ? tr("Blender travaille…") : tr("Lancer l’essai")}</button>
        </div>
        {essai && <div className="row" style={{ gap: 14, alignItems: 'center' }}>
          {essai.apercu && <img src={`data:image/png;base64,${essai.apercu}`} alt={tr("Aperçu du modèle")} style={{ width: 220, height: 220, borderRadius: 12, background: 'var(--bg2, #f2f2f2)' }} />}
          <div className="stack small" style={{ gap: 4 }}>
            <span><Box size={14} strokeWidth={1.6} /> {tr("{0} triangles · {1} objet(s)", [essai.triangles, essai.objets])}</span>
            <span className="muted">{tr("Fichier glTF : {0} Ko", [Math.ceil(essai.taille / 1024)])}</span>
          </div>
        </div>}
      </section>}
    {invoke && etat?.disponible && <Galerie invoke={invoke} mapId={mapId} maj={galerie} biblio={allerBibliotheque} />}
    {erreur && etat && <p className="small" role="alert" style={{ color: 'var(--danger, #c0392b)', whiteSpace: 'pre-wrap' }}>{erreur}</p>}
  </div>
}

/** Un modèle de la galerie (link/src/galerie.rs). */
type Modele = { id: string; nom: string; createur: string; date: number; triangles: number; objets: number; taille: number; fbx: string; chemin: string; textures?: string[]; publie?: number | null }
const vignettes = new Map<string, string>()
const ko = (o: number) => tr("{0} Ko", [Math.ceil(o / 1024).toLocaleString('fr-FR')])
const quand = (s: number) => new Date(s * 1000).toLocaleString('fr-FR', { dateStyle: 'short', timeStyle: 'short' })
const octets = (b64: string) => { const t = atob(b64); const u = new Uint8Array(t.length); for (let i = 0; i < t.length; i++) u[i] = t.charCodeAt(i); return u.buffer }

/** Galerie des modèles faits dans Blender (#954), relue sur le PC à l'ouverture puis toutes les 10 s (agents). */
function Galerie({ invoke, mapId, maj, biblio }: { invoke: Invoke; mapId: number; maj: number; biblio?: () => void }) {
  const [liste, setListe] = useState<Modele[] | null>(null)
  const [, setVues] = useState(0)
  const [ouvert, setOuvert] = useState<Modele | null>(null)
  const lire = async () => {
    try {
      const l = await invoke<Modele[]>('blender_galerie')
      setListe(l)
      for (const m of l) if (!vignettes.has(m.id)) {
        vignettes.set(m.id, '')
        invoke<string>('blender_fichier', { id: m.id, quoi: 'apercu.png' }).then(b => { vignettes.set(m.id, b); setVues(n => n + 1) }).catch(() => {})
      }
    } catch { setListe(l => l ?? []) }
  }
  useEffect(() => { lire(); const t = window.setInterval(lire, 10_000); return () => clearInterval(t) }, [maj])
  if (!liste) return null
  return <section className="card stack" style={{ gap: 10 }} aria-label={tr("Galerie des modèles")}>
    <div className="row" style={{ justifyContent: 'space-between', alignItems: 'baseline' }}>
      <b>{tr("Galerie des modèles")}</b>
      <span className="small muted">{tr("{0} modèle(s), gardés sur ce PC", [liste.length])}</span>
    </div>
    {!liste.length ? <p className="small muted" style={{ margin: 0 }}>{tr("Les modèles faits dans Blender (essai ci-dessus ou agent avec blender_build) apparaîtront ici.")}</p>
      : <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(170px, 1fr))', gap: 10 }}>
        {liste.map(m => <button key={m.id} className="card stack" style={{ gap: 4, padding: 8, textAlign: 'left', cursor: 'pointer' }} onClick={() => setOuvert(m)} aria-label={tr("Ouvrir {0}", [m.nom])}>
          {vignettes.get(m.id) ? <img src={`data:image/png;base64,${vignettes.get(m.id)}`} alt="" style={{ width: '100%', aspectRatio: '1', objectFit: 'contain', borderRadius: 8, background: 'var(--bg2, #f2f2f2)' }} />
            : <div style={{ width: '100%', aspectRatio: '1', borderRadius: 8, background: 'var(--bg2, #f2f2f2)' }} />}
          <b className="small" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{m.nom}</b>
          <span className="small muted">{tr("{0} triangles · {1} objet(s)", [m.triangles.toLocaleString('fr-FR'), m.objets])}</span>
          <span className="small muted">{quand(m.date)} · {ko(m.taille)}</span>
          <span className="small muted">{tr("Par {0}", [m.createur])}</span>
        </button>)}
      </div>}
    {ouvert && <Fiche invoke={invoke} mapId={mapId} m={ouvert} biblio={biblio} fermer={() => setOuvert(null)} retire={() => { setOuvert(null); lire() }} publie={a => { setOuvert({ ...ouvert, publie: a }); lire() }} />}
  </section>
}

/** Ce que POP sait d'un modèle envoyé sur Roblox (server/src/blender_roblox.rs). */
type EnvoiRoblox = { envoye: boolean; asset_id?: number; moderation?: string; moderation_fr?: string; attendu_studs?: number[] | null; textures?: Record<string, number> }

/** Un modèle ouvert : aperçu 3D, détails, envoi sur Roblox (Assets API) puis insertion dans la place ouverte dans
 * Roblox Studio (journalisée et annulable), suppression. */
function Fiche({ invoke, mapId, m, fermer, retire }: { invoke: Invoke; mapId: number; m: Modele; fermer: () => void; retire: () => void; publie: (a: number) => void; biblio?: () => void }) {
  const app = useApp()
  const [glb, setGlb] = useState<ArrayBuffer | null>(null)
  const [erreur, setErreur] = useState('')
  const [occupe, setOccupe] = useState('')
  const [envoi, setEnvoi] = useState<EnvoiRoblox | null>(null)
  const [consigne, setConsigne] = useState('')
  useEffect(() => { invoke<string>('blender_fichier', { id: m.id, quoi: 'modele.glb' }).then(b => setGlb(octets(b))).catch(e => setErreur(String(e))) }, [m.id])
  const lireEnvoi = () => api.get<EnvoiRoblox>(`/api/maps/${mapId}/blender/roblox/${m.id}`).then(setEnvoi).catch(() => setEnvoi({ envoye: false }))
  useEffect(() => { lireEnvoi() }, [m.id])
  const envoyer = async () => {
    setErreur(''); setConsigne(''); setOccupe('envoi')
    try {
      const r = await api.post<EnvoiRoblox & { message?: string }>(`/api/maps/${mapId}/blender/roblox/${m.id}`, {})
      app.toast(tr("Modèle envoyé sur Roblox : asset {0}", [r.asset_id ?? '']))
      await lireEnvoi()
    } catch (er: any) { setErreur(er?.message ?? String(er)) }
    setOccupe('')
  }
  const inserer = async () => {
    setErreur(''); setConsigne(''); setOccupe('insertion')
    try {
      const r = await api.post<any>(`/api/maps/${mapId}/blender/roblox/${m.id}/inserer`, {})
      if (r?.queued) setConsigne(r.message)
      else {
        app.toast(tr("Modèle mis dans la place (annulable dans le journal)"))
        const t = Array.isArray(r?.taille_studs) ? r.taille_studs.map((x: number) => x.toFixed(1).replace('.', ',')).join(' × ') : ''
        setConsigne([t && tr("Taille dans Studio : {0} studs.", [t]), typeof r?.echelle === 'number' && tr("Échelle corrigée × {0} (Roblox l’avait importé à une autre taille).", [r.echelle.toFixed(2).replace('.', ',')])].filter(Boolean).join(' '))
      }
    } catch (er: any) { setErreur(er?.message ?? String(er)) }
    setOccupe('')
  }
  const supprimer = async () => {
    if (!confirm(tr("Supprimer « {0} » de la galerie ? Ses fichiers sont effacés de ce PC (un asset déjà envoyé sur Roblox reste).", [m.nom]))) return
    try { await invoke('blender_supprimer', { id: m.id }); vignettes.delete(m.id); app.toast(tr("Modèle supprimé.")); retire() } catch (er: any) { setErreur(String(er)) }
  }
  const refuse = envoi?.moderation === 'Rejected'
  return <Layer><Modal onClose={fermer} label={m.nom}>
    <div className="stack" style={{ gap: 12 }}>
      <h2 style={{ margin: 0 }}>{m.nom}</h2>
      {glb ? <Suspense fallback={<p className="muted">{tr("Chargement…")}</p>}><Apercu3D glb={glb} nom={m.nom} /></Suspense>
        : !erreur && <p className="muted">{tr("Chargement…")}</p>}
      <div className="stack small" style={{ gap: 2 }}>
        <span><Box size={14} strokeWidth={1.6} /> {tr("{0} triangles · {1} objet(s)", [m.triangles.toLocaleString('fr-FR'), m.objets])}</span>
        <span className="muted">{tr("Créé le {0} par {1}", [quand(m.date), m.createur])}</span>
        <span className="muted">{tr("Fichier glTF : {0} Ko", [Math.ceil(m.taille / 1024)])}{m.fbx ? ` · ${m.fbx}` : ''}</span>
        {!!m.textures?.length && <span className="muted">{tr("Textures : {0}", [m.textures.join(', ')])}</span>}
        {envoi?.envoye ? <span>{tr("Sur Roblox : asset {0}, {1}", [envoi.asset_id ?? '', envoi.moderation_fr ?? ''])}</span>
          : envoi && <span className="muted">{tr("Pas encore envoyé sur Roblox. L’envoi vérifie d’abord les limites de Roblox (20 000 triangles par maillage, 20 Mo).")}</span>}
      </div>
      {consigne && <p className="small" style={{ margin: 0 }}>{consigne}</p>}
      {erreur && <p className="small" role="alert" style={{ color: 'var(--danger, #c0392b)', margin: 0, whiteSpace: 'pre-wrap' }}>{erreur}</p>}
      <div className="row" style={{ gap: 8, justifyContent: 'flex-end', flexWrap: 'wrap' }}>
        <button className="btn" onClick={supprimer}><Trash2 size={15} strokeWidth={1.6} />{tr("Supprimer")}</button>
        <button className="btn" disabled={!!occupe || !m.fbx || !app.canEdit} title={!m.fbx ? tr("Ce modèle n’a pas de FBX à envoyer.") : undefined} onClick={envoyer}>
          <Upload size={15} strokeWidth={1.6} />{occupe === 'envoi' ? tr("Envoi…") : envoi?.envoye ? tr("Renvoyer sur Roblox") : tr("Envoyer sur Roblox")}</button>
        <button className="btn pri" disabled={!!occupe || !envoi?.envoye || refuse || !app.canEdit} title={!envoi?.envoye ? tr("Envoyez d’abord le modèle sur Roblox.") : refuse ? tr("Refusé par la modération de Roblox.") : undefined} onClick={inserer}>
          <Download size={15} strokeWidth={1.6} />{occupe === 'insertion' ? tr("Insertion…") : tr("Mettre dans Studio")}</button>
      </div>
    </div>
  </Modal></Layer>
}
