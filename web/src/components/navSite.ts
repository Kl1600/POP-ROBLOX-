// Écrans de l'application ouverts dans la fenêtre de POP Roblox, rangés par catégorie de la barre latérale.
import { Wrench, Users } from '../icons'
import { type Studio } from '../state'
import { tr } from '../i18n/t'
// Onglets de la barre latérale : icônes choisies par l'humain (#508 de POP Roblox).
import { CalendarDays as LCalendar, LayoutDashboard as LDashboard, KanbanSquare as LKanban, Rocket as LRocket } from 'lucide-react'

type Item = [string, string, any]
const studioHome = (st: Studio) => `/studio/${st.id}/${st.personal ? 'maps' : 'equipe'}`

/** Pages et Tableau blanc masqués pour le moment (décision de Kl1600, 05/12).
 * En tête (sans titre), Organiser, Publier et Studio ; l'application y ajoute ses propres écrans (Construire).
 * Clé, titre, onglets. */
export function navSite(app: { map: { id: number } | null; studio: Studio | null }): [string, string, Item[]][] {
  const st = app.studio
  const mid = app.map?.id
  const m = (fin: string, label: string, Icon: any): Item => [`/map/${mid}${fin}`, label, Icon]
  const studio: Item[] = st ? [[studioHome(st), st.personal ? tr("Mes outils") : st.name, st.personal ? Wrench : Users]] : []
  return [
    ['', '', mid ? [m('', tr("Dashboard"), LDashboard)] : []],
    ['organiser', tr("Organiser"), mid ? [m('/taches', tr("Tâches"), LKanban), m('/planifier', tr("Planifier"), LCalendar)] : []],
    ['publier', tr("Publier"), mid ? [m('/lancer', tr("Lancer et suivre"), LRocket)] : []],
    ['studio', tr("Studio"), studio],
  ]
}
