// Le site sans les écrans de gestion (#848, décision du 30/11) : POP Forge est le seul endroit où l'on travaille. Dans un
// navigateur, un compte connecté arrive sur l'accueil « Tout se passe dans POP Forge » (#865, proposition A) ; le site ne
// garde que le compte, l'abonnement (résiliation en ligne, obligation légale), l'administration et /docs.
import { useEffect, useState, type ReactNode } from 'react'
import { Link, NavLink, Outlet, useLocation } from 'react-router-dom'
import { useApp } from '../state'
import { api } from '../api'
import { deconnecter } from '../session'
import { OuvrirForge } from '../components/OuvrirForge'
import { tr, LOCALE } from '../i18n/t'
import { ongletsAdmin } from '../adminOnglets'
import { Download, CreditCard, User, FileText, ShieldCheck, LogOut } from '../icons'
import '../espace.css'

const DISCORD = 'https://discord.gg/UVhrZKMUE'
const LogoDiscord = () => <svg width="20" height="20" viewBox="0 0 24 24" aria-hidden="true"><path fill="#5865F2" d="M20.32 4.37a19.8 19.8 0 0 0-4.89-1.52.07.07 0 0 0-.08.04c-.21.38-.44.87-.61 1.25a18.3 18.3 0 0 0-5.49 0 12.6 12.6 0 0 0-.62-1.25.08.08 0 0 0-.08-.04 19.7 19.7 0 0 0-4.88 1.52.07.07 0 0 0-.03.03C.53 9.05-.32 13.58.1 18.06a.08.08 0 0 0 .03.06 19.9 19.9 0 0 0 5.99 3.03.08.08 0 0 0 .08-.03c.46-.63.87-1.3 1.23-1.99a.08.08 0 0 0-.04-.11 13.1 13.1 0 0 1-1.87-.89.08.08 0 0 1-.01-.13l.37-.29a.07.07 0 0 1 .08-.01c3.93 1.79 8.18 1.79 12.06 0a.07.07 0 0 1 .08.01l.37.29a.08.08 0 0 1-.01.13c-.6.35-1.22.65-1.87.89a.08.08 0 0 0-.04.11c.36.7.77 1.36 1.23 1.99a.08.08 0 0 0 .08.03 19.8 19.8 0 0 0 6-3.03.08.08 0 0 0 .03-.06c.5-5.18-.84-9.67-3.55-13.66a.06.06 0 0 0-.03-.03ZM8.02 15.33c-1.18 0-2.16-1.08-2.16-2.42 0-1.33.96-2.42 2.16-2.42 1.21 0 2.18 1.1 2.16 2.42 0 1.34-.96 2.42-2.16 2.42Zm7.97 0c-1.18 0-2.15-1.08-2.15-2.42 0-1.33.95-2.42 2.15-2.42 1.21 0 2.18 1.1 2.16 2.42 0 1.34-.95 2.42-2.16 2.42Z" /></svg>
const Windows = () => <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M3 5.5l7.5-1v7H3zM11.5 4.4L21 3v8.5h-9.5zM3 12.5h7.5v7L3 18.5zM11.5 12.5H21V21l-9.5-1.3z" /></svg>

/** Date de fin d'essai lisible (« 7 décembre »). */
const finEssai = (d: string) => new Date(d.replace(' ', 'T') + 'Z').toLocaleDateString(LOCALE, { day: 'numeric', month: 'long' })

/** Barre latérale du site connecté (#867, proposition B), comme celle de POP Forge : Mon espace (POP Forge, Abonnement,
 *  Mon compte), Aide (Documentation, Discord), Équipe POP (Administration, administrateurs et modérateurs seulement),
 *  profil avec l'offre et Déconnexion en bas. */
function Barre() {
  const { me } = useApp()
  const loc = useLocation()
  const lien = ({ isActive }: { isActive: boolean }) => isActive ? 'on' : ''
  const offre = me?.trial_until ? tr("Forge Pro · essai jusqu’au {0}", [finEssai(me.trial_until)]) : me?.plan === 'pro' ? "Forge Pro" : tr("Version gratuite")
  return <aside className="side esp-side">
    <div className="brand esp-brand"><Link to="/vitrine" aria-label={tr("POP, la vitrine")}><img src="/logo.png" alt="POP" /></Link><small>Forge</small></div>
    <nav className="nav" aria-label={tr("Mon espace")}>
      <span className="navsec lbl">{tr("Mon espace")}</span>
      <NavLink to="/" end className={lien}><Download size={20} strokeWidth={1.5} /><span className="lbl">POP Forge</span></NavLink>
      <NavLink to="/abonnement" className={lien}><CreditCard size={20} strokeWidth={1.5} /><span className="lbl">{tr("Abonnement")}</span></NavLink>
      <NavLink to="/parametres" className={lien}><User size={20} strokeWidth={1.5} /><span className="lbl">{tr("Mon compte")}</span></NavLink>
      <span className="navsec lbl">{tr("Aide")}</span>
      <a href="/docs"><FileText size={20} strokeWidth={1.5} /><span className="lbl">{tr("Documentation")}</span></a>
      <a href={DISCORD} target="_blank" rel="noopener noreferrer"><LogoDiscord /><span className="lbl">Discord</span></a>
      {(me?.admin || me?.moderator) && <>
        <span className="navsec lbl">{tr("Équipe POP")}</span>
        <NavLink to="/admin" className={lien}><ShieldCheck size={20} strokeWidth={1.5} /><span className="lbl">{tr("Administration")}</span></NavLink>
        {loc.pathname.startsWith('/admin') && <div className="esp-sous" role="list" aria-label={tr("Sections de l’administration")}>
          {ongletsAdmin(!me?.admin, me?.admin_pending).map(([k, l]) => {
            const actif = (new URLSearchParams(loc.search).get('onglet') ?? (!me?.admin || me?.admin_pending ? 'waitlist' : 'overview')) === k
            return <Link key={k} role="listitem" to={`/admin?onglet=${k}`} className={actif ? 'on' : ''} aria-current={actif ? 'page' : undefined}>{l}</Link>
          })}
        </div>}
      </>}
    </nav>
    <div style={{ flex: 1 }} />
    <div className="esp-profil">
      <span className="acct-av">{(me?.user.name ?? '?').split(/\s+/).map(w => w[0]).join('').slice(0, 2).toUpperCase()}</span>
      <span className="esp-profil-txt"><b>{me?.user.name}</b><span>{offre}</span></span>
      <button className="esp-sortir" title={tr("Se déconnecter")} aria-label={tr("Se déconnecter")} onClick={async () => { await deconnecter(); location.href = '/' }}><LogOut size={17} /></button>
    </div>
  </aside>
}

/** Cadre du site connecté (compte, abonnement, administration) : barre latérale et grand panneau, sans les écrans de gestion. */
export function CadreSite({ children }: { children?: ReactNode }) {
  const app = useApp()
  return <div className={'app esp-app' + (app.dark ? ' dark' : '')}>
    <Barre />
    <div className="main">
      <div className="scroll" id="contenu" tabIndex={-1}>{children ?? <Outlet />}</div>
    </div>
  </div>
}

/** Adresse d'une map dans un écran de gestion (/map/12/taches…) : pour proposer « Ouvrir dans Forge » dessus. */
const mapDe = (chemin: string) => Number(chemin.match(/^\/(?:forge\/)?map\/(\d+)/)?.[1]) || null

/** Accueil du site connecté (#80, #848, #865) : télécharger POP Forge, l'offre, le compte et l'aide. */
export function TelechargerForge() {
  const { me } = useApp()
  const loc = useLocation()
  // Écran de gestion ouvert dans le navigateur (lien d'un e-mail, ancien favori) : renvoyé ici, on le dit.
  const depuis: string | null = (loc.state as { depuis?: string } | null)?.depuis ?? null
  const map = depuis ? mapDe(depuis) : null
  const [info, setInfo] = useState<any>(null)
  const [refus, setRefus] = useState('')
  useEffect(() => { api.get('/api/forge/download').then(setInfo).catch((e: any) => setRefus(e.message)) }, [])
  const essai = me?.trial_until ? finEssai(me.trial_until) : null
  const offre = essai ? tr("Forge Pro · essai jusqu’au {0}", [essai]) : me?.plan === 'pro' ? "Forge Pro" : tr("Version gratuite")
  const etapes = [
    [tr("Installe"), tr("Lance l’installateur sur le PC où UEFN est installé.")],
    [tr("Connecte-toi"), tr("Avec ton compte POP, le même qu’ici.")],
    [tr("Relie tes maps"), tr("Accueil → « Créer les maps et relier » : une map par projet UEFN.")],
  ]
  const contenu = <main className="content esp">
    <span className="esp-fil">{tr("Mon espace")} / POP Forge</span>
    {depuis && <div className="warn esp-alerte" role="status">
      <span style={{ flex: 1 }}>{tr("Cette page s’ouvre dans POP Forge : les maps, tâches, pages, l’équipe et tous les écrans de travail sont dans l’application. Ouvrez ce lien dans POP Forge, ou installez-le ci-dessous.")}</span>
      {map && <OuvrirForge mapId={map} />}
    </div>}
    <section className="esp-dl">
      <i className="esp-trainee" aria-hidden />
      <span className="esp-icone" aria-hidden><img src="/logo.png" alt="" /><small>Forge</small></span>
      <div className="esp-dl-txt">
        <p className="esp-bonjour">{tr("Bonjour {0}", [me?.user.name ?? ''])} · {offre}</p>
        <h1>{tr("POP Forge pour Windows")}</h1>
        <p>{refus || (!info ? tr("Chargement…") : !info.available ? tr("Aucune version publiée pour l’instant : revenez bientôt.")
          : tr("Version {0} · {1} Mo · Windows 10 et 11, 64 bits · mise à jour automatique", [info.version ?? '', Math.max(1, Math.round(info.size / 1e6))]))}</p>
      </div>
      {info?.available && <a className="esp-btn" href={info.url} download><Windows />{tr("Télécharger")}</a>}
    </section>
    <p className="esp-intro">{tr("Tout se passe dans POP Forge : maps, tâches, pages, tableau blanc, planning, équipe, lancement et tes IA. Ici, tu gères seulement ton compte et ton abonnement.")}</p>

    <h2 className="esp-h2">{tr("Bien démarrer")}</h2>
    <section className="esp-grille trois">
      {etapes.map(([t, d], i) => <div key={t} className="esp-carte"><span className="esp-rond">{i + 1}</span><b>{t}</b><span>{d}</span></div>)}
    </section>
    <section className="esp-grille deux">
      <div className="esp-carte">
        <b>{tr("Configuration requise")}</b>
        <ul>
          <li>{tr("Windows 10 ou 11, 64 bits.")}</li>
          <li>{tr("Unreal Editor for Fortnite (UEFN) installé, avec son serveur MCP pour piloter le projet.")}</li>
          <li>{tr("Un compte POP : gratuit pour une map, Forge Pro pour des maps illimitées.")}</li>
        </ul>
      </div>
      <div className="esp-carte doux">
        <b>{tr("Windows affiche « Windows a protégé votre ordinateur » ?")}</b>
        <span>{tr("Pendant la bêta, l’installateur n’est pas encore signé : Windows SmartScreen le signale comme une application inconnue. C’est normal.")}</span>
        <ol>
          <li>{tr("Cliquez sur « Informations complémentaires ».")}</li>
          <li>{tr("Vérifiez que l’éditeur indiqué est « POP » ou « Éditeur inconnu » et que le fichier s’appelle pop-forge-setup.exe.")}</li>
          <li>{tr("Cliquez sur « Exécuter quand même », puis suivez l’installation.")}</li>
          <li>{tr("Au premier lancement, entrez l’adresse de POP : pop-uefn.com, puis connectez-vous.")}</li>
        </ol>
      </div>
    </section>
    <p className="small muted esp-note">{tr("POP Forge remplace UEFN Link (pop-link.exe) : fermez l’ancien relais avant de lancer Forge, vos projets déjà reliés sont repris.")}</p>
  </main>
  return <CadreSite>{contenu}</CadreSite>
}
