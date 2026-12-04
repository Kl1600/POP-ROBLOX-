// Documentation publique façon GitBook (#784) : menu à gauche, page au centre, « Sur cette page » à droite.
// Le contenu est en Markdown dans web/public/doc/{fr,en}/*.md (sommaire : doc/sommaire.json) : les IA le lisent
// tel quel (voir aussi /llms.txt). Lisible avec ou sans compte.
import { useEffect, useMemo, useRef, useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { marked } from 'marked'
import { ArrowLeft, ArrowRight, Copy, FileText, Menu, Search, X } from '../icons'
import { useApp } from '../state'
import '../docs.css'

type Lang = 'fr' | 'en'
type Page = { slug: string; titre: Record<Lang, string> }
type Section = { titre: Record<Lang, string>; pages: Page[] }

const cache: Record<string, string> = {}
async function texte(lang: Lang, slug: string) {
  const k = `${lang}/${slug}`
  if (cache[k] === undefined) {
    const r = await fetch(`/doc/${k}.md`)
    cache[k] = r.ok ? await r.text() : ''
  }
  return cache[k]
}
const ancre = (s: string) => s.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')
const plat = (s: string) => s.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '')
const L = (lang: Lang, fr: string, en: string) => (lang === 'en' ? en : fr)

export default function Docs() {
  const { lang: lp, slug: sp } = useParams()
  const nav = useNavigate()
  const { me } = useApp()
  const lang: Lang = lp === 'en' ? 'en' : 'fr'
  const [sommaire, setSommaire] = useState<Section[] | null>(null)
  const [md, setMd] = useState<string | null>(null)
  const [toc, setToc] = useState<{ id: string; t: string; n: number }[]>([])
  const [q, setQ] = useState('')
  const [res, setRes] = useState<{ slug: string; titre: string; extrait: string }[]>([])
  const [menu, setMenu] = useState(false)
  const art = useRef<HTMLDivElement>(null)

  useEffect(() => { fetch('/doc/sommaire.json').then(r => r.json()).then(setSommaire).catch(() => setSommaire([])) }, [])
  const pages = useMemo(() => (sommaire ?? []).flatMap(s => s.pages.map(p => ({ ...p, section: s.titre[lang] }))), [sommaire, lang])
  const slug = sp && pages.some(p => p.slug === sp) ? sp : pages[0]?.slug
  const i = pages.findIndex(p => p.slug === slug)
  const page = pages[i]

  // Adresse incomplète (/docs, /docs/fr) ou page inconnue : on remet l'adresse canonique.
  useEffect(() => { if (sommaire && slug && (sp !== slug || lp !== lang)) nav(`/docs/${lang}/${slug}`, { replace: true }) }, [sommaire, slug, sp, lp, lang, nav])
  useEffect(() => { if (!slug) return; setMd(null); texte(lang, slug).then(setMd); setMenu(false) }, [lang, slug])
  useEffect(() => { document.title = page ? `${page.titre[lang]} · ${L(lang, 'Documentation POP', 'POP Documentation')}` : 'POP' }, [page, lang])

  const html = useMemo(() => (md ? (marked.parse(md, { async: false }) as string) : ''), [md])
  // Ancres des titres et sommaire de la page, après affichage.
  useEffect(() => {
    const el = art.current
    if (!el) return
    const vus = new Set<string>()
    const t = [...el.querySelectorAll('h2, h3')].map(h => {
      let id = ancre(h.textContent ?? ''), k = 2
      while (vus.has(id)) id = `${ancre(h.textContent ?? '')}-${k++}`
      vus.add(id); h.id = id
      return { id, t: h.textContent ?? '', n: h.tagName === 'H2' ? 2 : 3 }
    })
    setToc(t)
    el.scrollTo?.(0, 0); document.querySelector('.docs')?.scrollTo(0, 0)
    if (location.hash) document.getElementById(decodeURIComponent(location.hash.slice(1)))?.scrollIntoView()
  }, [html])

  // Recherche plein texte : on charge toutes les pages de la langue au premier mot tapé.
  useEffect(() => {
    const m = plat(q.trim())
    if (m.length < 2) { setRes([]); return }
    let fini = false
    Promise.all(pages.map(async p => ({ p, t: await texte(lang, p.slug) }))).then(all => {
      if (fini) return
      setRes(all.flatMap(({ p, t }) => {
        const titre = p.titre[lang], k = plat(t).indexOf(m)
        if (!plat(titre).includes(m) && k < 0) return []
        const brut = t.replace(/[#*`>|_[\]()-]/g, ' ').replace(/\s+/g, ' ')
        const j = Math.max(0, plat(brut).indexOf(m) - 50)
        return [{ slug: p.slug, titre, extrait: (j > 0 ? '…' : '') + brut.slice(j, j + 140) + '…' }]
      }).slice(0, 12))
    })
    return () => { fini = true }
  }, [q, pages, lang])

  // Liens internes du Markdown (/docs/…) : navigation sans recharger la page.
  const clic = (e: React.MouseEvent) => {
    const a = (e.target as HTMLElement).closest('a')
    const href = a?.getAttribute('href')
    if (a && href?.startsWith('/docs/')) { e.preventDefault(); nav(href) }
  }
  const copier = async () => { try { await navigator.clipboard.writeText(md ?? ''); setCopie(true); setTimeout(() => setCopie(false), 1500) } catch { /* presse-papiers refusé */ } }
  const [copie, setCopie] = useState(false)
  const autre: Lang = lang === 'fr' ? 'en' : 'fr'

  return <div className="docs" lang={lang}>
    <header className="docs-top">
      <button className="docs-burger" aria-label={L(lang, 'Menu', 'Menu')} onClick={() => setMenu(!menu)}>{menu ? <X size={20} /> : <Menu size={20} />}</button>
      <Link to={me ? '/vitrine' : '/'} className="docs-logo" aria-label="POP"><img src="/logo.png" alt="POP" /><span>{L(lang, 'Documentation', 'Documentation')}</span></Link>
      <label className="docs-search">
        <Search size={16} />
        <input value={q} onChange={e => setQ(e.target.value)} placeholder={L(lang, 'Rechercher dans la documentation…', 'Search the documentation…')} aria-label={L(lang, 'Rechercher', 'Search')} />
        {q && <button aria-label={L(lang, 'Effacer', 'Clear')} onClick={() => setQ('')}><X size={14} /></button>}
        {q.trim().length >= 2 && <div className="docs-res" role="listbox">
          {res.length ? res.map(r => <Link key={r.slug} to={`/docs/${lang}/${r.slug}`} onClick={() => setQ('')}><b>{r.titre}</b><span>{r.extrait}</span></Link>)
            : <p>{L(lang, 'Aucun résultat.', 'No results.')}</p>}
        </div>}
      </label>
      <div className="docs-acts">
        <Link className="docs-lang" to={`/docs/${autre}/${slug ?? ''}`} aria-label={L(lang, 'Read in English', 'Lire en français')}>{autre.toUpperCase()}</Link>
        <Link className="docs-btn" to={me ? '/' : '/connexion'}>{me ? L(lang, 'Ouvrir POP', 'Open POP') : L(lang, 'Se connecter', 'Sign in')}</Link>
      </div>
    </header>
    <div className="docs-body">
      <nav className={'docs-nav' + (menu ? ' open' : '')} aria-label={L(lang, 'Sommaire', 'Contents')}>
        {(sommaire ?? []).map(s => <div key={s.titre.fr} className="docs-sec">
          <div className="docs-sec-t">{s.titre[lang]}</div>
          <div className="docs-sec-pages">{s.pages.map(p => <Link key={p.slug} to={`/docs/${lang}/${p.slug}`} className={p.slug === slug ? 'on' : ''} aria-current={p.slug === slug ? 'page' : undefined}>{p.titre[lang]}</Link>)}</div>
        </div>)}
      </nav>
      <main className="docs-main">
        {page && <div className="docs-crumb">{page.section}</div>}
        <article className="docs-art" ref={art} onClick={clic} dangerouslySetInnerHTML={{ __html: md === null ? '' : html || `<p>${L(lang, 'Page introuvable.', 'Page not found.')}</p>` }} />
        {page && <div className="docs-outils">
          <a href={`/doc/${lang}/${slug}.md`} target="_blank" rel="noopener"><FileText size={14} />{L(lang, 'Voir le Markdown', 'View Markdown')}</a>
          <button onClick={copier}><Copy size={14} />{copie ? L(lang, 'Copié', 'Copied') : L(lang, 'Copier pour une IA', 'Copy for an AI')}</button>
        </div>}
        <div className="docs-suite">
          {i > 0 ? <Link to={`/docs/${lang}/${pages[i - 1].slug}`}><span><ArrowLeft size={14} />{L(lang, 'Précédent', 'Previous')}</span><b>{pages[i - 1].titre[lang]}</b></Link> : <span />}
          {i >= 0 && i < pages.length - 1 && <Link className="next" to={`/docs/${lang}/${pages[i + 1].slug}`}><span>{L(lang, 'Suivant', 'Next')}<ArrowRight size={14} /></span><b>{pages[i + 1].titre[lang]}</b></Link>}
        </div>
      </main>
      <aside className="docs-toc" aria-label={L(lang, 'Sur cette page', 'On this page')}>
        {toc.length > 1 && <><div className="docs-sec-t">{L(lang, 'Sur cette page', 'On this page')}</div>
          {toc.map(t => <a key={t.id} href={`#${t.id}`} className={'n' + t.n} onClick={e => { e.preventDefault(); document.getElementById(t.id)?.scrollIntoView({ behavior: 'smooth', block: 'start' }); history.replaceState(null, '', `#${t.id}`) }}>{t.t}</a>)}</>}
      </aside>
    </div>
    {menu && <div className="docs-scrim" onClick={() => setMenu(false)} aria-hidden="true" />}
  </div>
}
