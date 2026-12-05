// Outil Texte 2D (#324, #514, #560) : un titre de map ou un logo en image transparente (PNG). Dessiné directement
// dans Forge, sans Blender : aperçu en direct, puis Forge garde le PNG sur le PC et l'importe dans le projet UEFN
// (action journalisée et annulable, #90). Polices libres (OFL) : Poppins et Anton.
import { useEffect, useRef, useState } from 'react'
import { Upload } from '../icons'
import { api } from '../api'
import { useApp } from '../state'
import { tr } from '../i18n/t'

type Invoke = <T = any>(cmd: string, args?: Record<string, unknown>) => Promise<T>
const POLICES: Record<string, { fichier: string; famille: string; licence: string }> = {
  poppins: { fichier: '/polices/Poppins-Bold.ttf', famille: 'POP Poppins', licence: 'Poppins (Indian Type Foundry), SIL Open Font License 1.1' },
  anton: { fichier: '/polices/Anton-Regular.ttf', famille: 'POP Anton', licence: 'Anton (The Anton Project Authors), SIL Open Font License 1.1' },
}
const charge = new Map<string, Promise<void>>()
function police(k: string) {
  const p = POLICES[k]
  if (!charge.has(k)) charge.set(k, new FontFace(p.famille, `url(${p.fichier})`).load().then(f => { document.fonts.add(f) }))
  return charge.get(k)!
}

type Reglages = { texte: string; police: string; couleur: string; contour: boolean; couleurContour: string; largeur: number }

/** Dessine le texte (une ou plusieurs lignes) sur un fond transparent, recadré au plus près avec une marge. */
export function dessiner(c: HTMLCanvasElement, r: Reglages) {
  const lignes = r.texte.split('\n').map(l => l.trim()).filter(Boolean)
  const g = c.getContext('2d')!
  const fam = `"${POLICES[r.police].famille}", sans-serif`
  const base = 400
  g.font = `${base}px ${fam}`
  const larg = Math.max(1, ...lignes.map(l => g.measureText(l).width))
  const trait = r.contour ? base * 0.08 : 0
  const marge = base * 0.12 + trait
  const hLigne = base * 1.15
  const echelle = r.largeur / (larg + 2 * marge)
  c.width = r.largeur
  c.height = Math.max(16, Math.round((lignes.length * hLigne + 2 * marge) * echelle))
  g.clearRect(0, 0, c.width, c.height)
  g.save()
  g.scale(echelle, echelle)
  g.font = `${base}px ${fam}`
  g.textAlign = 'center'
  g.textBaseline = 'middle'
  g.lineJoin = 'round'
  lignes.forEach((l, i) => {
    const x = (larg + 2 * marge) / 2, y = marge + hLigne * (i + 0.5)
    if (r.contour) { g.lineWidth = trait * 2; g.strokeStyle = r.couleurContour; g.strokeText(l, x, y) }
    g.fillStyle = r.couleur
    g.fillText(l, x, y)
  })
  g.restore()
}

export function ForgeTexte({ invoke, mapId, retour }: { invoke: Invoke | null; mapId: number; retour: () => void; allerBlender?: () => void }) {
  const app = useApp()
  const [r, setR] = useState<Reglages>({ texte: '', police: 'poppins', couleur: '#ffcc00', contour: true, couleurContour: '#000000', largeur: 2048 })
  const [dossier, setDossier] = useState('')
  const [occupe, setOccupe] = useState(false)
  const [erreur, setErreur] = useState('')
  const [pret, setPret] = useState(0)
  const toile = useRef<HTMLCanvasElement>(null)
  const maj = (k: keyof Reglages, v: any) => setR(x => ({ ...x, [k]: v }))
  // Aperçu en direct : redessiné à chaque réglage, une fois la police chargée.
  useEffect(() => { police(r.police).then(() => setPret(p => p + 1)).catch(() => setErreur(tr("Police introuvable."))) }, [r.police])
  useEffect(() => { if (toile.current && r.texte.trim()) dessiner(toile.current, r) }, [r, pret])
  const importer = async () => {
    if (!toile.current || !r.texte.trim()) return
    setErreur(''); setOccupe(true)
    try {
      const png = toile.current.toDataURL('image/png').split(',')[1]
      const g = await invoke!<{ chemin: string; nom: string }>('creation_garder', { base: `Texte2D_${r.texte}`, extension: 'png', donnees: png, licence: `Police : ${POLICES[r.police].licence}` })
      await api.post(`/api/maps/${mapId}/uefn/action`, { action: 'asset_import', args: { local_path: g.chemin, filename: g.nom, folder: dossier.trim() } })
      app.toast(tr("{0} : import envoyé à UEFN (annulable dans le journal)", [g.nom]))
    } catch (er: any) {
      const m = er?.message ?? String(er)
      setErreur(/not allowed|not found|unknown/i.test(m) ? tr("Mettez Forge à jour (Réglages → Vérifier les mises à jour) pour importer le texte.") : m)
    }
    setOccupe(false)
  }
  const n = r.texte.trim()
  return <div className="stack" style={{ gap: 16, maxWidth: 900 }}>
    <div className="row" style={{ gap: 10, alignItems: 'center' }}>
      <button className="btn" onClick={retour}>{tr("← Outils")}</button>
      <h1 className="forge-h1" style={{ margin: 0 }}>{tr("Texte 2D")}</h1>
    </div>
    {!invoke ? <p className="muted">{tr("Cet outil tourne dans POP Roblox, sur votre PC.")}</p>
      : <div className="row" style={{ gap: 16, alignItems: 'flex-start', flexWrap: 'wrap' }}>
        <div className="card stack" style={{ gap: 10, flex: '1 1 340px' }}>
          <label className="stack" style={{ gap: 4 }}><span className="small">{tr("Texte")}</span>
            <textarea className="field" rows={2} value={r.texte} maxLength={120} placeholder={tr("Nom de la map, panneau…")} onChange={e => maj('texte', e.target.value)} /></label>
          <div className="row" style={{ gap: 10, flexWrap: 'wrap', alignItems: 'flex-end' }}>
            <label className="stack" style={{ gap: 4 }}><span className="small">{tr("Police")}</span>
              <select className="field" value={r.police} onChange={e => maj('police', e.target.value)}>
                <option value="poppins">Poppins</option><option value="anton">Anton</option>
              </select></label>
            <label className="stack" style={{ gap: 4 }}><span className="small">{tr("Couleur")}</span>
              <input type="color" className="field" style={{ width: 70, padding: 2 }} value={r.couleur} onChange={e => maj('couleur', e.target.value)} /></label>
            <label className="row small" style={{ gap: 6, alignItems: 'center', height: 38 }}><input type="checkbox" checked={r.contour} onChange={e => maj('contour', e.target.checked)} />{tr("Contour")}</label>
            {r.contour && <label className="stack" style={{ gap: 4 }}><span className="small">{tr("Couleur du contour")}</span>
              <input type="color" className="field" style={{ width: 70, padding: 2 }} value={r.couleurContour} onChange={e => maj('couleurContour', e.target.value)} /></label>}
            <label className="stack" style={{ gap: 4 }}><span className="small">{tr("Largeur de l’image")}</span>
              <select className="field" value={r.largeur} onChange={e => maj('largeur', +e.target.value)}>
                {[1024, 2048, 4096].map(w => <option key={w} value={w}>{w} px</option>)}
              </select></label>
          </div>
        </div>
        <section className="card stack" style={{ gap: 10, flex: '1 1 340px' }} aria-label={tr("Aperçu")}>
          {n ? <canvas ref={toile} role="img" aria-label={tr("Aperçu de « {0} »", [n])} style={{ width: '100%', height: 'auto', maxHeight: 320, objectFit: 'contain', borderRadius: 12, background: 'repeating-conic-gradient(#e8e8e8 0 25%, #fff 0 50%) 0 0 / 16px 16px' }} />
            : <p className="muted small" style={{ margin: 0 }}>{tr("Écrivez un texte : l’aperçu s’affiche ici, en direct. Rien n’est importé tant que vous ne cliquez pas « Importer dans UEFN ».")}</p>}
          {n && <>
            <span className="small muted">{tr("Police : {0}", [POLICES[r.police].licence])}</span>
            <label className="stack" style={{ gap: 4 }}><span className="small">{tr("Dossier du Content Browser (facultatif)")}</span>
              <input className="field" value={dossier} placeholder="/MonProjet/POP/Textes" onChange={e => setDossier(e.target.value)} /></label>
            <div className="row" style={{ justifyContent: 'flex-end' }}>
              <button className="btn pri" disabled={occupe} onClick={importer}><Upload size={16} strokeWidth={1.6} />{occupe ? tr("Import…") : tr("Importer dans UEFN")}</button>
            </div>
          </>}
        </section>
      </div>}
    {erreur && <p className="small" role="alert" style={{ color: 'var(--danger, #c0392b)', whiteSpace: 'pre-wrap' }}>{erreur}</p>}
  </div>
}
