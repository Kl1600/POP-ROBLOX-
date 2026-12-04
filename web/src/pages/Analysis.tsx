import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { Flame, RefreshCw, Star, X, ExternalLink, TrendingUp, TrendingDown, Search } from '../icons'
import { ago, api } from '../api'
import { useApp, useLoad } from '../state'
import { CardHead, Empty, PageHead, useDialog, Layer } from '../components/ui'
import { tr, LOCALE } from '../i18n/t'
import { useNav } from '../routes'

const n = (v?: number | null) => v === null || v === undefined ? '—' : v >= 1e6 ? (v / 1e6).toFixed(1).replace('.', ',') + ' M' : v >= 1e4 ? Math.round(v / 1e3) + ' k' : v.toLocaleString(LOCALE)
const pct = (v?: number | null) => v === null || v === undefined ? '—' : `${Math.round(v * 100)} %`
const day = (d?: string) => d ? new Date(d + 'T12:00:00').toLocaleDateString(LOCALE, { day: 'numeric', month: 'short' }) : '—'

function Status() {
  const { data, reload } = useLoad<any>('/api/analytics/status')
  const [busy, setBusy] = useState(false)
  useEffect(() => { if (!busy) return; const t = setInterval(reload, 4000); const s = setTimeout(() => setBusy(false), 120000); return () => { clearInterval(t); clearTimeout(s) } }, [busy])
  if (!data) return null
  const partial = !data.catalog_done || data.popular_source?.error
  return <div style={{ display: 'grid', gap: 8 }}>
    <div className="row small muted" style={{ flexWrap: 'wrap' }}>
      <span>{tr("Source : API officielle Fortnite d’Epic · {0} maps au catalogue, {1} jouées hier{2}{3}", [n(data.islands), n(data.active), data.latest_day ? tr(" · données jusqu’au {0}", [day(data.latest_day)]) : '', data.last_ok ? tr(" · mise à jour {0}", [ago(data.last_ok)]) : ''])}</span>
      {data.error && <span className="badge b-r" title={data.error}>{tr("Dernière collecte en erreur")}</span>}
      <button className="btn" style={{ height: 32 }} disabled={busy} onClick={async () => { await api.post('/api/analytics/refresh'); setBusy(true) }}><RefreshCw size={14} className={busy ? 'spin' : ''} />{busy ? tr("Collecte…") : tr("Actualiser")}</button>
    </div>
    {partial && <div className="b-callout small" style={{ lineHeight: 1.5 }}>
      <b style={{ fontWeight: 500 }}>{tr("Chiffres encore partiels.")}</b>{' '}{tr("L’API d’Epic liste les maps de la plus récente à la plus ancienne, sans classement par joueurs. POP parcourt donc tout le catalogue petit à petit ({0}, {1} maps encore à mesurer){2}.", [data.catalog_done ? tr("parcours terminé") : tr("parcours en cours"), n(data.unmeasured), data.popular_source?.count ? tr(" et mesure en priorité {0} maps populaires repérées dans les vidéos", [data.popular_source.count]) : ''])}{' '}{data.popular_source?.error && <>{' '}{tr("Liste des maps populaires indisponible : {0}.", [data.popular_source.error])}</>}{' '}{tr("Comptez quelques heures après le premier lancement pour des résultats fiables.")}{' '}</div>}
  </div>
}

/** Fiche d'une île : 7 jours de joueurs, CCU, rétention, et suivi. */
export function IslandDrawer({ code, onClose }: { code: string; onClose: () => void }) {
  const dlg = useDialog(onClose)
  const { toast } = useApp()
  const { data, reload, error } = useLoad<any>(`/api/analytics/islands/${code}`, [code])
  const series = (data?.series ?? []).filter((s: any) => s.players !== null)
  const max = Math.max(1, ...series.map((s: any) => s.players ?? 0))
  return <Layer>
    <div className="scrim" onClick={onClose} />
    <aside ref={dlg as any} tabIndex={-1} aria-modal="true" role="dialog" className="drawer" aria-label={tr("Fiche de l’île")}>
      <div className="row" style={{ justifyContent: 'space-between' }}><h2 style={{ margin: 0, fontWeight: 500, fontSize: 20 }}>{data?.title || code}</h2><button className="iconbtn" aria-label={tr("Fermer")} onClick={onClose}><X size={18} /></button></div>
      {error && <p className="err">{String((error as any)?.message ?? error)}</p>}
      {data?.unavailable && <><p className="small muted mono" style={{ margin: '6px 0 12px' }}>{code}</p><div className="b-callout" style={{ lineHeight: 1.5 }}>{data.unavailable}</div>
        <div className="row" style={{ marginTop: 12 }}><a className="btn" href={`https://fortnite.gg/island?code=${code}`} target="_blank" rel="noreferrer"><ExternalLink size={16} />{tr("Chercher sur fortnite.gg")}</a></div></>}
      {data && !data.unavailable && <>
        <p className="small muted" style={{ margin: '6px 0 12px' }}><span className="mono">{code}</span>{data.creator && ` · ${data.creator}`}</p>
        <div className="row" style={{ flexWrap: 'wrap', gap: 6 }}>{(data.tags ?? []).map((t: string) => <span key={t} className="chip" style={{ height: 26 }}>{t}</span>)}</div>
        <div className="row" style={{ margin: '14px 0', flexWrap: 'wrap' }}>
          <button className={'btn' + (data.watched ? '' : ' pri')} onClick={async () => { await api.post('/api/analytics/watch', { code, on: !data.watched }); reload(); toast(data.watched ? tr("Île retirée du suivi") : tr("Île suivie : mesurée à chaque collecte")) }}><Star size={16} />{data.watched ? tr("Ne plus suivre") : tr("Suivre cette île")}</button>
          <a className="btn" href={`https://www.fortnite.com/@${encodeURIComponent(data.creator || '')}/${code}`} target="_blank" rel="noreferrer"><ExternalLink size={16} />{tr("Voir sur fortnite.com")}</a>
          <a className="btn" href={`https://fortnite.gg/island?code=${code}`} target="_blank" rel="noreferrer"><ExternalLink size={16} />{tr("Joueurs en direct (fortnite.gg)")}</a>
        </div>
        <div className="dsec">{tr("Joueurs uniques par jour")}</div>
        {series.length === 0 ? <p className="small muted">{tr("Pas encore de données (moins de 5 joueurs par jour, ou île jamais mesurée).")}</p> :
          <div className="minibars">{series.map((s: any) => <div key={s.day} title={tr("{0} : {1} joueurs", [day(s.day), n(s.players)])}><span style={{ height: `${(s.players / max) * 100}%` }} /><em>{day(s.day).replace('.', '')}</em></div>)}</div>}
        <table className="tbl" style={{ marginTop: 14 }}><thead><tr><th>{tr("Jour")}</th><th>{tr("Joueurs")}</th><th>{tr("Pic CCU")}</th><th>{tr("Parties")}</th><th>{tr("Min/joueur")}</th><th>D1</th></tr></thead>
          <tbody>{series.slice().reverse().map((s: any) => <tr key={s.day}><td>{day(s.day)}</td><td>{n(s.players)}</td><td>{n(s.peak_ccu)}</td><td>{n(s.plays)}</td><td>{s.avg_minutes ? Math.round(s.avg_minutes) : '—'}</td><td>{pct(s.d1)}</td></tr>)}</tbody></table>
      </>}
    </aside>
  </Layer>
}

export function useIsland() {
  const [code, setCode] = useState<string | null>(null)
  return { code, open: setCode, drawer: code ? <IslandDrawer code={code} onClose={() => setCode(null)} /> : null }
}

function Filters({ q, setQ, tag, setTag, tags }: { q?: string; setQ?: (v: string) => void; tag: string; setTag: (v: string) => void; tags: string[] }) {
  return <div className="row" style={{ flexWrap: 'wrap' }}>
    {setQ && <label className="search" style={{ flex: '0 1 280px' }}><Search size={16} /><input placeholder={tr("Nom, créateur, code")} value={q} onChange={e => setQ(e.target.value)} aria-label={tr("Filtrer")} /></label>}
    <select className="field" value={tag} onChange={e => setTag(e.target.value)} aria-label={tr("Genre")}><option value="">{tr("Tous les genres")}</option>{tags.map(t => <option key={t}>{t}</option>)}</select>
  </div>
}

export function Trending() {
  const [q, setQ] = useState('')
  const [tag, setTag] = useState('')
  const [epic, setEpic] = useState(false)
  const { data } = useLoad<any[]>(`/api/analytics/trending?tag=${encodeURIComponent(tag)}&epic=${epic}&q=${encodeURIComponent(q)}`, [tag, epic, q])
  const { data: market } = useLoad<any>('/api/analytics/market')
  const { data: rising } = useLoad<any>('/api/analytics/rising')
  const isl = useIsland()
  return <main className="content">
    <PageHead title={tr("Maps qui marchent")} help={tr("Les îles Fortnite qui ont le plus de joueurs en ce moment, avec leur évolution sur la veille.")} />
    <Status />
    {rising?.items?.length > 0 && <section className="card">
      <CardHead icon={<Flame size={18} />} title={tr("Ça monte maintenant")} sub={tr("Plus de joueurs ces 3 dernières heures que d’habitude. Relevé chaque heure.")} />
      <div className="rgrid">{rising.items.slice(0, 12).map((r: any) => <button key={r.code} className="rcard" onClick={() => isl.open(r.code)}>
        <span className="badge b-g"><TrendingUp size={12} />×{String(r.ratio).replace('.', ',')}</span>
        <b>{r.title || r.code}</b>
        <span className="small muted">{tr("{0} joueurs en même temps, {1} d’habitude", [n(r.now), n(r.usual)])}</span>
      </button>)}</div>
    </section>}
    <section className="card">
      <div className="row" style={{ justifyContent: 'space-between', flexWrap: 'wrap', marginBottom: 12 }}>
        <div className="row" style={{ flexWrap: 'wrap', gap: 12 }}>
          <Filters tag={tag} setTag={setTag} tags={(market?.tags ?? []).map((t: any) => t.tag)} />
          <label className="row small" style={{ gap: 6 }}><input type="checkbox" checked={epic} onChange={e => setEpic(e.target.checked)} />{tr("Inclure les modes d’Epic")}</label>
        </div>
        <label className="search" style={{ flex: '0 1 280px', marginLeft: 'auto' }}><Search size={16} /><input placeholder={tr("Nom, créateur, code")} value={q} onChange={e => setQ(e.target.value)} aria-label={tr("Chercher une map")} /></label>
      </div>
      {!data ? null : data.length === 0 ? <Empty text={tr("Pas encore de données : la première collecte prend quelques minutes.")} /> :
        <div style={{ overflowX: 'auto' }}><table className="tbl"><thead><tr><th>#</th><th>{tr("Map")}</th><th>{tr("Joueurs (jour)")}</th><th>{tr("Évolution")}</th><th>{tr("Pic CCU")}</th><th>{tr("Min/joueur")}</th><th>{tr("Rétention D1")}</th><th>{tr("Genres")}</th></tr></thead>
          <tbody>{data.map((r, i) => <tr key={r.code} className="rowlink" tabIndex={0} onClick={() => isl.open(r.code)} onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); isl.open(r.code) } }}>
            <td className="muted">{i + 1}</td><td><b style={{ fontWeight: 500 }}>{r.title || r.code}</b><div className="small muted mono">{r.code} · {r.creator}</div></td>
            <td>{n(r.players)}</td><td>{r.growth === null ? '—' : <span className={'badge ' + (r.growth >= 0 ? 'b-g' : 'b-r')}>{r.growth >= 0 ? <TrendingUp size={12} /> : <TrendingDown size={12} />}{r.growth > 0 ? '+' : ''}{r.growth} %</span>}</td>
            <td>{n(r.peak_ccu)}</td><td>{r.avg_minutes ? Math.round(r.avg_minutes) : '—'}</td><td>{pct(r.d1)}</td><td className="small muted">{(r.tags ?? []).slice(0, 3).join(', ')}</td>
          </tr>)}</tbody></table></div>}
    </section>
    {isl.drawer}
  </main>
}

export function Launches() {
  const [tag, setTag] = useState('')
  const { data } = useLoad<any[]>(`/api/analytics/launches?tag=${encodeURIComponent(tag)}`, [tag])
  const { data: market } = useLoad<any>('/api/analytics/market')
  const isl = useIsland()
  return <main className="content">
    <PageHead title={tr("Meilleurs démarrages")} help={tr("Les îles sorties récemment qui ont fait les meilleures statistiques dès leur premier jour.")} />
    <Status />
    <section className="card">
      <div style={{ marginBottom: 12 }}><Filters tag={tag} setTag={setTag} tags={(market?.tags ?? []).map((t: any) => t.tag)} /></div>
      {!data ? null : data.length === 0 ? <Empty text={tr("Pas encore de sortie mesurée : POP repère les nouvelles îles à chaque collecte (toutes les 30 minutes).")} /> :
        <div style={{ overflowX: 'auto' }}><table className="tbl"><thead><tr><th>#</th><th>{tr("Map")}</th><th>{tr("Sortie")}</th><th>{tr("Joueurs jour 1")}</th><th>{tr("Pic CCU jour 1")}</th><th>{tr("Parties jour 1")}</th><th>{tr("Joueurs aujourd’hui")}</th><th>{tr("Rétention D1")}</th></tr></thead>
          <tbody>{data.map((r, i) => <tr key={r.code} className="rowlink" tabIndex={0} onClick={() => isl.open(r.code)} onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); isl.open(r.code) } }}>
            <td className="muted">{i + 1}</td><td><b style={{ fontWeight: 500 }}>{r.title || r.code}</b><div className="small muted mono">{r.code} · {(r.tags ?? []).slice(0, 2).join(', ')}</div></td>
            <td>{day(r.launch_day)}</td><td><b style={{ fontWeight: 500 }}>{n(r.launch_players)}</b></td><td>{n(r.launch_ccu)}</td><td>{n(r.launch_plays)}</td><td>{n(r.players_now)}</td><td>{pct(r.d1)}</td>
          </tr>)}</tbody></table></div>}
      <p className="small muted">{tr("Le « jour 1 » est le premier jour où l’API Fortnite publie des chiffres pour l’île (au moins 5 joueurs). Les îles sorties avant la fenêtre de 7 jours de l’API ne sont pas comptées.")}</p>
    </section>
    {isl.drawer}
  </main>
}

const VERDICT: Record<string, { label: string; cls: string; why: string; tip: string }> = {
  opportunite: { label: tr("Bonne opportunité"), cls: 'b-g', why: tr("Une map normale de ce genre attire bien du monde, et peu de nouvelles maps arrivent en face."), tip: tr("Bon genre pour se lancer : soignez la première minute de jeu pour garder les joueurs.") },
  dispute: { label: tr("Populaire mais disputé"), cls: 'b-o', why: tr("Beaucoup de joueurs, mais aussi beaucoup de maps et de nouvelles sorties."), tip: tr("Il y a du public, mais il faudra une idée qui se démarque (mécanique, thème, miniature).") },
  domine: { label: tr("Dominé par quelques maps"), cls: 'b-r', why: tr("Les 3 premières maps prennent presque tous les joueurs."), tip: tr("Difficile d’y percer sans un angle nouveau : les joueurs restent sur les maps connues.") },
  sature: { label: tr("Saturé"), cls: 'b-r', why: tr("Beaucoup de maps pour peu de joueurs chacune."), tip: tr("À éviter, sauf si votre map apporte quelque chose de vraiment différent.") },
  niche: { label: tr("Niche"), cls: 'b-b', why: tr("Peu de maps et un public plus petit."), tip: tr("Peu de concurrence : bien pour une première map ou pour tester une idée.") },
}
const FILTERS: [string, string][] = [['', tr("Tous")], ['opportunite', tr("Opportunités")], ['dispute', tr("Disputés")], ['domine', tr("Dominés")], ['sature', tr("Saturés")], ['niche', tr("Niches")]]
const cap = (t: string) => t.charAt(0).toUpperCase() + t.slice(1)
const signed = (v?: number | null) => v === null || v === undefined ? null : `${v > 0 ? '+' : ''}${Math.round(v)} %`

function Trend({ v }: { v?: number | null }) {
  if (v === null || v === undefined) return <span className="small muted">—</span>
  const up = v >= 3, down = v <= -3
  return <span className="small" style={{ color: up ? 'var(--tg)' : down ? 'var(--tr)' : 'var(--text2)', display: 'inline-flex', alignItems: 'center', gap: 3, whiteSpace: 'nowrap' }}>
    {up ? <TrendingUp size={14} /> : down ? <TrendingDown size={14} /> : null}{signed(v)}</span>
}
function Spark({ series }: { series: any[] }) {
  const pts = series.filter(s => s.players !== null && s.players !== undefined)
  const max = Math.max(1, ...pts.map(s => s.players))
  return <div className="spark" aria-hidden>{series.map(s => <span key={s.day} style={{ height: `${Math.max(4, ((s.players ?? 0) / max) * 100)}%`, opacity: s.players === null ? 0.2 : 1 }} />)}</div>
}

function GenreDrawer({ g, onClose, openIsland }: { g: any; onClose: () => void; openIsland: (c: string) => void }) {
  const dlg = useDialog(onClose)
  const v = VERDICT[g.verdict]
  const max = Math.max(1, ...g.series.map((s: any) => s.players ?? 0))
  return <Layer>
    <div className="scrim" onClick={onClose} />
    <aside ref={dlg as any} tabIndex={-1} aria-modal="true" role="dialog" className="drawer" aria-label={tr("Genre {0}", [g.tag])}>
      <div className="row" style={{ justifyContent: 'space-between' }}><h2 style={{ margin: 0, fontWeight: 500, fontSize: 22 }}>{cap(g.tag)}</h2><button className="iconbtn" aria-label={tr("Fermer")} onClick={onClose}><X size={18} /></button></div>
      <div style={{ margin: '10px 0 16px' }}><span className={'badge ' + v.cls}>{v.label}</span></div>
      <p style={{ margin: '0 0 6px', lineHeight: 1.5 }}>{v.why}</p>
      <p className="b-callout" style={{ margin: '0 0 18px', lineHeight: 1.5 }}><b style={{ fontWeight: 500 }}>{tr("Conseil :")}</b> {v.tip}</p>
      <div className="facts">
        <div><b>{n(g.typical_players)}</b><span>{tr("joueurs pour une map typique du genre (par jour)")}</span></div>
        <div><b>{g.islands}</b><span>{tr("maps de ce genre mesurées, dont {0} sorties cette semaine", [g.new_7d])}</span></div>
        <div><b>{n(g.players)}</b><span>{tr("joueurs au total hier, soit {0} % de tous les joueurs des maps créateurs", [g.share.toFixed(1).replace('.', ',')])}</span></div>
        <div><b>{g.d1 === null ? '—' : pct(g.d1)}</b><span>{tr("des joueurs reviennent le lendemain (rétention J+1)")}</span></div>
        {g.minutes && <div><b>{g.minutes} min</b><span>{tr("de jeu en moyenne par joueur")}</span></div>}
        <div><b>{g.top3_share} %</b><span>{tr("des joueurs sont sur les 3 plus grosses maps")}</span></div>
        <div><b><Trend v={g.trend} /></b><span>{tr("d’évolution des joueurs sur la période mesurée")}</span></div>
      </div>
      <div className="dsec">{tr("Joueurs par jour")}</div>
      <div className="minibars">{g.series.map((s: any) => <div key={s.day} title={tr("{0} : {1} joueurs", [day(s.day), n(s.players)])}><span style={{ height: `${((s.players ?? 0) / max) * 100}%` }} /><em>{day(s.day).replace('.', '')}</em></div>)}</div>
      <div className="dsec">{tr("Maps en tête")}</div>
      <div className="list">{g.top.map((m: any, i: number) => <button key={m.code} className="li rowlink" style={{ border: 0, background: 'none', font: 'inherit', color: 'inherit', textAlign: 'left', width: '100%' }} onClick={() => openIsland(m.code)}>
        <span className="muted" style={{ width: 18 }}>{i + 1}</span><span style={{ flex: 1 }}>{m.title || m.code}</span><span className="small muted">{n(m.players)} joueurs</span></button>)}</div>
    </aside>
  </Layer>
}

export function Market({ title, bar }: { title?: string; bar?: ReactNode } = {}) {
  const { data } = useLoad<any>('/api/analytics/market')
  const [filter, setFilter] = useState('')
  const [q, setQ] = useState('')
  const [sort, setSort] = useState<'players' | 'score' | 'trend'>('score')
  const [genre, setGenre] = useState<any>(null)
  const isl = useIsland()
  const all: any[] = data?.tags ?? []
  const tags = useMemo(() => all.filter(t => (!filter || t.verdict === filter) && (!q || t.tag.includes(q.toLowerCase()))).sort((a, b) => (b[sort] ?? -1e9) - (a[sort] ?? -1e9)), [data, filter, q, sort])
  const counts = useMemo(() => Object.fromEntries(FILTERS.map(([k]) => [k, k ? all.filter(t => t.verdict === k).length : all.length])), [data])
  const best = useMemo(() => [...all].filter(t => t.verdict === 'opportunite').sort((a, b) => b.score - a.score)[0], [data])
  const biggest = all[0]
  const rising = useMemo(() => [...all].filter(t => t.trend !== null && t.islands >= 5).sort((a, b) => b.trend - a.trend)[0], [data])
  const crowded = useMemo(() => [...all].filter(t => t.verdict === 'sature').sort((a, b) => b.islands - a.islands)[0], [data])
  const Pick = ({ t }: { t: any }) => <button className="link" style={{ fontWeight: 500 }} onClick={() => setGenre(t)}>{cap(t.tag)}</button>
  return <main className="content">
    <PageHead title={title ?? tr("Analyse du marché")} help={tr("Les genres qui attirent les joueurs et ceux où il y a de la place.")} />
    {bar}
    <Status />
    {!data ? null : all.length === 0 ? <section className="card"><Empty text={tr("Pas encore assez de données : la première collecte prend quelques minutes, revenez un peu plus tard.")} /></section> : <>
      <details className="card fold" open>
        <summary><CardHead title={tr("En bref")} sub={tr("Chiffres du {0}", [day(data.last_day)])} /></summary>
        <ul className="brief">
          <li><b>{n(data.total_players)}</b>{' '}{tr("joueurs ont joué hier à")}{' '}<b>{n(data.islands)}</b>{' '}{tr("maps de créateurs")}{data.total_trend !== null && data.total_trend !== undefined ? <> (<Trend v={data.total_trend} />{' '}{tr("depuis le {0}, à maps égales)", [day(data.first_day)])}</> : null}{tr(". Une map typique attire environ")}{' '}<b>{n(data.typical_players)}</b>{' '}{tr("joueurs par jour.")}</li>
          {best && <li>{tr("Meilleure opportunité :")}{' '}<Pick t={best} />{tr(". Une map typique y attire {0} joueurs par jour, pour {1} maps en concurrence.", [n(best.typical_players), best.islands])}</li>}
          {rising && rising.trend > 0 && <li>{tr("Le genre qui monte le plus :")}{' '}<Pick t={rising} /> (<Trend v={rising.trend} />).</li>}
        </ul>
      </details>

      <details className="card fold" open>
        <summary><CardHead title={tr("Les genres")} sub={tr("Cliquez un genre pour le détail.")} /></summary>
        <div className="row" style={{ flexWrap: 'wrap', gap: 8, marginBottom: 14 }}>
          {FILTERS.map(([k, l]) => counts[k] > 0 || !k ? <button key={k} className={'chip' + (filter === k ? ' on' : '')} style={{ height: 32 }} onClick={() => setFilter(k)}>{l} <span className="muted" style={{ opacity: 0.7 }}>{counts[k]}</span></button> : null)}
          <span style={{ flex: 1 }} />
          <label className="search" style={{ flex: '0 1 200px', height: 34 }}><Search size={15} /><input placeholder={tr("Chercher un genre")} value={q} onChange={e => setQ(e.target.value)} aria-label={tr("Chercher un genre")} /></label>
          <select className="field" style={{ height: 34 }} value={sort} onChange={e => setSort(e.target.value as any)} aria-label={tr("Trier")}><option value="score">{tr("Meilleures opportunités")}</option><option value="players">{tr("Les plus joués")}</option><option value="trend">{tr("Qui montent le plus")}</option></select>
        </div>
        {tags.length === 0 ? <p className="small muted">{tr("Aucun genre dans cette catégorie.")}</p> :
          <div className="genres">{tags.map(t => { const v = VERDICT[t.verdict]; return <button key={t.tag} className="genre" onClick={() => setGenre(t)}>
            <div className="row" style={{ justifyContent: 'space-between', gap: 8 }}><b className="gname">{cap(t.tag)}</b><Trend v={t.trend} /></div>
            <span className={'badge ' + v.cls} style={{ alignSelf: 'flex-start' }}>{v.label}</span>
            <div className="gbig"><b>{n(t.typical_players)}</b>{' '}{tr("joueurs / map typique")}</div>
            <div className="small muted">{tr("{0} maps · {1} nouvelle{2} cette semaine{3}", [t.islands, t.new_7d, t.new_7d > 1 ? 's' : '', t.d1 !== null ? tr(" · {0} reviennent", [pct(t.d1)]) : ''])}</div>
            <Spark series={t.series} />
          </button> })}</div>}
      </details>
    </>}

    <details className="card howto"><summary>{tr("Comment lire ces chiffres ?")}</summary>
      <ul>
        <li><b>{tr("Joueurs / map typique")}</b>{' '}{tr(": combien de joueurs par jour attire une map « moyenne » du genre (la médiane, pour ne pas être faussé par une map géante).")}</li>
        <li><b>{tr("Reviennent")}</b>{' '}{tr(": part des joueurs qui rejouent le lendemain (rétention J+1). Au-dessus de 20 %, c’est bon.")}</li>
        <li><b>{tr("Évolution")}</b>{' '}{tr(": joueurs du dernier jour comparés au premier jour mesuré (jusqu’à 7 jours), sur les mêmes maps, pour ne pas compter les nouvelles sorties comme une hausse.")}</li>
        <li><b>{tr("Verdict")}</b>{' '}{tr(": calculé à partir des joueurs par map, du nombre de maps, des nouvelles sorties et du poids des 3 plus grosses maps.")}</li>
        <li>{tr("Source : API publique Fortnite d’Epic, qui ne publie pas les chiffres des maps de moins de 5 joueurs.")}</li>
      </ul>
    </details>
    {genre && <GenreDrawer g={genre} onClose={() => setGenre(null)} openIsland={c => { setGenre(null); isl.open(c) }} />}
    {isl.drawer}
  </main>
}

function Source({ name, desc, src, children }: { name: string; desc: string; src: any; children?: React.ReactNode }) {
  return <div className="srcrow">
    <div style={{ flex: 1, minWidth: 220 }}>
      <div className="row" style={{ gap: 8 }}><b style={{ fontWeight: 500 }}>{name}</b>{src?.configured ? (src.error ? <span className="badge b-r" title={src.error}>{tr("Erreur")}</span> : <span className="badge b-g">{tr("Connecté")}</span>) : <span className="badge">{tr("Non connecté")}</span>}</div>
      <div className="small muted">{desc}</div>
      {src?.configured && <div className="small muted">{tr("{0} vidéos{1}", [src.videos, src.last_ok ? tr(" · collecte {0}", [ago(src.last_ok)]) : ''])}</div>}
      {src?.error && <div className="small" style={{ color: 'var(--tr)' }}>{src.error}</div>}
    </div>
    {children}
  </div>
}

export function TikTok({ sid, title, bar }: { sid?: number; title?: string; bar?: ReactNode } = {}) {
  const app = useApp()
  const { toast } = app
  // Studio dont on lit les tendances : celui passé en paramètre (espace perso ou studio), sinon le studio en cours.
  const studio = (sid ? app.me?.studios.find(s => s.id === sid) : app.studio) ?? null
  const role = studio?.role ?? 'viewer'
  const isAdmin = role === 'owner' || role === 'admin'
  const { data, reload } = useLoad<any>(studio ? `/api/studios/${studio.id}/tiktok` : null, [studio?.id])
  const { data: integ, reload: reloadI } = useLoad<any>(studio && isAdmin ? `/api/studios/${studio.id}/integrations` : null, [studio?.id])
  const [busy, setBusy] = useState(false)
  const [setup, setSetup] = useState<string | null>(null)
  const [platform, setPlatform] = useState('')
  const isl = useIsland()
  const nav = useNav()
  const tcfg = integ?.apify?.config ?? {}
  const ycfg = integ?.youtube?.config ?? {}
  const save = async (kind: string, c: any) => { try { await api.put(`/api/studios/${studio!.id}/integrations/${kind}`, { enabled: true, config: c }); reloadI(); reload(); setSetup(null); toast(tr("Enregistré")) } catch (e: any) { toast(e.message, true) } }
  const refresh = async () => { setBusy(true); try { const r = await api.post(`/api/studios/${studio!.id}/tiktok/refresh`); toast(tr("{0} vidéos collectées{1}", [r.videos, r.errors?.length ? ' · ' + r.errors.join(' · ') : '']), !!r.errors?.length); reload() } catch (e: any) { toast(e.message, true) } finally { setBusy(false) } }
  const src = data?.sources ?? {}
  const vids = (data?.videos ?? []).filter((v: any) => !platform || v.platform === platform)
  const rising = (data?.hashtags ?? []).filter((h: any) => h.rising)
  const KeyForm = ({ kind, k, ph, cfg }: { kind: string; k: string; ph: string; cfg: any }) => <form className="row" style={{ marginTop: 10 }} onSubmit={e => { e.preventDefault(); const t = (e.currentTarget.elements.namedItem('t') as HTMLInputElement).value.trim(); if (t) save(kind, { ...cfg, [k]: t }) }}>
    <input name="t" type="password" className="field mono" style={{ flex: 1 }} placeholder={ph} /><button className="btn pri">{tr("Enregistrer")}</button></form>
  return <main className="content">
    <PageHead title={title ?? tr("Tendances vidéo")} help={tr("Ce qui marche en vidéo autour de Fortnite, sur TikTok et YouTube Shorts : hashtags qui montent, sons, vidéos qui décollent et maps mises en avant.")}>
      {data?.configured && ['owner', 'admin', 'member'].includes(role) && <button className="btn pri" disabled={busy} onClick={refresh}><RefreshCw size={16} className={busy ? 'spin' : ''} />{busy ? tr("Collecte (1 à 4 min)…") : tr("Collecter maintenant")}</button>}
    </PageHead>
    {bar}

    <section className="card">
      <CardHead title={tr("Sources")} sub={tr("Plus il y a de sources, plus il y a de vidéos analysées. YouTube Shorts est gratuit et collecté automatiquement toutes les 6 heures.")} />
      <Source name="YouTube Shorts" desc={tr("API officielle de YouTube, gratuite (clé Google). Environ 300 à 800 Shorts Fortnite récents par collecte.")} src={src.youtube}>
        {isAdmin && <button className="btn" onClick={() => setSetup(setup === 'yt' ? null : 'yt')}>{src.youtube?.configured ? tr("Changer la clé") : tr("Connecter")}</button>}
      </Source>
      {setup === 'yt' && <div className="setup">
        <ol>
          <li>{tr("Ouvrez")}{' '}<a href="https://console.cloud.google.com/apis/library/youtube.googleapis.com" target="_blank" rel="noreferrer">{tr("la page YouTube Data API v3")}</a>{' '}{tr("(connectez-vous avec un compte Google, créez un projet si demandé).")}</li>
          <li>{tr("Cliquez sur")}{' '}<b style={{ fontWeight: 500 }}>{tr("Activer")}</b>.</li>
          <li>{tr("Allez dans")}{' '}<b style={{ fontWeight: 500 }}>{tr("Identifiants → Créer des identifiants → Clé API")}</b>{tr(", puis copiez la clé.")}</li>
        </ol>
        <KeyForm kind="youtube" k="key" ph="AIza…" cfg={ycfg} />
      </div>}
      <Source name="TikTok" desc={tr("Via Apify (TikTok n’a pas d’accès public). Hashtags + recherches par mots-clés, jusqu’à 100 vidéos par recherche.")} src={src.tiktok}>
        {isAdmin && <button className="btn" onClick={() => setSetup(setup === 'tt' ? null : 'tt')}>{src.tiktok?.configured ? tr("Changer le jeton") : tr("Connecter")}</button>}
      </Source>
      {setup === 'tt' && <div className="setup">
        <ol>
          <li>{tr("Créez un compte gratuit sur")}{' '}<a href="https://apify.com" target="_blank" rel="noreferrer">apify.com</a>{' '}{tr("(5 $ de crédit offerts chaque mois).")}</li>
          <li>{tr("Settings → API & Integrations → copiez le")}{' '}<b style={{ fontWeight: 500 }}>{tr("Personal API token")}</b>.</li>
        </ol>
        <KeyForm kind="apify" k="token" ph="apify_api_…" cfg={tcfg} />
      </div>}
      {data?.configured && isAdmin && <details className="howto" style={{ marginTop: 12 }}><summary>{tr("Que rechercher ?")}</summary>
        <form style={{ display: 'grid', gap: 10, marginTop: 10 }} onSubmit={e => { e.preventDefault(); const f = e.currentTarget.elements as any; save('apify', { ...tcfg, hashtags: f.h.value, keywords: f.k.value, auto: f.a.checked }) }}>
          <label className="small">{tr("Hashtags suivis (séparés par des virgules)")}<textarea name="h" className="field" rows={2} defaultValue={data.followed.join(', ')} style={{ width: '100%', height: 'auto', padding: 8 }} /></label>
          <label className="small">{tr("Recherches par mots-clés (une par ligne ou séparées par des virgules)")}<textarea name="k" className="field" rows={3} defaultValue={data.keywords.join('\n')} style={{ width: '100%', height: 'auto', padding: 8 }} /></label>
          <label className="row small" style={{ gap: 6 }}><input name="a" type="checkbox" defaultChecked={data.auto_tiktok} />{tr("Collecter TikTok automatiquement une fois par jour (consomme du crédit Apify)")}</label>
          <div><button className="btn pri">{tr("Enregistrer")}</button></div>
        </form>
      </details>}
    </section>

    {data?.configured && (data.total === 0 ? <section className="card"><Empty text={tr("Aucune vidéo pour l’instant : cliquez sur « Collecter maintenant ».")} /></section> : <>
      <div className="tiles">
        <div className="card"><div className="lab">{tr("Vidéos analysées (30 j)")}</div><div className="num">{n(data.total)}</div></div>
        <div className="card"><div className="lab">{tr("Hashtags qui montent")}</div><div className="num">{rising.length}</div></div>
        <div className="card"><div className="lab">{tr("Maps citées avec leur code")}</div><div className="num">{data.maps.length}</div></div>
      </div>
      <div className="grid2">
        <section className="card"><CardHead title={tr("Hashtags du moment")} sub={tr("Hors hashtags génériques. « En hausse » = une grosse part de ses vues date des 3 derniers jours.")} />
          <table className="tbl"><thead><tr><th>{tr("Hashtag")}</th><th>{tr("Vues")}</th><th>{tr("Vidéos")}</th><th /></tr></thead><tbody>{data.hashtags.slice(0, 20).map((h: any) => <tr key={h.name}><td>#{h.name}</td><td>{n(h.plays)}</td><td>{h.videos}</td><td>{h.rising ? <span className="badge b-g">{tr("En hausse")}</span> : null}</td></tr>)}</tbody></table>
          {data.hashtags.length === 0 && <p className="small muted">{tr("Pas encore assez de vidéos.")}</p>}</section>
        <section className="card"><CardHead title={tr("Sons tendance (TikTok)")} sub={tr("Musiques les plus utilisées dans ces vidéos")} />
          {data.sounds.length === 0 ? <p className="small muted">{tr("Pas de son récurrent (nécessite la source TikTok).")}</p> :
            <table className="tbl"><thead><tr><th>{tr("Son")}</th><th>{tr("Vues")}</th><th>{tr("Vidéos")}</th></tr></thead><tbody>{data.sounds.slice(0, 15).map((h: any) => <tr key={h.name}><td>{h.name}</td><td>{n(h.plays)}</td><td>{h.videos}</td></tr>)}</tbody></table>}</section>
      </div>
      <section className="card"><CardHead title={tr("Maps citées dans les vidéos")} sub={tr("Codes d’îles trouvés dans les descriptions, avec leurs statistiques Fortnite")} />
        {data.maps.length === 0 ? <p className="small muted">{tr("Aucun code d’île dans les vidéos collectées.")}</p> :
          <table className="tbl"><thead><tr><th>{tr("Map")}</th><th>{tr("Vidéos")}</th><th>{tr("Vues")}</th><th /></tr></thead><tbody>{data.maps.slice(0, 20).map((m: any) => <tr key={m.code} className="rowlink" tabIndex={0} onClick={() => isl.open(m.code)} onKeyDown={e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); isl.open(m.code) } }}><td><b style={{ fontWeight: 500 }}>{m.title || tr("Île")}</b> <span className="small muted mono">{m.code}</span></td><td>{m.videos}</td><td>{n(m.plays)}</td><td className="small">{tr("Statistiques →")}</td></tr>)}</tbody></table>}
      </section>
      <section className="card"><CardHead title={tr("Vidéos qui décollent (7 jours)")} sub={tr("Classées par vues par jour depuis leur publication")}>
        <div className="row" style={{ gap: 6 }}>{[['', tr("Toutes")], ['tiktok', tr("TikTok")], ['youtube', tr("YouTube")]].map(([k, l]) => <button key={k} className={'chip' + (platform === k ? ' on' : '')} style={{ height: 30 }} onClick={() => setPlatform(k)}>{l}</button>)}</div>
      </CardHead>
        {vids.length === 0 ? <p className="small muted">{tr("Aucune vidéo récente.")}</p> :
          <div className="ttgrid">{vids.map((v: any) => <a key={v.id} className="ttcard" href={v.url} target="_blank" rel="noreferrer">
            {v.thumb && <img src={`/api/img?u=${encodeURIComponent(v.thumb)}`} alt="" loading="lazy" referrerPolicy="no-referrer" className="ttthumb" onError={e => (e.currentTarget.style.display = 'none')} />}
            <div className="row small" style={{ gap: 6 }}><span className={'badge ' + (v.platform === 'youtube' ? 'b-r' : 'b-v')}>{v.platform === 'youtube' ? tr("YouTube") : tr("TikTok")}</span><span className="muted">{v.author}{v.created ? ` · ${ago(v.created.replace('T', ' ').slice(0, 19))}` : ''}</span></div>
            <div className="tttext">{v.text || tr("(sans description)")}</div>
            <div className="row small" style={{ gap: 10 }}><b style={{ fontWeight: 500 }}>{n(v.plays)} vues</b><span className="muted">{tr("≈ {0}/jour · {1} j’aime", [n(v.per_day), n(v.likes)])}</span></div>
          </a>)}</div>}
      </section>
    </>)}
    <p className="small muted">{tr("Pour comparer avec les chiffres de jeu, ouvrez")}{' '}<button className="link small" onClick={() => nav('/analyse/tendances')}>{tr("Maps qui marchent")}</button>.</p>
    {isl.drawer}
  </main>
}
