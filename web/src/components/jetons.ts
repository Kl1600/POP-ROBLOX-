// Jetons consommés par un agent en direct dans Forge (#724). À la fin de chaque tour, Claude Code envoie une ligne
// `result` avec les jetons de ce tour (`usage`) et son coût estimé, cumulé depuis le lancement du processus
// (`total_cost_usd`, vérifié le 29/11 : 0,0094 $ au 1er tour, 0,0124 $ au 2e). Le coût d'un tour est donc la différence
// avec le tour précédent, remise à zéro quand Claude redémarre (lignes `fin` et `mode` de Forge). Rien n'est estimé par POP :
// un outil qui ne donne pas ses jetons est affiché « jetons non communiqués ».
import { LANG, LOCALE, tr } from '../i18n/t'

/** Jetons d'un tour. `cacheEcrit` est lu par le modèle comme l'entrée (et facturé comme elle) ; `cacheLu` coûte
 *  beaucoup moins cher, il est montré à part pour ne pas gonfler le chiffre principal. */
export type Jetons = { entree: number; sortie: number; cacheLu: number; cacheEcrit: number; cout?: number }
/** Total d'une session : `tours` fins de tour vues, dont `sans` sans jetons communiqués. */
export type Conso = Jetons & { tours: number; sans: number }

export const CONSO_VIDE: Conso = { entree: 0, sortie: 0, cacheLu: 0, cacheEcrit: 0, tours: 0, sans: 0 }

const nb = (x: any) => typeof x === 'number' && Number.isFinite(x) && x >= 0 ? x : undefined

/** Jetons d'une ligne `result` déjà lue, ou null si l'outil ne les donne pas. */
export function jetonsDe(v: any): Jetons | null {
  const u = v?.usage
  if (!u || typeof u !== 'object') return null
  const e = nb(u.input_tokens), s = nb(u.output_tokens)
  if (e === undefined && s === undefined) return null
  return { entree: e ?? 0, sortie: s ?? 0, cacheLu: nb(u.cache_read_input_tokens) ?? 0, cacheEcrit: nb(u.cache_creation_input_tokens) ?? 0, cout: nb(v._cout_tour) }
}

/** Suivi des lignes d'un terminal : ajoute à chaque `result` le coût du tour (`_cout_tour`) et tient le total. */
export function suivreConso() {
  let cumul = 0
  return (ligne: string, total: Conso): [string, Conso] => {
    // Claude Code envoie une ligne `system` / `init` à chaque tour : le vrai redémarrage, ce sont les lignes de Forge
    // `fin` (processus arrêté, puis « Relancer ») et `mode` (mode changé : Claude est relancé).
    if (ligne.includes('"type":"fin"') || ligne.includes('"type":"mode"')) { cumul = 0; return [ligne, total] }
    if (!ligne.includes('"type":"result"')) return [ligne, total]
    let v: any
    try { v = JSON.parse(ligne) } catch { return [ligne, total] }
    if (v?.type !== 'result') return [ligne, total]
    const c = nb(v.total_cost_usd)
    if (c !== undefined) {
      // Un cumul qui baisse : Claude a redémarré sans ligne init vue (relance) ; le tour compte depuis zéro.
      v._cout_tour = c >= cumul ? c - cumul : c
      cumul = c
      ligne = JSON.stringify(v)
    }
    const j = jetonsDe(v)
    if (!j) return [ligne, { ...total, tours: total.tours + 1, sans: total.sans + 1 }]
    return [ligne, {
      entree: total.entree + j.entree, sortie: total.sortie + j.sortie, cacheLu: total.cacheLu + j.cacheLu, cacheEcrit: total.cacheEcrit + j.cacheEcrit,
      cout: j.cout !== undefined ? (total.cout ?? 0) + j.cout : total.cout, tours: total.tours + 1, sans: total.sans,
    }]
  }
}

const ESP = ' '
/** 640 · 3,1 k · 41 k · 1,2 M (séparateurs de la langue). */
export function court(n: number): string {
  const f = (x: number, d: number) => x.toLocaleString(LOCALE, { maximumFractionDigits: d })
  if (n >= 1e6) return f(n / 1e6, n >= 1e7 ? 0 : 1) + ESP + 'M'
  if (n >= 1e3) return f(n / 1e3, n >= 1e4 ? 0 : 1) + ESP + 'k'
  return f(n, 0)
}
const exact = (n: number) => n.toLocaleString(LOCALE)
const dollars = (c: number, d: number) => { const x = c.toLocaleString(LOCALE, { minimumFractionDigits: d, maximumFractionDigits: d }); return LANG === 'fr' ? x + ESP + '$' : '$' + x }
/** Coût court : « 0,12 $ », « < 0,01 $ ». */
export const coutCourt = (c: number) => c > 0 && c < 0.01 ? '<' + ESP + dollars(0.01, 2) : dollars(c, 2)

/** « 51 k entrée · 16 sortie · 34 k cache » : l'entrée compte le cache écrit, le cache lu est à part. */
export function resume(j: Jetons): string {
  const p = [tr("{0} entrée", [court(j.entree + j.cacheEcrit)]), tr("{0} sortie", [court(j.sortie)])]
  if (j.cacheLu) p.push(tr("{0} cache", [court(j.cacheLu)]))
  if (j.cout !== undefined) p.push(coutCourt(j.cout))
  return p.join(' · ')
}

/** Détail exact, pour le survol. */
export function detail(j: Jetons, outil: string): string {
  const l = [
    tr("Entrée : {0} jetons", [exact(j.entree)]),
    tr("Cache écrit : {0} jetons (lu comme l’entrée)", [exact(j.cacheEcrit)]),
    tr("Cache lu : {0} jetons (bien moins cher)", [exact(j.cacheLu)]),
    tr("Sortie : {0} jetons", [exact(j.sortie)]),
  ]
  l.push(j.cout !== undefined ? tr("Coût estimé : {0} (calculé par {1})", [dollars(j.cout, 4), outil]) : tr("Coût estimé : non communiqué par {0}", [outil]))
  return l.join('\n')
}
