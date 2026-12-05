// Onglet Outils de l'application (#468) : Blender, texte 3D, texte 2D, Low Mesh. L'outil Miniature (Fortnite) est retiré.
import { Suspense, lazy, useState } from 'react'
import { Box, Minimize2, Shapes, Type } from '../icons'
import { ForgeBlender } from './ForgeBlender'
import { ForgeTexte } from './ForgeTexte'
import { ForgeLowMesh } from './ForgeLowMesh'
const ForgeTexte3D = lazy(() => import('./ForgeTexte3D').then(m => ({ default: m.ForgeTexte3D })))
import { tr } from '../i18n/t'


/** Onglet Outils de Forge (#468) : une carte par outil. */
export function ForgeOutils({ mapId, allerAgents, invoke, allerBibliotheque }: { mapId: number; allerAgents: () => void; invoke: any; allerBibliotheque?: () => void }) {
  const [outil, setOutil] = useState<'' | 'blender' | 'texte' | 'texte3d' | 'lowmesh'>('')
  if (outil === 'blender') return <ForgeBlender invoke={invoke} mapId={mapId} retour={() => setOutil('')} allerBibliotheque={allerBibliotheque} />
  if (outil === 'texte3d') return <Suspense fallback={null}><ForgeTexte3D invoke={invoke} mapId={mapId} retour={() => setOutil('')} allerBlender={() => setOutil('blender')} /></Suspense>
  if (outil === 'lowmesh') return <ForgeLowMesh invoke={invoke} mapId={mapId} retour={() => setOutil('')} allerBlender={() => setOutil('blender')} />
  if (outil === 'texte') return <ForgeTexte invoke={invoke} mapId={mapId} retour={() => setOutil('')} allerBlender={() => setOutil('blender')} />
  return <div className="stack" style={{ gap: 18 }}>
    <h1 className="forge-h1">{tr("Outils")}</h1>
    <div className="outils-grille">
      <button className="card outil-carte" onClick={() => setOutil('texte3d')}>
        <Shapes size={22} strokeWidth={1.5} />
        <b>{tr("Texte 3D")}</b>
        <span className="small muted">{tr("Un titre ou un panneau en vraie 3D : tournez-le, réglez l'épaisseur et le biseau en direct, puis importez-le dans le projet.")}</span>
      </button>
      <button className="card outil-carte" onClick={() => setOutil('texte')}>
        <Type size={22} strokeWidth={1.5} />
        <b>{tr("Texte 2D")}</b>
        <span className="small muted">{tr("Un titre ou un logo en image transparente (PNG), importé dans le projet en un clic.")}</span>
      </button>
      <button className="card outil-carte" onClick={() => setOutil('lowmesh')}>
        <Minimize2 size={22} strokeWidth={1.5} />
        <b>{tr("Low Mesh")}</b>
        <span className="small muted">{tr("Allégez un modèle 3D (FBX, OBJ, GLB) avant de l'importer : triangles avant et après, aperçu, import en un clic.")}</span>
      </button>
      <button className="card outil-carte" onClick={() => setOutil('blender')}>
        <Box size={22} strokeWidth={1.5} />
        <b>{tr("Blender")}</b>
        <span className="small muted">{tr("Le moteur des outils 3D (texte 3D, Low Mesh, 3D Studio) : à installer une fois, si vous le voulez.")}</span>
      </button>
    </div>
  </div>
}
