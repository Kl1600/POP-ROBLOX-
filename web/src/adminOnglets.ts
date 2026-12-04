// Sections de l'administration (#988) : partagées par la barre latérale (sous-onglets) et la page Administration,
// sans charger le code de la page admin dans la barre.
import { tr } from './i18n/t'

export type Onglet = 'overview' | 'waitlist' | 'create' | 'users' | 'ia' | 'audit' | 'journal' | 'announce' | 'promos' | 'miniatures'

/** Les sections visibles : un modérateur ne voit que la liste d'attente et les utilisateurs (#65). */
export const ongletsAdmin = (moderateur: boolean, attente?: number): [Onglet, string][] =>
  ([['overview', tr("Vue générale")], ['waitlist', tr("Liste d’attente{0}", [attente ? ` (${attente})` : ''])], ['create', tr("Créer un compte")], ['users', tr("Utilisateurs")], ['ia', tr("Apprentissage de l’IA")], ['audit', tr("Sécurité")], ['journal', tr("Journal")], ['announce', tr("Annonce")], ['promos', tr("Codes promo")], ['miniatures', tr("Bibliothèque miniature")]] as [Onglet, string][])
    .filter(([k]) => !moderateur || k === 'waitlist' || k === 'users')
