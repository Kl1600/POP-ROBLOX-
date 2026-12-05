// Nouveautés de POP Roblox : seulement des changements livrés, du plus récent au plus ancien.
// Pour un changement visible par les utilisateurs, ajoutez une entrée en tête (date du jour de la fusion).
import { tr } from './i18n/t'

export type Nouveaute = { date: string; tag: 'nouveau' | 'ameliore' | 'corrige'; titre: string; texte: string; lien?: string }

export const NOUVEAUTES = (): Nouveaute[] => [
  { date: '2026-12-05', tag: 'nouveau', titre: tr("POP Roblox, première version"), texte: tr("Copie de POP Roblox qui tourne entièrement sur votre PC : un compte local, sans abonnement ni site. Tâches, planning, pages et tableau blanc marchent ; la connexion à Roblox Studio arrive à l’étape suivante.") },
]

/** Date de la nouveauté la plus récente (pour le point « non vu »). */
export const DERNIERE = () => NOUVEAUTES()[0]?.date ?? ''
