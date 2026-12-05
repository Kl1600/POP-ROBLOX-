import React, { Suspense, lazy } from 'react'
import ReactDOM from 'react-dom/client'
import { BrowserRouter, Route, Routes, useParams } from 'react-router-dom'
// Polices servies par POP Roblox (pas par Google) : rien ne part vers un tiers.
import '@fontsource/plus-jakarta-sans/400.css'
import '@fontsource/plus-jakarta-sans/500.css'
import '@fontsource/plus-jakarta-sans/600.css'
import '@fontsource/plus-jakarta-sans/700.css'
import '@fontsource/geist-mono/400.css'
import '@fontsource/geist-mono/500.css'
import './styles.css'
import { AppProvider, useApp } from './state'
import { HorsApplication, Onboarding, PublicPage } from './pages/Auth'
import { tr } from './i18n/t'
const Authorize = lazy(() => import('./pages/Authorize'))
const Forge = lazy(() => import('./pages/Forge'))
const ForgeTerminal = lazy(() => import('./pages/ForgeTerminal'))
const L = (C: any) => <Suspense fallback={<main className="content"><p className="muted" style={{ padding: 28 }}>{tr("Chargement…")}</p></main>}><C /></Suspense>

/** POP Roblox : un seul compte, local. Sans session, l'écran qui renvoie vers l'application ; sinon l'application. */
function Gate() {
  const { me, loading } = useApp()
  if (loading) return <div className="auth" />
  if (!me) return <HorsApplication />
  // Connexion OAuth d'une IA (#285 de POP Roblox) : la page « Autoriser » passe avant tout le reste.
  if (location.pathname === '/autoriser') return <Suspense fallback={<div className="auth" />}><Authorize /></Suspense>
  if (me.studios.length === 0) return <Onboarding />
  return location.pathname === '/forge/terminal' ? L(ForgeTerminal) : L(Forge)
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
          <Route path="/lien/:token" element={<LinkRoute />} />
          <Route path="/*" element={<Gate />} />
        </Routes>
      </AppProvider>
    </BrowserRouter>
  </React.StrictMode>,
)
