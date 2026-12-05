// État du relais de POP Roblox (#586) : Forge renvoie un libellé français (`etat_relais`, forge/src/relay.rs). L'interface
// le compare par code stable, et l'affiche dans la langue de l'interface avec tx(). Les anciennes versions de Forge
// renvoient les mêmes libellés : rien à changer côté Forge.
import { tx } from './i18n/t'

export type EtatRelais = 'connecte' | 'ferme' | 'non_relie' | 'hors_ligne' | 'ailleurs' | 'erreur' | 'inconnu'

/** Code stable d'un libellé d'état renvoyé par Forge. */
export function codeEtat(libelle: string): EtatRelais {
  const l = libelle.trim()
  // « Studio … » : relais de Roblox Studio (étape 2) ; « UEFN … » : libellés d'avant, encore compris.
  if (l === 'Studio connecté' || l === 'UEFN connecté') return 'connecte'
  if (l === 'Studio fermé' || l === 'UEFN fermé') return 'ferme'
  if (l === 'Studio non relié' || l === 'UEFN non relié') return 'non_relie'
  if (l.startsWith('relais hors ligne')) return 'hors_ligne'
  if (l.startsWith('relais déjà ouvert')) return 'ailleurs'
  if (l.startsWith('relais en erreur')) return 'erreur'
  return 'inconnu'
}

/** Libellé de l'état dans la langue de l'interface. */
export const libelleEtat = (libelle: string) => tx(libelle)
