// Écrans de l'application, ouverts dans la fenêtre de POP Roblox sous /forge/….
import { Navigate, Route } from 'react-router-dom'
import Overview from './pages/Overview'
import { MapScope, StudioScope, Legacy } from './components/Scopes'
import Pages from './pages/Pages'
import Board from './pages/Board'
import Plan from './pages/Plan'
import Tasks from './pages/Tasks'
import Launch from './pages/Launch'
import Team from './pages/Team'
import Help from './pages/Help'
import Nouveautes from './pages/Nouveautes'
import Settings from './pages/Settings'

export const siteRoutes = () => <>
  <Route path="map/:mid" element={<MapScope />}>
    <Route index element={<Overview />} />
    <Route path="pages" element={<Pages />} />
    <Route path="pages/:pid" element={<Pages />} />
    {/* Le Plan 2D est dans POP Roblox (#430). */}
    <Route path="plan2d" element={<Navigate to=".." replace />} />
    <Route path="tableau" element={<Board />} />
    <Route path="tableau/:bid" element={<Board />} />
    <Route path="planifier" element={<Plan />} />
    <Route path="taches" element={<Tasks />} />
    <Route path="organiseur" element={<Navigate to="/parametres?onglet=uefn" replace />} />
    <Route path="ia" element={<Navigate to="/parametres?onglet=ia" replace />} />
    <Route path="lancer" element={<Launch />} />
    <Route path="remunerer" element={<Navigate to=".." replace />} />
    <Route path="*" element={<Overview />} />
  </Route>
  <Route path="studio/:sid" element={<StudioScope />}>
    <Route index element={<Team tab="members" />} />
    <Route path="equipe" element={<Team tab="members" />} />
    <Route path="integrations" element={<Team tab="integ" />} />
    <Route path="maps" element={<Team tab="maps" />} />
    <Route path="parametres" element={<Team tab="settings" />} />
  </Route>
  <Route path="aide" element={<Help />} />
  <Route path="nouveautes" element={<Nouveautes />} />
  <Route path="parametres" element={<Settings />} />
  {['pages', 'pages/:pid', 'tableau', 'tableau/:bid', 'planifier', 'taches', 'organiseur', 'ia', 'lancer', 'remunerer', 'equipe'].map(p => <Route key={p} path={p} element={<Legacy />} />)}
</>
