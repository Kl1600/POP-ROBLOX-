// Écrans de gestion du site (#846) : les mêmes routes sous la barre du site (main.tsx) et dans POP Forge (/forge/…).
import { Navigate, Route } from 'react-router-dom'
import Overview from './pages/Overview'
import { MapScope, StudioScope, Legacy } from './components/Scopes'
import Pages from './pages/Pages'
import Board from './pages/Board'
import Plan from './pages/Plan'
import Tasks from './pages/Tasks'
import Launch from './pages/Launch'
import Money from './pages/Money'
import Team from './pages/Team'
import Help from './pages/Help'
import Nouveautes from './pages/Nouveautes'
import Settings from './pages/Settings'
import { Market, Trending, Launches } from './pages/Analysis'
import Ideas from './pages/Ideas'
import MapsToMake from './pages/MapsToMake'
import { AnalyseGate, AnalyseVideos, StudioMarket } from './components/Access'
import { tr } from './i18n/t'

export const siteRoutes = () => <>
  <Route path="map/:mid" element={<MapScope />}>
    <Route index element={<Overview />} />
    <Route path="pages" element={<Pages />} />
    <Route path="pages/:pid" element={<Pages />} />
    {/* Le Plan 2D est dans POP Forge (#430). */}
    <Route path="plan2d" element={<Navigate to=".." replace />} />
    <Route path="tableau" element={<Board />} />
    <Route path="tableau/:bid" element={<Board />} />
    <Route path="planifier" element={<Plan />} />
    <Route path="taches" element={<Tasks />} />
    <Route path="organiseur" element={<Navigate to="/parametres?onglet=uefn" replace />} />
    <Route path="ia" element={<Navigate to="/parametres?onglet=ia" replace />} />
    <Route path="lancer" element={<Launch />} />
    <Route path="remunerer" element={<Money />} />
    <Route path="*" element={<Overview />} />
  </Route>
  <Route path="studio/:sid" element={<StudioScope />}>
    <Route index element={<Team tab="members" />} />
    <Route path="equipe" element={<Team tab="members" />} />
    <Route path="integrations" element={<Team tab="integ" />} />
    <Route path="maps" element={<Team tab="maps" />} />
    <Route path="parametres" element={<Team tab="settings" />} />
    <Route path="marche" element={<StudioMarket />} />
    <Route path="tendances" element={<Navigate to="../marche?v=videos" replace />} />
  </Route>
  <Route path="aide" element={<Help />} />
  <Route path="nouveautes" element={<Nouveautes />} />
  <Route path="parametres" element={<Settings />} />
  <Route path="analyse/a-faire" element={<AnalyseGate title={tr("Maps à faire")}><MapsToMake /></AnalyseGate>} />
  <Route path="analyse/idees" element={<AnalyseGate title={tr("Idées de maps")}><Ideas /></AnalyseGate>} />
  <Route path="analyse/marche" element={<AnalyseGate title={tr("Analyse du marché")}><Market /></AnalyseGate>} />
  <Route path="analyse/tendances" element={<AnalyseGate title={tr("Maps qui marchent")}><Trending /></AnalyseGate>} />
  <Route path="analyse/lancements" element={<AnalyseGate title={tr("Meilleurs démarrages")}><Launches /></AnalyseGate>} />
  <Route path="analyse/videos" element={<AnalyseVideos />} />
  {['pages', 'pages/:pid', 'tableau', 'tableau/:bid', 'planifier', 'taches', 'organiseur', 'ia', 'lancer', 'remunerer', 'equipe', 'analyse/tiktok'].map(p => <Route key={p} path={p} element={<Legacy />} />)}
</>
