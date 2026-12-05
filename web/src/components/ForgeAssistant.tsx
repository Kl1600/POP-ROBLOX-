import { libelleEtat } from '../forgeEtat'
import { useCallback, useEffect, useState } from 'react'
import { CircleCheck, CircleX, CircleDashed, Copy, RefreshCw, X } from '../icons'
import { useApp } from '../state'
import { tr } from '../i18n/t'

// Écran « Diagnostic » de la liaison à Roblox Studio (#299, étape 2) : il vérifie le poste (système, Studio installé,
// serveur MCP de Studio activé, place ouverte, place reliée à une map) et dit quoi faire pour chaque point. Les
// données viennent de la commande `bilan_poste` de l'application (pop_link::studio::diagnostic) : rien n'est inventé.
type Invoke = <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>
const FAIT = 'pop-roblox-assistant-fait'
const MCP = tr("dans Roblox Studio : Assistant → … → Gérer les serveurs MCP → « Activer Studio comme serveur MCP »")

type Etape = { id: string; titre: string; ok: boolean | null; aide: string }

export function ForgeAssistant({ invoke, liens, etat }: {
  invoke: Invoke; liens: { projet: string; map: string }[]; etat: string
}) {
  const app = useApp()
  const [b, setB] = useState<any>(null)
  const [occupe, setOccupe] = useState(false)
  const [ferme, setFerme] = useState(() => { try { return localStorage.getItem(FAIT) === '1' } catch { return false } })
  const verifier = useCallback(async () => {
    setOccupe(true)
    try { setB(await invoke('bilan_poste')) } catch (e: any) { setB({ erreur: String(e) }) }
    setOccupe(false)
  }, [invoke])
  useEffect(() => { if (!ferme) verifier() }, [ferme, verifier])

  const ouvert: string | null = b?.projet_ouvert ?? null
  const relie = !!b?.reliee_ouverte
  // Tant que ce n'est pas fini, on revérifie toutes les 5 s (l'utilisateur ouvre Studio, active le MCP…).
  useEffect(() => {
    if (ferme || relie) return
    const t = setInterval(verifier, 5000); return () => clearInterval(t)
  }, [ferme, relie, verifier])
  if (ferme || !b) return null

  const linux = b.systeme === 'linux'
  const etapes: Etape[] = [
    { id: 'systeme', titre: tr("Windows ou macOS"), ok: b.pris_en_charge ?? null,
      aide: linux ? tr("Roblox Studio n'existe pas sous Linux : POP Roblox pilote Studio sous Windows ou macOS.") : tr("Système non reconnu.") },
    { id: 'studio', titre: tr("Roblox Studio installé"), ok: linux ? null : !!b.studio_installe,
      aide: tr("Installez Roblox Studio depuis create.roblox.com, puis ouvrez-le une fois.") },
    { id: 'mcp', titre: tr("Serveur MCP de Studio activé"), ok: linux || !b.studio_installe ? null : !!b.mcp,
      aide: tr("Activez-le {0}, puis redémarrez Studio.", [MCP]) },
    { id: 'place', titre: tr("Place ouverte dans Studio"), ok: b.mcp ? !!b.place_ouverte : null,
      aide: tr("Ouvrez une place dans Roblox Studio (une place de test pour les essais).") },
    { id: 'map', titre: tr("Place reliée à une map POP"), ok: b.place_ouverte ? relie : null,
      aide: ouvert ? tr("Choisissez sa map ci-dessous et cliquez Relier, ou « Créer une map ».") : tr("Ouvrez d'abord la place dans Roblox Studio.") },
  ]
  const fini = etapes.every(e => e.ok !== false)
  const diagnostic = () => {
    const txt = [`POP Roblox · ${new Date().toLocaleString('fr-FR')}`, `${tr("Relais")} : ${libelleEtat(etat)}`,
      ...etapes.map(e => `${e.ok === true ? '✓' : e.ok === false ? '✗' : '?'} ${e.titre}${e.ok === false ? ' : ' + e.aide : ''}`),
      `${tr("Système")} : ${b.systeme ?? '—'}`, `${tr("Commande MCP")} : ${(b.commande ?? []).join(' ') || '—'}`,
      `${tr("Places ouvertes")} : ${(b.places ?? []).join(', ') || '—'}`, `${tr("Places reliées")} : ${liens.map(l => `${l.projet} → ${l.map}`).join(', ') || '—'}`,
      `${tr("Outils de Studio")} : ${(b.outils ?? []).join(', ') || '—'}`, `${tr("État du jeu")} : ${b.etat ?? '—'}`, `${tr("Erreur")} : ${b.erreur ?? '—'}`].join('\n')
    navigator.clipboard.writeText(txt).then(() => app.toast(tr("Diagnostic copié")), () => app.toast(tr("Copie impossible"), true))
  }
  const terminer = () => { try { localStorage.setItem(FAIT, '1') } catch { /* stockage indisponible */ } setFerme(true) }

  return <section className="card stack forge-assistant" style={{ padding: 20, gap: 12 }} aria-label={tr("Diagnostic")}>
    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
      <h2 style={{ margin: 0, fontWeight: 500, fontSize: 17, flex: 1 }}>{fini ? tr("Tout est prêt") : tr("Diagnostic : liaison à Roblox Studio")}</h2>
      <button className="btn" onClick={verifier} disabled={occupe}><RefreshCw size={15} strokeWidth={1.5} className={occupe ? 'spin' : ''} />{tr("Revérifier")}</button>
      <button className="btn" onClick={diagnostic}><Copy size={15} strokeWidth={1.5} />{tr("Copier le diagnostic")}</button>
      <button className="iconbtn" onClick={terminer} aria-label={tr("Fermer le diagnostic")} title={tr("Fermer le diagnostic")}><X size={18} /></button>
    </div>
    <ol className="assistant-etapes">
      {etapes.map(e => <li key={e.id} className={e.ok === false ? 'non' : ''}>
        {e.ok === true ? <CircleCheck size={19} strokeWidth={1.5} className="verif-ok" aria-label={tr("Fait")} />
          : e.ok === false ? <CircleX size={19} strokeWidth={1.5} className="verif-bloq" aria-label={tr("À faire")} />
          : <CircleDashed size={19} strokeWidth={1.5} className="muted" aria-label={tr("Pas encore vérifiable")} />}
        <div style={{ flex: 1 }}>
          <div>{e.titre}{e.id === 'place' && b.places?.length ? <span className="small muted"> · {b.places.join(', ')}</span> : null}</div>
          {e.ok === false && <small className="muted">{e.aide}</small>}
        </div>
      </li>)}
    </ol>
    {b.erreur && !fini && <small className="muted">{b.erreur}</small>}
    {fini && <div><button className="btn pri" onClick={terminer}>{tr("Terminer")}</button></div>}
  </section>
}
