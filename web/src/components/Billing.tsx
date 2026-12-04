// Abonnement (#918, décision du 30/11) : version gratuite (une map) ou Forge Pro, le seul abonnement. Paiement par Stripe.
import { deconnecter } from '../session'
import { useEffect, useState } from 'react'
import { useSearchParams } from 'react-router-dom'
import { CreditCard, Check, LogOut, Download, ShieldCheck, RotateCcw, ExternalLink } from '../icons'
import { api } from '../api'
import { useApp, useLoad } from '../state'
import { CardHead } from './ui'
import { tr, LOCALE } from '../i18n/t'

const date = (d?: string | null) => d ? new Date(d.replace(' ', 'T') + 'Z').toLocaleDateString(LOCALE, { day: 'numeric', month: 'long', year: 'numeric' }) : ''

const GRATUIT = [tr("Une map, avec tous les écrans de POP Forge"), tr("Ton IA qui construit dans UEFN"), tr("Tâches, planning, pages, tableau blanc"), tr("Membres illimités")]
const PRO = [tr("Maps illimitées"), tr("Idées de maps et analyse du marché"), tr("Suivi Discover et tendances vidéo"), tr("Tout ce qu’il y a dans Gratuit")]

async function go(path: string, body: any, toast: (m: string, e?: boolean) => void) {
  try { const r = await api.post(path, body); if (r.url) location.href = r.url } catch (e: any) { toast(e.message, true) }
}

/** Les deux offres côte à côte : Gratuit (le compte y est sans abonnement) et Forge Pro. */
function Plans({ b }: { b: any }) {
  const { toast } = useApp()
  const [an, setAn] = useState(false)
  const annuel = an && b.annual
  const active = ['active', 'trialing', 'past_due'].includes(b.sub_status)
  return <>
    {b.annual && !active && <div className="bfreq" role="group" aria-label={tr("Fréquence de facturation")}>
      <button type="button" className={!an ? 'on' : ''} aria-pressed={!an} onClick={() => setAn(false)}>{tr("Mensuel")}</button>
      <button type="button" className={an ? 'on' : ''} aria-pressed={an} onClick={() => setAn(true)}>{tr("Annuel")}<em>{tr("2 mois offerts")}</em></button>
    </div>}
    <div className="bplans">
      <div className={'bplan' + (!active ? ' current' : '')}>
        <div className="row" style={{ justifyContent: 'space-between' }}><b>{tr("Gratuit")}</b>{!active && <span className="badge b-g">{tr("Votre plan")}</span>}</div>
        <div className="bprice">0 €<span>{tr("/ mois")}</span></div>
        <div className="bjour">{tr("Sans carte, sans limite de durée")}</div>
        <ul>{GRATUIT.map(f => <li key={f}><Check size={14} />{f}</li>)}</ul>
      </div>
      <div className={'bplan best' + (active ? ' current' : '')}>
        <div className="row" style={{ justifyContent: 'space-between' }}><b>Forge Pro</b>{active && <span className="badge b-g">{tr("Votre plan")}</span>}</div>
        <div className="bprice">{annuel ? b.prices_year.pro : b.prices.pro}<span>{annuel ? tr("/ an") : tr("/ mois")}</span></div>
        <div className="bjour">{annuel ? tr("Soit 2 mois offerts sur l’année") : tr("Moins d’1 € par jour")}</div>
        <ul>{PRO.map(f => <li key={f}><Check size={14} />{f}</li>)}</ul>
        {!active && <button className="btn pri" disabled={!b.configured} onClick={() => go('/api/billing/checkout', { kind: 'pro', annuel }, toast)}>{tr("Passer à Forge Pro")}</button>}
      </div>
    </div>
    <div className="bsure"><span><Check size={14} />{tr("Annulable à tout moment, en un clic")}</span><span><ShieldCheck size={14} />{tr("Paiement sécurisé par Stripe")}</span></div>
  </>
}

/** Paramètres → Abonnement. */
export function BillingSettings() {
  const { toast, reload: reloadMe } = useApp()
  const { data: b, reload } = useLoad<any>('/api/billing')
  const [sp, setSp] = useSearchParams()
  useEffect(() => {
    const ok = sp.get('paiement') === 'ok'
    if (ok) { toast(tr("Paiement reçu : votre abonnement est actif.")); setTimeout(() => { reload(); reloadMe() }, 2500); setSp({}, { replace: true }) }
  }, [])
  if (!b) return null
  const active = ['active', 'trialing', 'past_due'].includes(b.sub_status)
  const status = b.source === 'manual' && b.plan === 'pro' ? tr("Accès bêta : Forge Pro offert par l’équipe POP.")
    : b.beta && !active ? tr("Accès bêta : maps illimitées pendant la bêta.")
    : active ? (b.sub_status === 'past_due' ? tr("Le dernier paiement a échoué : mettez à jour votre carte pour garder votre plan.") : tr("Forge Pro actif, renouvelé le {0}.", [date(b.sub_end)]))
    : b.trial_until && new Date(b.trial_until.replace(' ', 'T') + 'Z') > new Date() ? tr("Essai de Forge Pro jusqu’au {0}, puis version gratuite (une map).", [date(b.trial_until)])
    : tr("Version gratuite : une map. Passez à Forge Pro pour en créer d’autres.")
  return <>
    <section className="card">
      <CardHead icon={<CreditCard size={18} />} title={tr("Abonnement")} sub={status}>
        {b.has_customer && b.configured && <button className="btn" onClick={() => go('/api/billing/portal', {}, toast)}>{tr("Gérer, factures, résilier")}</button>}
      </CardHead>
      {!b.configured ? <p className="small muted" style={{ margin: 0 }}>{tr("Les paiements ne sont pas encore ouverts : pendant la bêta, Forge Pro est offert aux testeurs.")}</p> : b.source !== 'manual' && <Plans b={b} />}
    </section>
  </>
}

/** Écran quand l'essai est fini sans abonnement : choisir un plan, exporter ses données ou se déconnecter. */
export function Paywall() {
  const { data: b } = useLoad<any>('/api/billing')
  return <div className="app paywall">
    <img src="/logo.png" alt="POP" className="paywall-logo" />
    <div className="card paywall-box">
      <h1>{tr("Votre essai de Forge Pro est terminé")}</h1>
      <p>{tr("Rien n’est supprimé : vos maps, vos tâches, vos pages et votre équipe vous attendent. Passez à Forge Pro pour garder toutes vos maps.")}</p>
      <div className="bsure" style={{ justifyContent: 'center', marginBottom: 14 }}><span><RotateCcw size={14} />{tr("Tout est gardé tel quel")}</span><span><Check size={14} />{tr("Sans engagement, annulable en un clic")}</span><span><Download size={14} />{tr("Vos données exportables à tout moment")}</span></div>
      {b && <Plans b={b} />}
      <div className="row" style={{ gap: 10, justifyContent: 'center', marginTop: 18, flexWrap: 'wrap' }}>
        <a className="btn" href="/api/me/export"><Download size={16} />{tr("Exporter mes données")}</a>
        <button className="btn" onClick={async () => { await deconnecter(); location.href = '/' }}><LogOut size={16} />{tr("Me déconnecter")}</button>
      </div>
    </div>
  </div>
}

/** Refus de la version gratuite (#892) : le serveur répond 403 avec le code « gratuit_une_map » à la 2e map. Une erreur
 *  passée par le relais (« Créer les maps et relier ») n'a plus le code : on reconnaît alors le message. */
export const refusGratuit = (e: any): boolean => e?.code === 'gratuit_une_map'
  || /version gratuite comprend une map|free version includes one map/i.test(String(e?.message ?? ''))

/** #916 : le message du serveur et un bouton vers Mon abonnement (dans POP Forge, l'adresse du site s'ouvre dans le
 *  navigateur). */
export function PasserForgePro({ message }: { message: string }) {
  return <div className="warn" role="alert" style={{ alignItems: 'center', flexWrap: 'wrap' }}>
    <span style={{ flex: 1, minWidth: 200 }}>{message}</span>
    <button type="button" className="btn pri" title={tr("S'ouvre dans le navigateur")} onClick={() => { window.location.href = '/abonnement' }}>{tr("Mon abonnement")}<ExternalLink size={14} /></button>
  </div>
}
