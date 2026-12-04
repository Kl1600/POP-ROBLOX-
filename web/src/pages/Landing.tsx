// Site vitrine de POP Forge (#861, version E validée le 30/11, inspirée de Raycast) : barre flottante, traînées
// orange, vraies captures de POP Forge (web/public/vitrine, en français ou en anglais), textes dans src/i18n (bloc v).
import { LEGAL_PAGES } from './Legal'
import { tr } from '../i18n/t'
import { useEffect, useRef, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { useApp } from '../state'
import { Check, ChevronDown, Minus, LayoutGrid, ListChecks, FileText, PenTool, Users, Link2, Bot, LineChart, Flame, Rocket, Coins, ArrowRight, MessagesSquare, Monitor, Sparkles, MapPin, Code, Play, Image, Type, Box, ShieldCheck, Library, Undo2, Lightbulb, TrendingUp, Activity, Network, Bell } from '../icons'
import type { Dict } from '../i18n'
import '../landing.css'
import { WaitlistModal } from '../components/Waitlist'
import LangPicker from '../components/LangPicker'
import { useI18n, resetHtmlLang } from '../i18n'
import { NOUVEAUTES } from '../nouveautes'

// Tarifs : à ajuster ici. Les textes viennent du dictionnaire de langue ; ici seulement les prix et les cases du tableau.
// Offre du 30/11 (#892, #918) : la version gratuite (une map) et un seul abonnement, Forge Pro.
const PLANS = [
  { id: 'gratuit', price: '0 €' },
  { id: 'pro', price: '24,99 €', best: true },
]
// U = illimité, S = bientôt ; [] = titre de groupe. Même ordre que pricing.rows.
const ROWS: (string | boolean)[][] = [
  [], [true, true], [true, true], [true, true], ['1', 'U'], ['U', 'U'],
  [], [true, true], [true, true], ['U', 'U'], [true, true],
  [], [false, true], [false, true], [true, true], [true, true], [true, true],
]
// Ligne « Organiseur d'acteurs » du comparatif, retirée avec l'Organiseur (#371).
const ORGANISEUR_ROW = 8
// Écrans de POP Forge montrés par les onglets « Tout pour ta map », dans l'ordre de v.tabs.
const ECRANS = ['taches', 'plan', 'tableau', 'lancer', 'gains']

// Lien « Documentation » de la barre (#784) : le mot dans chaque langue ; la doc est en français ou en anglais.
const DOCS: Record<string, string> = { fr: 'Documentation', en: 'Documentation', es: 'Documentación', de: 'Dokumentation', it: 'Documentazione',
  nl: 'Documentatie', pt: 'Documentação', ptpt: 'Documentação', 'pt-pt': 'Documentação', pl: 'Dokumentacja', cs: 'Dokumentace', hu: 'Dokumentáció',
  ro: 'Documentație', ru: 'Документация', tr: 'Dokümantasyon', ar: 'التوثيق', th: 'เอกสาร' }

// Fonctionnalités (#863) : textes dans t.menu.items, même ordre. `tab` = onglet de la section Fonctionnalités à ouvrir,
// `to` = section visée. L'Organiseur (4, retiré le 22/11) et « POP Forge » (7, c'est le produit) ne sont plus listés.
type Fonction = { icon: typeof ListChecks; tab?: number; to?: string }
const FONCTIONS: (Fonction | null)[] = [
  { icon: ListChecks, tab: 0 }, { icon: FileText, to: 'toutes' }, { icon: PenTool, tab: 2 }, { icon: Users, to: 'toutes' },
  null, { icon: Link2, to: 'ia' }, { icon: Bot, to: 'ia' }, null,
  { icon: LineChart, to: 'toutes' }, { icon: Flame, to: 'toutes' }, { icon: Rocket, tab: 3 }, { icon: Coins, tab: 4 },
]
// Les autres fonctionnalités (#922) : seulement dans la grille « Toutes les fonctionnalités », pour garder le menu court.
const PLUS_IC = [Sparkles, Bot, MapPin, Code, Play, Image, Type, Box, ShieldCheck, Library, Undo2, Lightbulb, TrendingUp, Activity, Network, Bell]
const listeFonctions = (t: Dict) => t.menu.items.map((it, k) => ({ it, f: FONCTIONS[k] })).filter((x): x is { it: Dict['menu']['items'][number]; f: Fonction } => !!x.f)

// Menu « Fonctionnalités » de la barre : s'ouvre au survol (et au clic, pour le tactile et le clavier).
function MenuFonctions({ t, ouvrir }: { t: Dict; ouvrir: (f: Fonction) => void }) {
  const [open, setOpen] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  const timer = useRef<number>()
  const show = () => { window.clearTimeout(timer.current); setOpen(true) }
  const hide = () => { window.clearTimeout(timer.current); timer.current = window.setTimeout(() => setOpen(false), 160) }
  useEffect(() => {
    if (!open) return
    const down = (e: MouseEvent) => { if (!box.current?.contains(e.target as Node)) setOpen(false) }
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') setOpen(false) }
    document.addEventListener('mousedown', down); document.addEventListener('keydown', key)
    return () => { document.removeEventListener('mousedown', down); document.removeEventListener('keydown', key) }
  }, [open])
  const liste = listeFonctions(t)
  return <div className="vmenu" ref={box} onMouseEnter={show} onMouseLeave={hide}>
    <button className={'vmenu-btn' + (open ? ' on' : '')} onClick={() => setOpen(true)} aria-expanded={open} aria-haspopup="true">{t.nav.features}<ChevronDown size={14} /></button>
    {open && <div className="vmega">
      <div className="vmega-grille">{liste.map(({ it, f }) => <a key={it.t} href="#fonctionnalites" className="vmega-item" onClick={e => { e.preventDefault(); setOpen(false); ouvrir(f) }}>
        <span className="vmega-ic"><f.icon size={18} strokeWidth={1.7} /></span>
        <span><b>{it.t}</b><small>{it.d}</small></span>
      </a>)}</div>
      <div className="vmega-pied">
        <span><MessagesSquare size={16} />{t.menu.bottom[0]}</span>
        <span><Monitor size={16} />{t.menu.bottom[1]}</span>
        <a href="#toutes" onClick={e => { e.preventDefault(); setOpen(false); ouvrir({ icon: ListChecks, to: 'toutes' }) }}>{t.menu.all} <ArrowRight size={14} /></a>
      </div>
    </div>}
  </div>
}

const Windows = () => <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M3 5.5l7.5-1v7H3zM11.5 4.4L21 3v8.5h-9.5zM3 12.5h7.5v7L3 18.5zM11.5 12.5H21V21l-9.5-1.3z" /></svg>
const Trainees = ({ fin }: { fin?: boolean }) => <div className={'vstreaks' + (fin ? ' fin' : '')} aria-hidden><i /><i /><i /><i /></div>
// Le logo de POP Forge, comme dans la barre latérale du logiciel : le logo POP et « FORGE » dessous.
const LogoForge = () => <span className="vlogo"><img src="/logo.png" alt="" /><small>Forge</small></span>

export default function Landing() {
  const nav = useNavigate()
  const { me } = useApp()
  const { t, lang } = useI18n()
  const v = t.v
  const [faq, setFaq] = useState<number | null>(0)
  const [onglet, setOnglet] = useState(0)
  const [scrolled, setScrolled] = useState(false)
  const [wait, setWait] = useState(false)
  useEffect(() => { document.title = t.meta.title }, [t])
  useEffect(() => resetHtmlLang, [])
  const aller = (id: string) => document.getElementById(id)?.scrollIntoView({ behavior: 'smooth', block: 'start' })
  const go = (id: string) => (e: React.MouseEvent) => { e.preventDefault(); aller(id) }
  const ouvrir = (f: Fonction) => { if (f.tab !== undefined) { setOnglet(f.tab); aller('fonctionnalites') } else aller(f.to ?? 'fonctionnalites') }
  // Connecté (vitrine ouverte depuis le logo de l'application, #663) : les boutons d'inscription mènent au Dashboard.
  const signup = () => me ? nav('/') : setWait(true)
  const docs = `/docs/${lang.code === 'fr' ? 'fr' : 'en'}/bienvenue`
  const img = (n: string) => `/vitrine/${lang.code === 'fr' ? 'fr' : 'en'}-${n}.webp`
  const P = t.pricing
  const cell = (x: string | boolean) => x === true ? <Check size={16} className="ok" /> : x === false ? <Minus size={16} className="no" />
    : x === 'S' ? <span className="ltag soon">{P.soon}</span> : <span>{x === 'U' ? P.unlimited : x}</span>
  // Les 3 dernières nouveautés (pas les améliorations ni les corrections) : de vraies fonctionnalités à montrer.
  const nouveautes = NOUVEAUTES().filter(n => n.tag === 'nouveau').slice(0, 3)
  const jour = (d: string) => new Date(d + 'T12:00:00').toLocaleDateString(lang.html, { day: 'numeric', month: 'short' })
  const tab = v.tabs[onglet]
  const Bouton = ({ fin }: { fin?: boolean }) => <>
    <button className="vbtn" onClick={signup}><Windows />{t.nav.join}</button>
    <p className="vreq">{fin ? v.finalReq : v.req}</p>
  </>

  return <div className="lp v2" dir={lang.rtl ? 'rtl' : 'ltr'} lang={lang.html} onScroll={e => setScrolled((e.target as HTMLDivElement).scrollTop > 10)}>
    <Trainees />
    <nav className={'vnav' + (scrolled ? ' solid' : '')}>
      <a href="#top" onClick={go('top')} className="vbrand" aria-label={t.nav.home}><LogoForge /></a>
      <div className="vlinks">
        <a href="#ia" onClick={go('ia')}>{v.ia}</a>
        <MenuFonctions t={t} ouvrir={ouvrir} />
        <a href="#tarifs" onClick={go('tarifs')}>{t.nav.pricing}</a>
        <a href="#nouveautes" onClick={go('nouveautes')}>{v.news}</a>
        <a href={docs} onClick={e => { e.preventDefault(); nav(docs) }}>{DOCS[lang.code] ?? 'Documentation'}</a>
      </div>
      <div className="vacts">
        <LangPicker />
        {me ? <button className="vbtn petit" onClick={() => nav('/')}><LayoutGrid size={15} />Dashboard</button>
          : <button className="vbtn petit" onClick={() => nav('/connexion')}>{t.nav.login}</button>}
      </div>
    </nav>

    <header className="vhero" id="top">
      <h1>{v.h1a}<br />{v.h1b}</h1>
      <p className="vsub">{v.sub}</p>
      <Bouton />
    </header>

    <section className="vsec vlarge">
      <p className="vdeux centre"><b>{v.winB}</b> <span>{v.winS}</span></p>
      <figure className="vshot grand"><img src={img('taches')} alt={v.shot} width={2000} height={1222} /></figure>
    </section>

    <section className="vsec" id="ia">
      <p className="vdeux centre grand"><b>{v.iaB}</b><br /><span>{v.iaS}</span></p>
      <div className="via">
        <div className="vsteps">
          {v.steps.map((s, i) => <div key={i} className="vcard"><span className="vnum">0{i + 1}</span><b>{s.t}</b><span>{s.d}</span></div>)}
          <div className="vchips" dir="ltr">{['Claude Code', 'Cursor', 'Codex', 'Gemini CLI'].map(x => <span key={x}>{x}</span>)}</div>
        </div>
        <figure className="vagent">
          <div className="vagent-tete"><b>Agent · Claude Code</b><span className="vok">● {v.working}</span></div>
          <div className="vagent-corps">
            <span className="vbulle moi">{v.ask}</span>
            <span className="vlog" dir="ltr"><span>✓ next_task → <b>#42</b></span><span>✓ write_verse_file score_manager.verse</span><span>✓ compile_verse · 0 error</span><span>✓ lore_checkin « #42 »</span></span>
            <span className="vbulle">{v.done}</span>
            <span className="vactions"><span className="clair">{v.ok}</span><span>{v.undo}</span></span>
          </div>
        </figure>
      </div>
    </section>

    <section className="vsec vlarge" id="fonctionnalites">
      <p className="vdeux grand"><b>{v.featB}</b><br /><span>{v.featS}</span></p>
      <div className="vtabs" role="tablist" aria-label={t.nav.features}>
        {v.tabs.map((x, i) => <button key={x.label} role="tab" aria-selected={onglet === i} className={onglet === i ? 'on' : ''} onClick={() => setOnglet(i)}>{x.label}</button>)}
      </div>
      <div className="vfeat" role="tabpanel">
        <div className="vfeat-txt">
          <b>{tab.t}</b>
          <span>{tab.d}</span>
          <ul>{tab.pts.map(p => <li key={p}><Check size={16} />{p}</li>)}</ul>
        </div>
        <figure className="vshot"><img src={img(ECRANS[onglet])} alt={tab.label} width={2000} height={1222} /></figure>
      </div>
      <div className="vtoutes" id="toutes">
        <b className="vtoutes-titre">{t.menu.all}</b>
        <div className="vtoutes-grille">{listeFonctions(t).map(({ it, f }) => <button key={it.t} className="vtoute" onClick={() => ouvrir(f)}>
          <span className="vmega-ic"><f.icon size={18} strokeWidth={1.7} /></span><span><b>{it.t}</b><small>{it.d}</small></span>
        </button>)}{t.menu.more.map((it, k) => { const I = PLUS_IC[k] ?? Sparkles; return <div key={it.t} className="vtoute">
          <span className="vmega-ic"><I size={18} strokeWidth={1.7} /></span><span><b>{it.t}</b><small>{it.d}</small></span>
        </div> })}</div>
      </div>
    </section>

    <section className="vstrip">
      {v.strip.map(([b, s]) => <div key={b}><b>{b}</b> <span>{s}</span></div>)}
    </section>

    <section className="vsec" id="tarifs">
      <p className="vdeux centre grand"><b>{v.priceB}</b><br /><span>{v.priceS}</span></p>
      <div className="vplans">{PLANS.map((p, i) => { const tx = P.plans[i]; return <div key={p.id} className={'vplan' + (p.best ? ' best' : '')}>
        <div className="vplan-tete"><b>{tx.name}</b>{p.best && <span className="vtag">{tx.tag}</span>}</div>
        <div className="vprix"><b>{p.price}</b><span>{P.perMonth}</span></div>
        <span className="vjour">{P.perDay[i]}</span>
        <p>{tx.desc}</p>
        <ul>{v.pts[i].map(x => <li key={x}><Check size={15} />{x}</li>)}</ul>
        <button className={'vbtn' + (p.best ? '' : ' creux')} onClick={signup}>{t.nav.join}</button>
      </div> })}</div>
      <details className="vcompare">
        <summary>{v.compare}<ChevronDown size={16} /></summary>
        <div className="ltable"><table>
          <thead><tr><th>{P.compare}</th>{P.plans.map(p => <th key={p.name}>{p.name}</th>)}</tr></thead>
          <tbody>{ROWS.map((vals, r) => r === ORGANISEUR_ROW ? null : vals.length === 0 ? <tr key={r} className="grp"><td colSpan={3}>{P.rows[r]}</td></tr> :
            <tr key={r}><td>{P.rows[r]}{P.hints[r] && <small className="lhint">{P.hints[r]}</small>}</td>{vals.map((x, i) => <td key={i}>{cell(x)}</td>)}</tr>)}</tbody>
        </table></div>
      </details>
    </section>

    <section className="vsec" id="nouveautes">
      <p className="vdeux grand"><b>{v.newsB}</b><br /><span>{v.newsS}</span></p>
      <div className="vnews">{nouveautes.map(n => <div key={n.titre} className="vcard">
        <span className="vdate">{jour(n.date)}</span><b>{n.titre}</b><span>{n.texte}</span>
      </div>)}</div>
    </section>

    <section className="vsec vfaq" id="faq">
      <p className="vdeux centre grand"><b>{v.faqB}</b></p>
      {t.faq.items.map(([q, a], i) => <div key={i} className={'vq' + (faq === i ? ' open' : '')}>
        <button onClick={() => setFaq(faq === i ? null : i)} aria-expanded={faq === i}>{q}<ChevronDown size={18} /></button>
        {faq === i && <p>{a}</p>}
      </div>)}
    </section>

    <section className="vfinal">
      <Trainees fin />
      <h2>{v.finalB}</h2>
      <p>{v.finalS}</p>
      <Bouton fin />
    </section>

    {wait && <WaitlistModal onClose={() => setWait(false)} />}
    <footer className="vfoot">
      <div className="vfoot-in">
        <div className="vfoot-marque"><LogoForge /><p>{t.foot.made}</p></div>
        <div className="vfcols">
          <div><b>{t.foot.product}</b><a href="#fonctionnalites" onClick={go('fonctionnalites')}>{t.nav.features}</a><a href="#tarifs" onClick={go('tarifs')}>{t.nav.pricing}</a><a href="#nouveautes" onClick={go('nouveautes')}>{v.news}</a></div>
          <div><b>{t.foot.help}</b><a href={docs} onClick={e => { e.preventDefault(); nav(docs) }}>{DOCS[lang.code] ?? 'Documentation'}</a><a href="#faq" onClick={go('faq')}>{t.nav.faq}</a><a href="https://discord.gg/UVhrZKMUE" target="_blank" rel="noreferrer">Discord</a></div>
          <div><b>{t.foot.legalTitle}</b>{LEGAL_PAGES.map(([p, l]) => <a key={p} href={p} onClick={e => { e.preventDefault(); nav(p) }}>{tr(l)}</a>)}</div>
          <div><b>{t.foot.account}</b><a href="/connexion" onClick={e => { e.preventDefault(); nav('/connexion') }}>{t.nav.login}</a><a href="#beta" onClick={e => { e.preventDefault(); signup() }}>{t.nav.join}</a></div>
        </div>
      </div>
      <p className="vlegal">© {new Date().getFullYear()} POP · {t.foot.legal}</p>
    </footer>
  </div>
}
