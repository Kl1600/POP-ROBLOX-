// Sélecteur de map de POP Roblox (#873) : tout ce que faisait celui du site (#269, #539, #549) dans Forge. Changer
// de map (une seule ouverte, décision du 28/11), créer une map ou un studio, renommer, déplacer, archiver ou supprimer
// une map, et la poignée ⋮⋮ de la barre latérale (#503, #506) : tenue, la map suit la souris dans son groupe et les
// autres s'écartent ; lâchée sur un autre groupe, elle y est déplacée après confirmation. Ordre gardé sur le compte
// (ui_prefs.forge_maps).
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Archive, ArrowRight, Building2, Check, ChevronDown, ChevronsUpDown, GripVertical, LayoutGrid, LogIn, MoreHorizontal, Pencil, RotateCcw, Settings, Trash2, User, Users } from '../icons'
import { api } from '../api'
import { useApp, studioName, type MapInfo, type Studio } from '../state'
import { tr } from '../i18n/t'
import { cssRect } from '../zoom'
import { openCreate } from './MapSwitcher'
import { ConfirmMove, isAdmin, previewMove, type Pending } from './MoveMap'
import { DeleteDialog, type DeleteTarget } from './DeleteDialog'

const ROLES: Record<string, string> = { owner: tr("propriétaire"), admin: tr("admin"), member: tr("membre"), viewer: tr("invité") }
const nomGroupe = (s: Studio) => s.personal ? tr('Mes maps (seul)') : s.name

/** Maps d'un studio dans l'ordre choisi par le compte, puis les nouvelles par date de création. */
export const ordonner = (maps: MapInfo[], ordre?: number[]) => {
  const choisies = (ordre ?? []).map(id => maps.find(m => m.id === id)).filter((m): m is MapInfo => !!m)
  return [...choisies, ...maps.filter(m => !choisies.includes(m))]
}

export function ForgeMapPicker({ ouvrir }: { ouvrir: (chemin: string) => void }) {
  const app = useApp()
  const [ouvert, setOuvert] = useState(false)
  const btn = useRef<HTMLButtonElement>(null)
  const pop = useRef<HTMLDivElement>(null)
  const [pos, setPos] = useState({ top: 0, left: 0, width: 280 })
  useLayoutEffect(() => {
    if (!ouvert || !btn.current) return
    // Comme sur le site (#539, #549) : à droite de la barre latérale, aligné sur le haut du bouton, s'il y a la place.
    const r = cssRect(btn.current)
    const side = btn.current.closest('.side')
    const sr = side ? cssRect(side) : null
    const vw = window.innerWidth / r.k, vh = window.innerHeight / r.k, w = Math.max(320, r.width)
    if (sr && sr.right + 8 + w <= vw - 8) setPos({ top: Math.max(8, Math.min(r.top, vh - 540)), left: sr.right + 8, width: w })
    else setPos({ top: r.bottom + 6, left: r.left, width: Math.max(280, r.width) })
  }, [ouvert])
  useEffect(() => {
    if (!ouvert) return
    const down = (e: MouseEvent) => { if (!pop.current?.contains(e.target as Node) && !btn.current?.contains(e.target as Node)) setOuvert(false) }
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') setOuvert(false) }
    document.addEventListener('mousedown', down); document.addEventListener('keydown', key)
    return () => { document.removeEventListener('mousedown', down); document.removeEventListener('keydown', key) }
  }, [ouvert])
  const studios = app.me?.studios ?? []
  const perso = studios.find(s => s.personal)
  const equipes = studios.filter(s => !s.personal && isAdmin(s))
  const fermerPuis = (fn: () => void) => { setOuvert(false); fn() }

  // Menu « ⋯ » d'une map ou d'un studio, affiché sous sa ligne (comme sur le site, #269).
  const [menu, setMenu] = useState<string | null>(null)
  const [renomme, setRenomme] = useState<{ id: number; name: string } | null>(null)
  const [suppr, setSuppr] = useState<DeleteTarget | null>(null)
  const [attente, setAttente] = useState<Pending | null>(null)
  const [archivesVues, setArchivesVues] = useState<number[]>([])
  useEffect(() => { if (!ouvert) { setMenu(null); setRenomme(null) } }, [ouvert])
  const renommer = async () => {
    if (!renomme?.name.trim()) return
    try { await api.patch(`/api/maps/${renomme.id}`, { name: renomme.name.trim() }); await app.reload(); app.toast(tr("Map renommée")); setRenomme(null); setMenu(null) } catch (er: any) { app.toast(er.message, true) }
  }
  const deplacer = async (m: MapInfo, from: number, to: number) => {
    setOuvert(false)
    try { setAttente(await previewMove({ id: m.id, name: m.name, from }, to)) } catch (er: any) { app.toast(er.message, true) }
  }
  const archiver = async (m: MapInfo, oui: boolean) => {
    try {
      await api.patch(`/api/maps/${m.id}`, { status: oui ? 'archived' : 'production' })
      await app.reload(); setMenu(null)
      app.toast(oui ? tr("« {0} » archivée", [m.name]) : tr("« {0} » désarchivée", [m.name]))
    } catch (er: any) { app.toast(er.message, true) }
  }

  // Ordre des maps par studio, gardé sur le compte comme celui de la barre latérale (ui_prefs.forge_nav).
  const ordres: Record<string, number[]> = app.me?.ui_prefs?.forge_maps ?? {}
  const garderOrdre = (sid: number, ids: number[]) => {
    const all = { ...(app.me?.ui_prefs ?? {}), forge_maps: { ...ordres, [sid]: ids } }
    if (app.me) app.me.ui_prefs = all
    api.put('/api/me/ui-prefs', all).catch((er: any) => app.toast(er.message, true))
  }

  // Poignée ⋮⋮ : même tri au pointeur que NavForge (debut / bouge / fin), plus le dépôt sur un autre groupe.
  const [tire, setTire] = useState<number | null>(null)
  const [vers, setVers] = useState<number | null>(null)
  const tri = useRef<{ sid: number; m: MapInfo; ids: number[]; els: HTMLElement[]; from: number; to: number; y0: number; pas: number; z: number; vers: number | null } | null>(null)
  const debut = (e: React.PointerEvent<HTMLElement>, s: Studio, m: MapInfo, ids: number[]) => {
    if (e.button !== 0) return
    e.preventDefault(); e.stopPropagation()
    const ligne = e.currentTarget.closest('.mapsw-row') as HTMLElement | null
    if (!ligne?.parentElement) return
    const els = [...ligne.parentElement.querySelectorAll<HTMLElement>(':scope > .mapsw-row')]
    const from = els.indexOf(ligne)
    const r0 = els[0].getBoundingClientRect(), r1 = els[1]?.getBoundingClientRect()
    const z = parseFloat(getComputedStyle(document.documentElement).zoom || '1') || 1
    e.currentTarget.setPointerCapture(e.pointerId)
    setMenu(null)
    for (const el of els) el.style.transition = el === ligne ? 'none' : 'transform .18s ease'
    tri.current = { sid: s.id, m, ids, els, from, to: from, y0: e.clientY, pas: r1 ? r1.top - r0.top : r0.height, z, vers: null }
    setTire(m.id)
  }
  const bouge = (e: React.PointerEvent<HTMLElement>) => {
    const t = tri.current
    if (!t) return
    // Au-dessus d'un autre groupe où l'on peut déposer : la map le suit librement, les autres reprennent leur place.
    const cible = [...(pop.current?.querySelectorAll<HTMLElement>('[data-sid]') ?? [])].find(g => { const r = g.getBoundingClientRect(); return e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom })
    const sid = cible ? Number(cible.dataset.sid) : t.sid
    const autre = sid !== t.sid && studios.some(x => x.id === sid && isAdmin(x)) ? sid : null
    if (autre !== t.vers) { t.vers = autre; setVers(autre) }
    const n = t.els.length
    const brut = e.clientY - t.y0
    const dy = autre ? brut : Math.max(-t.from * t.pas, Math.min((n - 1 - t.from) * t.pas, brut))
    t.to = autre ? t.from : Math.max(0, Math.min(n - 1, t.from + Math.round(dy / t.pas)))
    t.els.forEach((el, i) => {
      const d = i === t.from ? dy : t.from < t.to && i > t.from && i <= t.to ? -t.pas : t.to < t.from && i >= t.to && i < t.from ? t.pas : 0
      el.style.transform = d ? `translateY(${d / t.z}px)` : ''
    })
  }
  const fin = () => {
    const t = tri.current
    tri.current = null
    setTire(null); setVers(null)
    if (!t) return
    for (const el of t.els) { el.style.transition = 'none'; el.style.transform = '' }
    requestAnimationFrame(() => { for (const el of t.els) el.style.transition = '' })
    if (t.vers) { deplacer(t.m, t.sid, t.vers); return }
    if (t.to === t.from) return
    const ids = [...t.ids]
    ids.splice(t.to, 0, ...ids.splice(t.from, 1))
    garderOrdre(t.sid, ids)
  }

  const ligneMap = (s: Studio, m: MapInfo, ids: number[], archivee: boolean) => {
    const cur = m.id === app.map?.id, k = 'm' + m.id, admin = isAdmin(s)
    const derniere = !s.personal && s.maps.length <= 1
    return <div key={m.id} className={'mapsw-row' + (menu === k ? ' open' : '') + (tire === m.id ? ' dragging' : '')} onContextMenu={e => { if (!admin) return; e.preventDefault(); setMenu(k) }}>
      <button role="menuitem" aria-current={cur ? 'true' : undefined} className={'mapsw-item' + (cur ? ' on' : '') + (archivee ? ' archivee' : '') + (tire === m.id ? ' dragging' : '')} onClick={() => { setOuvert(false); app.setMapId(m.id) }}>
        <span>{m.name}</span>{cur && <em className="mapsw-cur"><Check size={13} />{tr('Ouverte')}</em>}
      </button>
      {admin && !archivee && <span className="nav-grip mapsw-grip" title={tr('Glisser pour réordonner, ou vers un autre groupe pour déplacer la map')} aria-hidden
        onClick={e => { e.preventDefault(); e.stopPropagation() }}
        onPointerDown={e => debut(e, s, m, ids)} onPointerMove={bouge} onPointerUp={fin} onPointerCancel={fin}><GripVertical size={14} strokeWidth={1.75} /></span>}
      {admin && <button className="mapsw-more" aria-label={tr("Actions de la map {0}", [m.name])} aria-expanded={menu === k} onClick={() => { setMenu(menu === k ? null : k); setRenomme(null) }}><MoreHorizontal size={15} /></button>}
      {menu === k && <div className="mapsw-menu" role="menu">
        {renomme?.id === m.id
          ? <form className="mapsw-rename" onSubmit={e => { e.preventDefault(); renommer() }}><input className="field" autoFocus maxLength={60} value={renomme.name} onChange={e => setRenomme({ id: m.id, name: e.target.value })} aria-label={tr("Nouveau nom")} /><button className="btn sm pri">{tr("OK")}</button></form>
          : <button role="menuitem" onClick={() => setRenomme({ id: m.id, name: m.name })}><Pencil size={14} />{tr("Renommer")}</button>}
        {studios.filter(t => t.id !== s.id && isAdmin(t)).map(t => <button key={t.id} role="menuitem" onClick={() => deplacer(m, s.id, t.id)}><ArrowRight size={14} />{tr("Déplacer vers {0}", [nomGroupe(t)])}</button>)}
        {archivee
          ? <button role="menuitem" onClick={() => archiver(m, false)}><RotateCcw size={14} />{tr("Désarchiver")}</button>
          : <button role="menuitem" onClick={() => archiver(m, true)}><Archive size={14} />{tr("Archiver")}</button>}
        {derniere
          ? <div className="mapsw-note">{tr("Dernière map du studio : supprimez plutôt le studio, ou créez une autre map d’abord.")}</div>
          : <button role="menuitem" className="danger" onClick={() => { setOuvert(false); setSuppr({ kind: 'map', id: m.id, name: m.name, studioId: s.id }) }}><Trash2 size={14} />{tr("Supprimer la map")}</button>}
      </div>}
    </div>
  }

  if (!studios.length) return null
  return <div className="mapsw lbl">
    {attente && app.me && <ConfirmMove p={attente} studios={app.me.studios} onClose={() => setAttente(null)} />}
    {suppr && <DeleteDialog t={suppr} onClose={() => setSuppr(null)} />}
    <button ref={btn} className="mapsw-btn" onClick={() => setOuvert(o => !o)} aria-haspopup="menu" aria-expanded={ouvert} title={tr("Changer de map")}>
      <span className="mapsw-txt"><b>{app.map?.name ?? tr("Choisir une map")}</b><small>{app.studio ? studioName(app.studio) : ''}</small></span>
      <ChevronsUpDown size={16} strokeWidth={1.75} />
    </button>
    {ouvert && <div ref={pop} className={'mapsw-pop' + (tire ? ' mapsw-tri' : '')} role="menu" style={{ top: pos.top, left: pos.left, width: pos.width }}>
      {studios.map(s => {
        const actives = ordonner(s.maps.filter(m => m.status !== 'archived'), ordres[s.id])
        const archivees = s.maps.filter(m => m.status === 'archived')
        const ids = actives.map(m => m.id)
        const peut = !!tire && isAdmin(s) && tri.current?.sid !== s.id
        const vues = archivesVues.includes(s.id)
        return <div key={s.id} data-sid={s.id} className={'mapsw-group' + (peut ? ' drop-ok' : '') + (peut && vers === s.id ? ' drop-over' : '')}>
          <div className="mapsw-studio">
            <span className="mapsw-gico">{s.personal ? <User size={14} /> : <Building2 size={14} />}</span>
            <span className="mapsw-gname">{nomGroupe(s)}</span>
            {!s.personal && <span className="mapsw-role">{ROLES[s.role] ?? s.role}</span>}
            <span className="mapsw-count">{actives.length}</span>
            {!s.personal && <button className="mapsw-more" aria-label={tr("Actions du studio {0}", [s.name])} aria-expanded={menu === 's' + s.id} onClick={() => setMenu(menu === 's' + s.id ? null : 's' + s.id)}><MoreHorizontal size={15} /></button>}
          </div>
          {menu === 's' + s.id && <div className="mapsw-menu" role="menu">
            <button role="menuitem" onClick={() => fermerPuis(() => ouvrir(`/studio/${s.id}/maps`))}><LogIn size={14} />{tr("Ouvrir le studio")}</button>
            {isAdmin(s) && <button role="menuitem" onClick={() => fermerPuis(() => ouvrir(`/studio/${s.id}/parametres`))}><Settings size={14} />{tr("Paramètres du studio")}</button>}
            {s.role === 'owner' && <button role="menuitem" className="danger" onClick={() => { setOuvert(false); setSuppr({ kind: 'studio', id: s.id, name: s.name, studioId: s.id, maps: s.maps.length }) }}><Trash2 size={14} />{tr("Supprimer le studio")}</button>}
          </div>}
          <div className="mapsw-liste">{actives.map(m => ligneMap(s, m, ids, false))}</div>
          {actives.length === 0 && <div className="mapsw-empty">{s.personal ? tr('Les maps que vous faites seul.') : tr('Aucune map dans ce studio.')}</div>}
          {archivees.length > 0 && <>
            <button type="button" className="mapsw-archives" aria-expanded={vues} onClick={() => setArchivesVues(v => vues ? v.filter(x => x !== s.id) : [...v, s.id])}>
              <Archive size={13} />{tr("Archivées ({0})", [archivees.length])}<ChevronDown size={13} className={'navsec-chev' + (vues ? '' : ' off')} />
            </button>
            {vues && <div className="mapsw-liste">{archivees.map(m => ligneMap(s, m, [], true))}</div>}
          </>}
        </div>
      })}
      <div className="mapsw-foot">
        <div className="mapsw-studio"><span className="mapsw-gname">{tr('Créer')}</span></div>
        {perso && <button role="menuitem" className="mapsw-item add" onClick={() => fermerPuis(() => openCreate({ kind: 'map', studioId: perso.id }))}><User size={15} /><span>{tr('Nouvelle map perso')}</span></button>}
        {equipes.length > 0 && <button role="menuitem" className="mapsw-item add" onClick={() => fermerPuis(() => openCreate({ kind: 'map', studioId: (equipes.find(t => t.id === app.studio?.id) ?? equipes[0]).id }))}><Building2 size={15} /><span>{tr('Nouvelle map dans un studio')}</span></button>}
        <button role="menuitem" className="mapsw-item add" onClick={() => fermerPuis(() => openCreate({ kind: 'studio' }))}><Users size={15} /><span>{tr('Créer un studio (équipe)')}</span></button>
      </div>
      <div className="mapsw-foot">
        <button role="menuitem" className="mapsw-item" onClick={() => fermerPuis(() => ouvrir('/parametres?onglet=maps'))}><LayoutGrid size={15} /><span>{tr("Gérer les maps")}</span></button>
        {studios.some(isAdmin) && <div className="mapsw-hint">{tr("Astuce : tenez ⋮⋮ pour réordonner une map, ou lâchez-la sur un autre groupe pour la déplacer.")}</div>}
      </div>
    </div>}
  </div>
}
