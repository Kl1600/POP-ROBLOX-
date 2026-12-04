import React, { Suspense, lazy } from 'react'
import ReactDOM from 'react-dom/client'
import { BrowserRouter, Route, Routes, useParams, Navigate, useLocation } from 'react-router-dom'
import Legal, { isLegalPath } from './pages/Legal'
// Polices servies par POP (pas par Google) : aucune adresse IP de visiteur n'est envoyée à un tiers.
import '@fontsource/plus-jakarta-sans/400.css'
import '@fontsource/plus-jakarta-sans/500.css'
import '@fontsource/plus-jakarta-sans/600.css'
import '@fontsource/plus-jakarta-sans/700.css'
import '@fontsource/geist-mono/400.css'
import '@fontsource/geist-mono/500.css'
import './styles.css'
import { AppProvider, useApp } from './state'
import Settings, { Abonnement } from './pages/Settings'
import { CadreSite, TelechargerForge } from './pages/EspaceSite'
import { estForge } from './session'
import { Login, Signup, Onboarding, InviteAccept, PublicPage, ResetPassword, VerifyEmail, Activate, FirstPassword } from './pages/Auth'
import { Paywall } from './components/Billing'
import { UnsubscribePage } from './components/Waitlist'
import { tr } from './i18n/t'
const Landing = lazy(() => import('./pages/Landing'))
const Docs = lazy(() => import('./pages/Docs'))
const Admin = lazy(() => import('./pages/Admin'))
const Authorize = lazy(() => import('./pages/Authorize'))
const Organizer = lazy(() => import('./pages/Organizer'))
const Forge = lazy(() => import('./pages/Forge'))
const ForgeTerminal = lazy(() => import('./pages/ForgeTerminal'))
/** /admin (#981) : sans droits d'administration ou de modération, retour à l'accueil, sans charger la page admin. */
function RouteAdmin() {
  const { me } = useApp()
  if (!me?.admin && !me?.moderator) return <Navigate to="/" replace />
  return L(Admin)
}
const L = (C: any) => <Suspense fallback={<main className="content"><p className="muted" style={{ padding: 28 }}>{tr("Chargement…")}</p></main>}><C /></Suspense>

function Gate() {
  const { me, loading } = useApp()
  const loc = useLocation()
  // Pages légales : lisibles avec ou sans compte, sans passer par l'application.
  if (isLegalPath(loc.pathname)) return <Legal />
  // Désinscription des nouveautés (#885) : lien d'un e-mail, ouvert avec ou sans compte.
  if (loc.pathname === '/desabonnement') return <UnsubscribePage />
  // Documentation (#784) : publique, avec ou sans compte, hors de l'application.
  if (loc.pathname === '/docs' || loc.pathname.startsWith('/docs/')) return <Suspense fallback={<div className="auth" />}><Routes>
    <Route path="/docs" element={<Docs />} /><Route path="/docs/:lang" element={<Docs />} /><Route path="/docs/:lang/:slug" element={<Docs />} />
  </Routes></Suspense>
  if (loading) return <div className="auth" />
  if (!me) return <Routes>
    <Route path="/" element={<Suspense fallback={<div className="auth" />}><Landing /></Suspense>} />
    <Route path="/inscription" element={<Signup />} />
    <Route path="*" element={<Login />} />
  </Routes>
  // Connexion OAuth d'une IA (#285) : la page « Autoriser » passe avant tout le reste de l'application.
  if (loc.pathname === '/autoriser' && !me.must_change_password) return <Suspense fallback={<div className="auth" />}><Authorize /></Suspense>
  if (me.must_change_password) return <FirstPassword />
  if (me.billing_state === 'expired') return <Paywall />
  // Connecté depuis la page de connexion : on part sur l'accueil (l'adresse ne reste pas « /connexion »).
  if (['/connexion', '/inscription'].includes(loc.pathname)) return <Navigate to="/" replace />
  // Dans POP Forge (#846), tout passe par Forge : les écrans de gestion du site s'y ouvrent, sous /forge/… (le garde de
  // navigation de Forge renvoie toute autre adresse au navigateur ; Forge remet /forge devant une adresse du site).
  if (estForge()) {
    if (me.studios.length === 0) return <Onboarding />
    return loc.pathname === '/forge/terminal' ? L(ForgeTerminal) : L(Forge)
  }
  // Dans un navigateur (#848, décision du 30/11) : POP Forge est le seul endroit où l'on travaille. Le site garde la
  // vitrine, le compte et l'abonnement (résiliation en ligne), l'administration, /docs (plus haut) et le
  // téléchargement de Forge, qui est l'accueil ; tout écran de gestion y renvoie, avec « Ouvrez ce lien dans POP Forge ».
  return (
    <Routes>
      {/* La vitrine reste visible quand on est connecté (#777). */}
      <Route path="vitrine" element={<Suspense fallback={<div className="auth" />}><Landing /></Suspense>} />
      <Route index element={<TelechargerForge />} />
      <Route path="forge" element={<TelechargerForge />} />
      <Route element={<CadreSite />}>
        <Route path="parametres" element={<Settings />} />
        <Route path="abonnement" element={<Abonnement />} />
        <Route path="admin" element={<RouteAdmin />} />
      </Route>
      {/* Aide et support (#848) : la documentation publique la remplace dans le navigateur. */}
      <Route path="aide" element={<Navigate to="/docs" replace />} />
      <Route path="*" element={<VersForge />} />
    </Routes>
  )
}

/** Écran de gestion ouvert dans un navigateur (lien d'e-mail, de notification, ancien favori) : page de téléchargement. */
function VersForge() {
  const loc = useLocation()
  return <Navigate to="/" replace state={{ depuis: loc.pathname + loc.search }} />
}

function InviteRoute() {
  const { token } = useParams()
  return <InviteAccept token={token!} />
}
function ResetRoute() {
  const { token } = useParams()
  return <ResetPassword token={token!} />
}
function VerifyRoute() {
  const { token } = useParams()
  return <VerifyEmail token={token!} />
}
function LinkRoute() {
  const { token } = useParams()
  return <PublicPage token={token!} />
}

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <BrowserRouter>
      <AppProvider>
        <Routes>
          <Route path="/invitation/:token" element={<InviteRoute />} />
          <Route path="/lien/:token" element={<LinkRoute />} />
          <Route path="/reinitialiser/:token" element={<ResetRoute />} />
          <Route path="/verifier-email/:token" element={<VerifyRoute />} />
          <Route path="/activer" element={<Activate />} />
          <Route path="/*" element={<Gate />} />
        </Routes>
      </AppProvider>
    </BrowserRouter>
  </React.StrictMode>,
)
