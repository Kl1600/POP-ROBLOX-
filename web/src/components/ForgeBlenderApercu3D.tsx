// Galerie Blender (#954) : aperçu 3D d'un modèle glTF de la galerie, qu'on tourne à la souris (three.js, déjà utilisé
// par Texte 3D). Chargé à part, seulement quand on ouvre un modèle.
import { useEffect, useRef, useState } from 'react'
import * as THREE from 'three'
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js'
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js'
import { tr } from '../i18n/t'

export default function Apercu3D({ glb, nom }: { glb: ArrayBuffer; nom: string }) {
  const boite = useRef<HTMLDivElement>(null)
  const [pret, setPret] = useState(false)
  const [erreur, setErreur] = useState('')
  useEffect(() => {
    const el = boite.current!
    let rendu: THREE.WebGLRenderer
    try { rendu = new THREE.WebGLRenderer({ antialias: true, alpha: true }) } catch { setErreur(tr("La 3D n’est pas disponible sur ce PC (WebGL).")); return }
    rendu.setPixelRatio(Math.min(window.devicePixelRatio, 2))
    el.appendChild(rendu.domElement)
    const sc = new THREE.Scene()
    const cam = new THREE.PerspectiveCamera(35, 1, 0.01, 10000)
    const ctl = new OrbitControls(cam, rendu.domElement)
    ctl.enableDamping = true
    sc.add(new THREE.HemisphereLight(0xffffff, 0x444444, 1.6))
    const sol = new THREE.DirectionalLight(0xffffff, 2.2); sol.position.set(3, 5, 6); sc.add(sol)
    let modele: THREE.Object3D | null = null
    new GLTFLoader().parse(glb.slice(0), '', g => {
      modele = g.scene
      // Sans matériau, glTF dit « métal » : sans reflets à renvoyer, le modèle paraîtrait noir. On le rend mat.
      modele.traverse(o => { const m = o as THREE.Mesh; if (m.isMesh) for (const s of (Array.isArray(m.material) ? m.material : [m.material]) as THREE.MeshStandardMaterial[])
        if (s.isMeshStandardMaterial && s.metalness > 0.5 && !s.metalnessMap) { s.metalness = 0.05; s.roughness = Math.max(s.roughness, 0.5) } })
      // Blender est en Z vers le haut, glTF en Y : l'export s'en charge. On centre et on cadre.
      const b = new THREE.Box3().setFromObject(modele)
      const c = b.getCenter(new THREE.Vector3())
      const r = Math.max(b.getSize(new THREE.Vector3()).length() / 2, 0.01)
      modele.position.sub(c)
      sc.add(modele)
      ctl.target.set(0, 0, 0)
      cam.position.copy(new THREE.Vector3(1, 0.8, 1.2).normalize().multiplyScalar(r * 3.2))
      cam.near = r / 100; cam.far = r * 100; cam.updateProjectionMatrix()
      setPret(true)
    }, () => setErreur(tr("Modèle glTF illisible.")))
    const taille = () => { const w = el.clientWidth, h = el.clientHeight; rendu.setSize(w, h); cam.aspect = w / Math.max(h, 1); cam.updateProjectionMatrix() }
    const ro = new ResizeObserver(taille)
    ro.observe(el)
    taille()
    let boucle = 0
    const anime = () => { boucle = requestAnimationFrame(anime); ctl.update(); rendu.render(sc, cam) }
    anime()
    return () => {
      cancelAnimationFrame(boucle); ro.disconnect(); ctl.dispose()
      modele?.traverse(o => { const m = o as THREE.Mesh; if (m.isMesh) { m.geometry.dispose(); (Array.isArray(m.material) ? m.material : [m.material]).forEach(x => x.dispose()) } })
      rendu.dispose(); rendu.domElement.remove()
    }
  }, [glb])
  return <div style={{ position: 'relative' }}>
    <div ref={boite} role="img" aria-label={tr("Aperçu 3D de « {0} » : tournez-le à la souris", [nom])} data-pret={pret ? '1' : '0'}
      style={{ width: '100%', height: 340, borderRadius: 12, overflow: 'hidden', background: 'radial-gradient(circle at 50% 40%, #fafafa, #dcdcdc)', cursor: 'grab' }} />
    {erreur && <p className="small" role="alert" style={{ margin: '6px 0 0' }}>{erreur}</p>}
    <span className="small muted" style={{ position: 'absolute', left: 12, bottom: 8 }}>{tr("Clic gauche : tourner · molette : zoom · clic droit : déplacer")}</span>
  </div>
}
