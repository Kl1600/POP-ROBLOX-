// Scène du studio (#176, redessinée par #635) : qui est connecté sur la map et ce que chacun fait, humains (présence du
// WebSocket : écran ouvert) comme IA (dernier outil MCP appelé), dans une pièce isométrique dessinée en SVG. Chaque
// personnage est à son poste, dans une place prévue (jamais hors de la pièce ni sur un autre) ; au-delà des places du
// poste, un « +N » regroupe les autres. Un clic ouvre une bulle (tâche, dernière action, « Faire signe »). Aucune donnée
// inventée : seulement les vraies présences et les vrais agents de la map.
import { Fragment, useEffect, useState, type ReactNode } from 'react'
import { ChevronDown, ChevronRight, LogOut } from '../icons'
import { ago, api } from '../api'
import { useApp, useLive, useLoad } from '../state'
import { tr, txAction } from '../i18n/t'
import { useNav } from '../routes'
import { AiLogo, logoSvg } from './AiLogo'
import { ModeAgent } from './ModeAgent'

type Activite = 'code' | 'compile' | 'teste' | 'construit' | 'envoie' | 'planifie' | 'dessine' | 'pilote' | 'pause' | 'studio' | 'attend' | 'travaille'

/** Écran ouvert par un humain → activité. */
export function activiteHumaine(page?: string): Activite {
  switch (page) {
    case 'verse': return 'code'
    case 'pages': return 'code'
    case 'taches': case 'planifier': return 'planifie'
    case 'tableau': return 'dessine'
    case 'uefn': case 'organiseur': return 'construit'
    case 'lancer': case 'remunerer': return 'pilote'
    // Sections de POP Roblox (#609, #624)
    case 'forge-agents': return 'planifie'
    case 'forge-plan': case 'forge-outils': case 'forge-verifier': return 'construit'
    default: return 'studio'
  }
}

const OUTILS: [Activite, string[]][] = [
  ['code', ['write_verse_file', 'read_verse_file', 'list_verse_files', 'create_widget']],
  ['compile', ['compile_verse']],
  ['teste', ['start_session', 'push_to_session', 'session_output', 'stop_session']],
  ['construit', ['place_device', 'place_mesh', 'update_actors', 'duplicate_actors', 'delete_actors', 'import_asset', 'check_level', 'save_level', 'list_actors', 'get_actor', 'set_island_settings', 'get_island_settings', 'uefn_status', 'undo_action']],
  ['envoie', ['lore_checkin']],
  ['planifie', ['list_tasks', 'next_task', 'get_task', 'claim_task', 'create_task', 'set_task_status', 'set_task_lot', 'comment_task', 'list_skills', 'get_skill', 'search_library', 'get_library_module', 'plan_tasks', 'assign_task', 'list_agents', 'save_progress', 'release_task', 'ask_user', 'get_answer', 'get_feasibility']],
  ['dessine', ['list_boards', 'get_board', 'create_board', 'upsert_board_objects', 'delete_board_objects', 'list_pages', 'read_page', 'write_page', 'list_milestones', 'add_milestone']],
]

/** Une IA est active (connectée, au travail) si son dernier appel MCP date de moins de 10 min (#645) et qu'elle n'a pas
 *  signalé sa fin depuis (`fini` : end_session, tâche faite ou libérée, #649). Sans signal, POP n'a que l'heure du
 *  dernier appel. */
export const IA_ACTIVE_MS = 10 * 60_000
export function iaActive(dernier: string | null | undefined, fini?: boolean, maintenant = Date.now()): boolean {
  if (!dernier || fini) return false
  const t = Date.parse(dernier.replace(' ', 'T') + 'Z')
  return !isNaN(t) && maintenant - t <= IA_ACTIVE_MS
}

/** Dernier outil MCP d'un agent et heure de son dernier appel → activité (au-delà de 10 min : en pause). Rien n'est
 *  deviné (#701) : sans outil appelé, il n'a encore rien fait ; un outil hors de la liste donne « au travail ». */
export function activiteIA(outil: string | null | undefined, dernier: string | null | undefined, maintenant = Date.now()): Activite {
  if (dernier && !iaActive(dernier, false, maintenant) && !isNaN(Date.parse(dernier.replace(' ', 'T') + 'Z'))) return 'pause'
  if (!outil) return 'attend'
  for (const [a, l] of OUTILS) if (l.includes(outil)) return a
  return 'travaille'
}

/** Plus de 24 h : une action ancienne, affichée en discret (#701). */
const ancienne = (d: string, maintenant = Date.now()) => maintenant - Date.parse(d.replace(' ', 'T') + 'Z') > 86_400_000

const LIBELLE: Record<Activite, string> = {
  code: tr("code"), compile: tr("compile"), teste: tr("teste en jeu"), construit: tr("construit le niveau"), envoie: tr("envoie dans Lore"),
  planifie: tr("planifie"), dessine: tr("au tableau"), pilote: tr("pilote le lancement"), pause: tr("en pause"), studio: tr("au studio"),
  attend: tr("connecté, n’a encore rien fait"), travaille: tr("au travail"),
}

type Poste = 'bureaux' | 'pilotage' | 'tableau' | 'maquette' | 'console' | 'cafe'
const POSTE: Record<Activite, Poste> = {
  code: 'bureaux', compile: 'bureaux', envoie: 'bureaux', teste: 'console', construit: 'maquette', planifie: 'tableau', dessine: 'tableau',
  pilote: 'pilotage', pause: 'cafe', studio: 'cafe', attend: 'cafe', travaille: 'bureaux',
}

// ── Projection ──────────────────────────────────────────────────────────────────────────────────────────────────
// Pièce de L × P unités au sol, murs de H unités. Projection axonométrique « en bandeau » : x (le long du mur du fond)
// descend doucement vers la droite, y (le long du mur de gauche) vient vers le spectateur, z monte. Plus large que
// haute, elle remplit la largeur de la carte.
const L = 22, P = 7, H = 2.6
const XX = 34, XY = 7, YX = 24, YY = 19, ZZ = 30
const OX = 24 + P * YX, OY = 24 + H * ZZ
const VUE_L = OX + L * XX + 24, VUE_H = OY + L * XY + P * YY + 40
const iso = (x: number, y: number, z = 0): [number, number] => [OX + x * XX - y * YX, OY + x * XY + y * YY - z * ZZ]
/** Profondeur (vers le spectateur) d'un point au sol : sert au tri du peintre. */
const prof = (x: number, y: number) => x * (YX / XX) + y
const pts = (...ps: [number, number][]) => ps.map(p => p[0].toFixed(1) + ',' + p[1].toFixed(1)).join(' ')
const PENTE_X = (XY / XX).toFixed(3), PENTE_Y = (-YY / YX).toFixed(3)

type Teinte = 'clair' | 'moyen' | 'sombre' | 'accent'
/** Pavé : dessus, face avant gauche (y + d) et face avant droite (x + w), ombrées différemment. */
function Pave({ x, y, z = 0, w, d, h, t = 'clair' }: { x: number; y: number; z?: number; w: number; d: number; h: number; t?: Teinte }) {
  const z1 = z + h
  return <g className={'sc-pave sc-' + t}>
    <polygon className="g" points={pts(iso(x, y + d, z), iso(x + w, y + d, z), iso(x + w, y + d, z1), iso(x, y + d, z1))} />
    <polygon className="d" points={pts(iso(x + w, y, z), iso(x + w, y + d, z), iso(x + w, y + d, z1), iso(x + w, y, z1))} />
    <polygon className="h" points={pts(iso(x, y, z1), iso(x + w, y, z1), iso(x + w, y + d, z1), iso(x, y + d, z1))} />
  </g>
}
/** Rectangle posé sur le plan y = y0 (mur du fond, face avant d'un meuble) : de x à x + w, de z à z + h. */
const faceY = (y0: number, x: number, z: number, w: number, h: number) => pts(iso(x, y0, z), iso(x + w, y0, z), iso(x + w, y0, z + h), iso(x, y0, z + h))
/** Rectangle posé sur le plan x = x0 (mur de gauche) : de y à y + w (vers l'avant), de z à z + h. */
const faceX = (x0: number, y: number, z: number, w: number, h: number) => pts(iso(x0, y, z), iso(x0, y + w, z), iso(x0, y + w, z + h), iso(x0, y, z + h))
/** Texte écrit sur le plan y = y0 (il suit la pente du mur du fond). */
function TexteY({ x, y = 0, z, children, cls = 'sc-plaque' }: { x: number; y?: number; z: number; children: ReactNode; cls?: string }) {
  const [sx, sy] = iso(x, y, z)
  return <text className={cls} transform={`matrix(1 ${PENTE_X} 0 1 ${sx.toFixed(1)} ${sy.toFixed(1)})`}>{children}</text>
}
/** Texte écrit sur le mur de gauche (x = 0), lu de gauche à droite. */
function TexteX({ y, z, children }: { y: number; z: number; children: ReactNode }) {
  const [sx, sy] = iso(0.02, y, z)
  return <text className="sc-plaque" transform={`matrix(1 ${PENTE_Y} 0 1 ${sx.toFixed(1)} ${sy.toFixed(1)})`}>{children}</text>
}

// Places de chaque poste (au sol, en unités) ; `assis` : le personnage est sur une chaise ou le canapé.
type Place = { x: number; y: number; assis?: boolean }
const PLACES: Record<Poste, Place[]> = {
  bureaux: [{ x: 3.5, y: 1.6, assis: true }, { x: 5.7, y: 1.6, assis: true }, { x: 7.9, y: 1.6, assis: true }, { x: 5.4, y: 2.7 }, { x: 3.9, y: 3.7 }],
  pilotage: [{ x: 1.8, y: 3.6 }, { x: 1.7, y: 5.0 }, { x: 1.5, y: 6.3 }],
  tableau: [{ x: 11.8, y: 1.4 }, { x: 10.8, y: 1.9 }, { x: 12.8, y: 0.9 }, { x: 9.2, y: 1.2 }],
  maquette: [{ x: 12.2, y: 6.0 }, { x: 13.6, y: 5.2 }, { x: 9.3, y: 5.5 }, { x: 14.6, y: 4.7 }],
  console: [{ x: 16.2, y: 1.6 }, { x: 15.2, y: 2.1 }, { x: 17.3, y: 1.2 }],
  cafe: [{ x: 19.2, y: 0.95, assis: true }, { x: 20.2, y: 0.95, assis: true }, { x: 21.2, y: 0.95, assis: true }, { x: 20.2, y: 4.4 }, { x: 19.1, y: 4.8 }, { x: 21.5, y: 4.3 }],
}

/** Le décor : chaque meuble avec sa profondeur (`prof` de son centre, ou forcée) pour le tri du peintre avec les personnages. */
function decor(): { p: number; n: ReactNode }[] {
  const d: { p: number; n: ReactNode }[] = []
  // Bureaux : trois postes avec écran, clavier et chaise (dossier côté pièce, devant la personne assise).
  for (let i = 0; i < 3; i++) {
    const x = 2.6 + i * 2.2
    d.push({ p: prof(x + 0.9, 0.7), n: <g key={'bu' + i}>
      <Pave x={x} y={0.25} w={1.8} d={0.9} h={0.74} />
      <Pave x={x + 0.85} y={0.45} z={0.74} w={0.1} d={0.1} h={0.16} t="sombre" />
      <Pave x={x + 0.4} y={0.38} z={0.88} w={1.0} d={0.07} h={0.56} t="sombre" />
      {[0, 1, 2].map(l => <polygon key={l} className={l === 1 ? 'sc-code a' : 'sc-code'} points={faceY(0.46, x + 0.5 + (l % 2) * 0.12, 1.32 - l * 0.13, 0.5 - l * 0.1, 0.05)} />)}
      <Pave x={x + 0.5} y={0.75} z={0.74} w={0.8} d={0.24} h={0.03} t="moyen" />
    </g> })
    d.push({ p: prof(x + 0.9, 1.5), n: <g key={'cs' + i}>
      <Pave x={x + 0.85} y={1.5} w={0.1} d={0.1} h={0.4} t="sombre" />
      <Pave x={x + 0.6} y={1.25} z={0.4} w={0.6} d={0.55} h={0.08} t="moyen" />
    </g> })
    d.push({ p: prof(x + 0.9, 1.9), n: <Pave key={'cd' + i} x={x + 0.6} y={1.82} z={0.48} w={0.6} d={0.08} h={0.42} t="moyen" /> })
  }
  // Pilotage : pupitre contre le mur de gauche, trois écrans muraux (le lancement et ses chiffres).
  d.push({ p: prof(0.8, 3.5), n: <g key="pi">
    <Pave x={0.3} y={2.1} w={1.0} d={2.8} h={0.78} />
    <Pave x={0.55} y={2.6} z={0.78} w={0.4} d={1.8} h={0.03} t="moyen" />
  </g> })
  // Maquette du niveau : table, socle et volumes du niveau, l'objectif en orange.
  d.push({ p: prof(11.5, 4.7), n: <g key="ma">
    <Pave x={9.8} y={3.8} w={3.4} d={1.8} h={0.7} />
    <Pave x={10.0} y={4.0} z={0.7} w={3.0} d={1.4} h={0.06} t="moyen" />
    <Pave x={10.9} y={4.15} z={0.76} w={0.4} d={0.4} h={1.0} />
    <Pave x={12.5} y={4.15} z={0.76} w={0.3} d={0.3} h={0.45} t="accent" />
    <Pave x={10.2} y={4.7} z={0.76} w={0.5} d={0.5} h={0.55} />
    <Pave x={11.6} y={4.5} z={0.76} w={0.9} d={0.7} h={0.25} />
  </g> })
  // Console : meuble télé, manette posée dessus.
  d.push({ p: prof(16.3, 0.5), n: <g key="co">
    <Pave x={14.9} y={0.2} w={2.8} d={0.6} h={0.5} />
    <Pave x={15.5} y={0.4} z={0.5} w={0.35} d={0.2} h={0.06} t="sombre" />
    <Pave x={16.6} y={0.35} z={0.5} w={0.5} d={0.3} h={0.12} t="moyen" />
  </g> })
  // Café : canapé contre le mur du fond (derrière tout le monde), table basse, tasse, plante.
  d.push({ p: -1, n: <g key="ca">
    <Pave x={18.5} y={0.2} w={3.2} d={0.3} h={0.97} t="moyen" />
    <Pave x={18.5} y={0.5} w={3.2} d={0.75} h={0.42} t="moyen" />
    <Pave x={18.5} y={0.5} z={0.42} w={0.3} d={0.75} h={0.22} t="moyen" />
    <Pave x={21.4} y={0.5} z={0.42} w={0.3} d={0.75} h={0.22} t="moyen" />
  </g> })
  d.push({ p: prof(20.05, 2.3), n: <g key="tb">
    <Pave x={19.1} y={1.9} w={1.9} d={0.8} h={0.32} />
    <Pave x={19.5} y={2.15} z={0.32} w={0.16} d={0.16} h={0.16} t="sombre" />
    <Pave x={20.3} y={2.1} z={0.32} w={0.5} d={0.35} h={0.04} t="accent" />
  </g> })
  const plante = (x: number, y: number, k: string) => {
    const [sx, sy] = iso(x + 0.3, y + 0.3, 0.5)
    return { p: prof(x + 0.3, y + 0.3), n: <g key={k}>
      <Pave x={x} y={y} w={0.6} d={0.6} h={0.5} />
      <ellipse className="sc-feuille" cx={sx - 6} cy={sy - 14} rx={8} ry={12} transform={`rotate(-18 ${sx - 6} ${sy - 14})`} />
      <ellipse className="sc-feuille" cx={sx + 7} cy={sy - 12} rx={7} ry={11} transform={`rotate(22 ${sx + 7} ${sy - 12})`} />
      <ellipse className="sc-feuille b" cx={sx} cy={sy - 22} rx={7} ry={13} />
    </g> }
  }
  d.push(plante(21.1, 6.1, 'pl1'), plante(0.35, 6.05, 'pl2'))
  return d
}

/** Murs, sol et tout ce qui est accroché aux murs (toujours derrière les personnages). */
function Piece() {
  const e = 0.22 // épaisseur des murs et du sol
  return <g>
    {/* Socle du sol */}
    <polygon className="sc-socle g" points={pts(iso(0, P, 0), iso(L, P, 0), iso(L, P, -e), iso(0, P, -e))} />
    <polygon className="sc-socle d" points={pts(iso(L, 0, 0), iso(L, P, 0), iso(L, P, -e), iso(L, 0, -e))} />
    <polygon className="sc-sol" points={pts(iso(0, 0), iso(L, 0), iso(L, P), iso(0, P))} />
    {Array.from({ length: L - 1 }, (_, i) => <line key={'jx' + i} className="sc-joint" x1={iso(i + 1, 0)[0]} y1={iso(i + 1, 0)[1]} x2={iso(i + 1, P)[0]} y2={iso(i + 1, P)[1]} />)}
    {Array.from({ length: P - 1 }, (_, j) => <line key={'jy' + j} className="sc-joint" x1={iso(0, j + 1)[0]} y1={iso(0, j + 1)[1]} x2={iso(L, j + 1)[0]} y2={iso(L, j + 1)[1]} />)}
    {/* Tapis : sous la maquette et au café */}
    <polygon className="sc-tapis" points={pts(iso(8.4, 3.2), iso(15.0, 3.2), iso(15.0, 6.6), iso(8.4, 6.6))} />
    <polygon className="sc-tapis b" points={pts(iso(18.2, 1.4), iso(21.9, 1.4), iso(21.9, 4.9), iso(18.2, 4.9))} />
    {(() => { const [sx, sy] = iso(8.75, 6.45); return <text className="sc-plaque petit" transform={`matrix(1 ${PENTE_X} ${(-YX / XX).toFixed(3)} ${(YY / XX).toFixed(3)} ${sx.toFixed(1)} ${sy.toFixed(1)})`}>{tr("Maquette du niveau")}</text> })()}
    {/* Murs, plinthes et arêtes */}
    <polygon className="sc-mur g" points={faceX(0, 0, 0, P, H)} />
    <polygon className="sc-mur f" points={faceY(0, 0, 0, L, H)} />
    <polygon className="sc-plinthe" points={faceX(0.01, 0, 0, P, 0.12)} />
    <polygon className="sc-plinthe" points={faceY(0.01, 0, 0, L, 0.12)} />
    <polygon className="sc-arete" points={pts(iso(-e, -e, H), iso(L, -e, H), iso(L, 0, H), iso(0, 0, H), iso(0, P, H), iso(-e, P, H))} />
    <polygon className="sc-arete c" points={pts(iso(L, -e, 0), iso(L, 0, 0), iso(L, 0, H), iso(L, -e, H))} />
    <polygon className="sc-arete c" points={pts(iso(-e, P, 0), iso(0, P, 0), iso(0, P, H), iso(-e, P, H))} />
    {/* Pilotage : écrans muraux (courbe, barres, compte à rebours) */}
    {[0, 1, 2].map(i => <polygon key={'pe' + i} className="sc-ecran" points={faceX(0.02, 2.2 + i * 0.9, 1.05, 0.8, 0.7)} />)}
    <polyline className="sc-trace" points={pts(iso(0.03, 2.3, 1.2), iso(0.03, 2.5, 1.35), iso(0.03, 2.7, 1.28), iso(0.03, 2.9, 1.6))} />
    {[0, 1, 2, 3].map(i => <polygon key={'pb' + i} className={i === 3 ? 'sc-code a' : 'sc-code'} points={faceX(0.03, 3.2 + i * 0.17, 1.15, 0.1, 0.12 + i * 0.1)} />)}
    {[0, 1].map(i => <polygon key={'pc' + i} className="sc-code" points={faceX(0.03, 4.1 + i * 0.32, 1.3, 0.24, 0.22)} />)}
    <TexteX y={4.95} z={2.25}>{tr("Pilotage")}</TexteX>
    {/* Bureaux */}
    <TexteY x={2.6} z={2.2}>{tr("Bureaux")}</TexteY>
    {/* Tableau : post-it et traits de feutre */}
    <Pave x={10} y={0} z={0.85} w={3.6} d={0.06} h={1.3} />
    <Pave x={10.15} y={0.06} z={0.8} w={3.3} d={0.12} h={0.05} t="moyen" />
    {[[10.3, 1.6, 'a'], [10.75, 1.6, ''], [10.3, 1.15, ''], [11.3, 1.5, ''], [11.3, 1.05, 'a']].map(([x, z, c], i) =>
      <polygon key={'pi' + i} className={'sc-postit ' + c} points={faceY(0.07, x as number, z as number, 0.36, 0.36)} />)}
    <polyline className="sc-feutre" points={pts(iso(12.0, 0.07, 1.85), iso(13.3, 0.07, 1.85))} />
    <polyline className="sc-feutre" points={pts(iso(12.0, 0.07, 1.65), iso(12.9, 0.07, 1.65))} />
    <polyline className="sc-feutre" points={pts(iso(12.1, 0.07, 1.05), iso(12.5, 0.07, 1.4), iso(12.9, 0.07, 1.2), iso(13.3, 0.07, 1.5))} />
    <TexteY x={10} z={2.4}>{tr("Tableau")}</TexteY>
    {/* Horloge */}
    {(() => { const [sx, sy] = iso(14.25, 0.02, 1.75); return <g transform={`matrix(1 ${PENTE_X} 0 1 ${sx} ${sy})`}>
      <circle r={9} className="sc-horloge" /><line x1={0} y1={0} x2={0} y2={-6} className="sc-aiguille" /><line x1={0} y1={0} x2={4} y2={1} className="sc-aiguille" />
    </g> })()}
    {/* Console : télé murale avec un niveau à l'écran */}
    <Pave x={15.0} y={0} z={0.85} w={2.6} d={0.07} h={1.25} t="sombre" />
    <polygon className="sc-jeu" points={pts(iso(15.15, 0.08, 0.95), iso(17.45, 0.08, 0.95), iso(17.45, 0.08, 1.25), iso(16.9, 0.08, 1.45), iso(16.3, 0.08, 1.2), iso(15.7, 0.08, 1.55), iso(15.15, 0.08, 1.3))} />
    <polygon className="sc-code a" points={faceY(0.08, 16.15, 1.62, 0.25, 0.25)} />
    <TexteY x={15} z={2.35}>{tr("Console")}</TexteY>
    {/* Café */}
    <TexteY x={18.5} z={1.7}>{tr("Café")}</TexteY>
  </g>
}

type Perso = { key: string; nom: string; activite: Activite; ia?: { id: number; type: string; jeton: string; owner: string; task?: any; attribuees?: any[]; last_action?: string; last_action_at?: string; last_used?: string; last_tool?: string; forge?: boolean; scope?: string }; uid?: number; place?: string; moi?: boolean }
type Pose = Perso & { sx: number; sy: number; p: number; assis?: boolean }
type Plus = { poste: Poste; sx: number; sy: number; p: number; autres: Perso[] }

const initiales = (n: string) => n.split(/\s+/).map(x => x[0] ?? '').join('').slice(0, 2).toUpperCase()
const court = (n: string) => n.length > 8 ? n.slice(0, 7) + '…' : n
/** Nom d'un agent (#656) : son humain et son numéro, pour distinguer plusieurs « Claude ». */
export const nomAgent = (owner: string, id: number) => tr("{0} Agent #{1}", [owner, id])

/** Range les personnages dans les places de leur poste ; au-delà, la dernière place devient « +N ». */
export function placer(tous: Perso[]): { poses: Pose[]; plus: Plus[] } {
  const parPoste = new Map<Poste, Perso[]>()
  for (const p of tous) { const k = POSTE[p.activite]; parPoste.set(k, [...(parPoste.get(k) ?? []), p]) }
  const poses: Pose[] = [], plus: Plus[] = []
  for (const [poste, liste] of parPoste) {
    const places = PLACES[poste]
    const deborde = liste.length > places.length
    const visibles = deborde ? liste.slice(0, places.length - 1) : liste
    visibles.forEach((p, i) => { const pl = places[i]; const [sx, sy] = iso(pl.x, pl.y); poses.push({ ...p, sx, sy, p: prof(pl.x, pl.y), assis: pl.assis }) })
    if (deborde) { const pl = places[places.length - 1]; const [sx, sy] = iso(pl.x, pl.y); plus.push({ poste, sx, sy, p: prof(pl.x, pl.y), autres: liste.slice(places.length - 1) }) }
  }
  return { poses, plus }
}

/** Un personnage, les pieds à l'origine. */
function Figure({ p, choisi }: { p: Pose; choisi: boolean }) {
  const dy = p.assis ? -9 : 0
  return <g className="scene-corps">
    {!p.assis && <ellipse rx={12} ry={4.5} className="sc-ombre" />}
    <g transform={`translate(0 ${dy})`}>
      <path d="M-10 0 C-10.5 -16 -8 -24 0 -24.5 C8 -24 10.5 -16 10 0 Z" className={'sc-corps' + (p.ia ? ' ia' : '')} />
      {p.activite === 'teste' && <rect x={-8} y={-13} width={16} height={7} rx={3.5} className="scene-manette" />}
      {p.activite === 'pause' && <g transform="translate(9 -12)"><rect x={0} y={0} width={6} height={7} rx={1.2} className="sc-tasse" /><path d="M2 -3 q2 -3 0 -6 M5 -3 q2 -3 0 -6" className="scene-vapeur" /></g>}
      <circle cy={-34} r={10.5} className={'sc-tete' + (p.moi ? ' moi' : '') + (choisi ? ' choisi' : '')} />
      {p.ia
        ? <g transform="translate(-8 -42)" className="sc-logo" dangerouslySetInnerHTML={{ __html: logoSvg(p.ia.type, 16, 'sc' + p.key) }} />
        : <text y={-30.5} className="sc-init">{initiales(p.nom)}</text>}
      {p.activite === 'compile' && <g transform="translate(-12 -53)"><rect width={24} height={3.5} rx={1.75} className="sc-piste" /><rect width={24} height={3.5} rx={1.75} className="scene-progres" /></g>}
      {p.ia && <g transform="translate(5 -48)"><rect width={17} height={10} rx={5} className="sc-pastille" /><text x={8.5} y={7.4} className="sc-pastille-t">{tr("IA")}</text></g>}
    </g>
  </g>
}

/** `ouvrir` : dans Forge, ouvre une page de POP comme le reste de Forge (#624) ; sur le site, navigation normale. */
export default function StudioScene({ mapId, ouvrir }: { mapId: number; ouvrir?: (chemin: string) => void }) {
  const { presence, me, toast } = useApp() as any
  const navSite = useNav()
  const nav = (chemin: string) => ouvrir ? ouvrir(chemin) : navSite(chemin)
  const { data: agents, reload } = useLoad<any[]>(`/api/maps/${mapId}/agents`, [mapId])
  useLive(['agent', 'ai', 'tasks'], reload)
  useEffect(() => { const i = setInterval(reload, 10_000); return () => clearInterval(i) }, [reload])
  // Retirer ou couper un de ses agents depuis la salle (#693) ; la route n'accepte que ses propres agents.
  const enlever = async (ia: NonNullable<Perso['ia']>, couper: boolean) => {
    try {
      await api.post(`/api/maps/${mapId}/agents/${ia.id}/release`, couper ? { couper: true } : { retirer: true })
      // Un agent de POP Roblox coupé : son terminal en direct est fermé aussi.
      const invoke = (window as any).__TAURI__?.core?.invoke
      if (couper && ia.forge && invoke) await invoke('direct_fermer', { agent: ia.id }).catch(() => {})
      toast(couper ? tr("Agent coupé") : tr("Agent retiré de la salle"))
      reload(); return true
    } catch (e: any) { toast(e.message, true); return false }
  }
  const cle = 'pop.scene.repliee'
  const [replie, setReplie] = useState(() => { try { return localStorage.getItem(cle) === '1' } catch { return false } })
  const basculer = () => { const v = !replie; setReplie(v); try { localStorage.setItem(cle, v ? '1' : '0') } catch {} }

  const humains: Perso[] = (presence ?? []).map((p: any) => ({ key: 'u' + p.uid, nom: p.name, uid: p.uid, place: p.place, activite: activiteHumaine(p.page), moi: p.uid === me?.user.id }))
  if (me && !humains.some(h => h.moi)) humains.unshift({ key: 'u' + me.user.id, nom: me.user.name, uid: me.user.id, activite: 'studio', moi: true })
  // Seulement les IA actives (#645) : une session d'il y a une heure n'est pas « connectée ».
  const ias: Perso[] = (agents ?? [])
    .filter(a => iaActive(a.last_used, a.fini))
    .map(a => ({ key: 'a' + a.id, nom: nomAgent(a.owner, a.id), activite: activiteIA(a.last_tool, a.last_used), ia: { id: a.id, type: a.kind, jeton: a.name, owner: a.owner, task: a.task && a.task.status !== 'done' ? a.task : null, attribuees: a.attribuees, last_action: a.last_action, last_action_at: a.last_action_at, last_used: a.last_used, last_tool: a.last_tool, forge: !!a.forge, scope: a.scope } }))
  const tous = [...humains, ...ias]
  const nH = humains.length, nIA = ias.length
  const resume = tr("{0} {1} et {2} {3} connectées", [nH, nH > 1 ? tr("personnes") : tr("personne"), nIA, nIA > 1 ? tr("IA") : tr("IA")])

  const signe = async (uid: number) => {
    try { await api.post(`/api/maps/${mapId}/ping`, { uid }); toast(tr("Signe envoyé")) } catch (e: any) { toast(e.message, true) }
  }

  return (
    <section className="card scene">
      <button className="scene-tete" onClick={basculer} aria-expanded={!replie}>
        {replie ? <ChevronRight size={18} strokeWidth={1.5} /> : <ChevronDown size={18} strokeWidth={1.5} />}
        <span className="scene-titre">{tr("Le studio en ce moment")}</span>
        <span className="small muted">{resume}</span>
      </button>
      {!replie && <>
        <ScenePiece tous={tous} resume={resume} nav={nav} signe={signe} enlever={enlever} mapId={mapId} relire={reload} />
        {tous.length === 1 && <p className="small muted" style={{ margin: '8px 0 0' }}>{tr("Vous êtes seul sur la map pour l'instant. Connectez une IA pour la voir travailler ici.")} <button className="linkbtn small" onClick={() => nav('/parametres?onglet=ia')}>{tr("Connecter une IA")}</button></p>}
      </>}
    </section>
  )
}

/** La pièce et ses personnages (sans chargement de données : `tous` vient de la scène). */
export function ScenePiece({ tous, resume, nav, signe, enlever, mapId, relire }: { tous: Perso[]; resume: string; nav: (chemin: string) => void; signe: (uid: number) => void; enlever?: (ia: NonNullable<Perso['ia']>, couper: boolean) => Promise<boolean>
  /** Pour changer le mode d'un de ses agents depuis sa fiche (#723). */
  mapId?: number; relire?: () => void }) {
  const [ouvert, setOuvert] = useState<string | null>(null)
  // Retirer ou couper un de ses agents depuis la salle (#693).
  const [retrait, setRetrait] = useState(false)
  useEffect(() => setRetrait(false), [ouvert])
  const retirer = async (ia: NonNullable<Perso['ia']>, couper: boolean) => { if (enlever && await enlever(ia, couper)) setOuvert(null) }
  const { poses, plus } = placer(tous)
  const basc = (k: string) => setOuvert(o => o === k ? null : k)
  const choisi = poses.find(p => p.key === ouvert) ?? tous.find(p => p.key === ouvert)
  const groupe = plus.find(g => 'plus:' + g.poste === ouvert)
  // Tri du peintre : décor et personnages du fond vers l'avant ; à profondeur égale, le personnage passe devant.
  const scene = [
    ...decor().map(d => ({ p: d.p, o: 0, n: d.n })),
    ...poses.map(p => ({ p: p.p, o: 1, n: (
      <g key={p.key} className={`scene-perso act-${p.activite}`} transform={`translate(${p.sx.toFixed(1)} ${p.sy.toFixed(1)})`} tabIndex={0} role="button"
        aria-label={`${p.nom} · ${LIBELLE[p.activite]}`} onClick={() => basc(p.key)} onKeyDown={e => { if (e.key === 'Enter') basc(p.key) }}>
        <Figure p={p} choisi={ouvert === p.key} />
      </g>) })),
    ...plus.map(g => ({ p: g.p, o: 1, n: (
      <g key={'plus' + g.poste} className="scene-perso" transform={`translate(${g.sx.toFixed(1)} ${g.sy.toFixed(1)})`} tabIndex={0} role="button"
        aria-label={tr("{0} autres", [g.autres.length])} onClick={() => basc('plus:' + g.poste)} onKeyDown={e => { if (e.key === 'Enter') basc('plus:' + g.poste) }}>
        <ellipse rx={12} ry={4.5} className="sc-ombre" />
        <circle cy={-20} r={14} className={'sc-plus' + (ouvert === 'plus:' + g.poste ? ' choisi' : '')} />
        <text y={-16} className="sc-plus-t">+{g.autres.length}</text>
      </g>) })),
  ].sort((a, b) => a.p - b.p || a.o - b.o)

  return (
    <div className="scene-cadre">
      <svg viewBox={`0 0 ${VUE_L} ${VUE_H}`} role="img" aria-label={resume}>
        <Piece />
        {scene.map((s, i) => <Fragment key={i}>{s.n}</Fragment>)}
        {/* Les noms par-dessus tout, pour rester lisibles */}
        {poses.map(p => {
          const y = p.sy + (p.assis ? 7 : 15)
          // Une IA : son humain, puis « Agent #id » en dessous (#656).
          return p.ia
            ? <text key={'n' + p.key} x={p.sx} y={y} className="sc-nom">{court(p.ia.owner)}<tspan x={p.sx} dy={11} className="sc-nom-agent">{tr("Agent #{0}", [p.ia.id])}</tspan></text>
            : <text key={'n' + p.key} x={p.sx} y={y} className={'sc-nom' + (p.moi ? ' moi' : '')}>{court(p.nom)}</text>
        })}
      </svg>
      {groupe && <div className="scene-bulle" role="dialog" aria-label={tr("{0} autres", [groupe.autres.length])}>
        <span className="small muted">{tr("Aussi à ce poste")}</span>
        {groupe.autres.map(p => <button key={p.key} className="linkbtn small" style={{ textAlign: 'left' }} onClick={() => setOuvert(p.key)}>{p.nom}{p.ia ? ` · ${tr("IA")}` : ''} · {LIBELLE[p.activite]}</button>)}
      </div>}
      {choisi && <div className="scene-bulle" role="dialog" aria-label={choisi.nom}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>{choisi.ia && <AiLogo kind={choisi.ia.type} size={16} />}<b style={{ fontWeight: 500 }}>{choisi.nom}</b>{choisi.ia && <span className="small muted">· {choisi.ia.jeton} · {choisi.ia.forge ? tr("POP Roblox") : tr("hors de Forge")}</span>}
          {choisi.ia && enlever && <button className="iconbtn" style={{ marginLeft: 'auto', width: 24, height: 24 }} title={tr("Retirer ou couper cet agent")} aria-label={tr("Retirer ou couper cet agent")} aria-expanded={retrait} onClick={() => setRetrait(v => !v)}><LogOut size={14} /></button>}</div>
        <div className="small">{LIBELLE[choisi.activite]}{!choisi.ia && choisi.place ? ` · ${choisi.place}` : ''}</div>
        {choisi.ia ? <>
          {choisi.ia.task ? <button className="linkbtn small" onClick={() => nav(`/taches?q=%23${choisi.ia!.task.number}`)}>#{choisi.ia.task.number} {choisi.ia.task.title}</button>
            : choisi.ia.attribuees?.length ? <div className="small"><span className="muted">{tr("Attribuée :")}</span> {choisi.ia.attribuees.map(t => <button key={t.number} className="linkbtn small" onClick={() => nav(`/taches?q=%23${t.number}`)}>#{t.number} {t.title}</button>)}</div>
            : <div className="small muted">{tr("Aucune tâche réservée")}</div>}
          {choisi.ia.last_tool && choisi.ia.last_used && <div className="small">{tr("Dernier outil : {0} · {1}", [choisi.ia.last_tool, ago(choisi.ia.last_used)])}</div>}
          {choisi.ia.last_action && <div className={'small' + (!choisi.ia.last_action_at || ancienne(choisi.ia.last_action_at) ? ' muted' : '')}>
            {choisi.ia.last_action_at ? tr("Dernière action UEFN : {0} · {1}", [txAction(choisi.ia.last_action), ago(choisi.ia.last_action_at)]) : tr("Dernière action UEFN : {0}", [txAction(choisi.ia.last_action)])}</div>}
          {mapId && <div style={{ marginTop: 4 }}><ModeAgent mapId={mapId} a={{ id: choisi.ia.id, name: choisi.nom, scope: choisi.ia.scope }} apres={relire} /></div>}
        </> : !choisi.moi && choisi.uid && <button className="btn" style={{ marginTop: 6 }} onClick={() => signe(choisi.uid!)}>{tr("Faire signe")}</button>}
        {choisi.ia && retrait && <div className="small" style={{ borderTop: '1px solid var(--border)', paddingTop: 6, marginTop: 4, display: 'grid', gap: 6 }}>
          <span className="muted">{tr("Retirer : il sort de la salle et sa tâche non faite est libérée ; il revient à son prochain appel. Couper : il ne peut plus rien faire tant que vous ne l’avez pas réactivé.")}</span>
          <div className="row" style={{ gap: 6, flexWrap: 'wrap' }}>
            <button className="btn" onClick={() => retirer(choisi.ia!, false)}>{tr("Retirer de la salle")}</button>
            <button className="btn danger" onClick={() => retirer(choisi.ia!, true)}>{tr("Couper")}</button>
            <button className="linkbtn small" onClick={() => setRetrait(false)}>{tr("Annuler")}</button>
          </div>
        </div>}
      </div>}
    </div>
  )
}
