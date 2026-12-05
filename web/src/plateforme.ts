// Système du poste (issue #3) : Windows, macOS ou Linux. Roblox Studio ne tourne que sous Windows et macOS (Roblox ne
// prend pas Linux en charge, Wine compris) : sous Linux, les écrans qui demandent Studio disent pourquoi ils sont absents,
// et tout le reste (tâches, planning, pages, tableau blanc, Open Cloud) marche.
import { useEffect, useState } from 'react'
import { invokeForge } from './session'
import { tr } from './i18n/t'

export type Plateforme = 'windows' | 'macos' | 'linux'

/** Devine le système dans un navigateur (hors de l'application) d'après le navigateur lui-même. */
export function devinerPlateforme(ua: string): Plateforme {
  const u = ua.toLowerCase()
  if (u.includes('windows')) return 'windows'
  if (u.includes('mac os') || u.includes('macintosh')) return 'macos'
  return 'linux'
}

let cache: Promise<Plateforme> | null = null
/** Système du poste : la commande `plateforme` de l'application, sinon le navigateur. Lu une fois. */
export function lirePlateforme(): Promise<Plateforme> {
  if (!cache) {
    const inv = invokeForge()
    const ua = typeof navigator !== 'undefined' ? navigator.userAgent : ''
    cache = inv
      ? inv<string>('plateforme').then(p => (p === 'windows' || p === 'macos' || p === 'linux' ? p : devinerPlateforme(ua)), () => devinerPlateforme(ua))
      : Promise.resolve(devinerPlateforme(ua))
  }
  return cache
}

/** Roblox Studio peut-il tourner sur ce système ? */
export const studioDisponible = (p: Plateforme) => p !== 'linux'

/** Pourquoi un écran qui demande Studio est absent sur ce système (null si Studio peut y tourner). */
export const raisonSansStudio = (p: Plateforme): string | null => studioDisponible(p) ? null
  : tr("Roblox Studio ne tourne pas sous Linux (Roblox ne le prend en charge que sous Windows et macOS). Cet écran demande Studio : ouvrez POP Roblox sur un PC Windows ou un Mac. Tâches, planning, pages, tableau blanc et Open Cloud restent disponibles ici.")

/** Système du poste (null pendant la lecture). */
export function usePlateforme(): Plateforme | null {
  const [p, setP] = useState<Plateforme | null>(null)
  useEffect(() => { let vivant = true; lirePlateforme().then(x => { if (vivant) setP(x) }); return () => { vivant = false } }, [])
  return p
}

/** Pour les écrans Studio : `studioDisponible` (null pendant la lecture) et, sinon, la raison à afficher. */
export function useStudioDisponible(): { studioDisponible: boolean | null; raison: string | null } {
  const p = usePlateforme()
  return { studioDisponible: p ? studioDisponible(p) : null, raison: p ? raisonSansStudio(p) : null }
}
