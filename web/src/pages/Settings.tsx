// Paramètres, en onglets : Affichage, Maps et studios, IA connectées, Compte Roblox (#4), Relais (pour la map ouverte).
import { useSearchParams } from 'react-router-dom'
import { CardHead, PageHead, Tabs } from '../components/ui'
import { PanelLeft } from '../icons'
import { api } from '../api'
import { MapAgents } from './AI'
import { AccountAI } from '../components/AiTokens'
import { MapsStudios } from '../components/MapsStudios'
import { RobloxCompte } from '../components/RobloxCompte'
import { lazy, Suspense } from 'react'
const UefnLinkSettings = lazy(() => import('./Organizer').then(m => ({ default: m.UefnLinkSettings })))
import { useApp } from '../state'
import { tr } from '../i18n/t'

export default function Settings() {
  const { map } = useApp()
  const [sp, setSp] = useSearchParams()
  const o = sp.get('onglet')
  const tab = o === 'ia' || o === 'uefn' || o === 'maps' || o === 'roblox' ? o : 'compte'
  return (
    <main className="content">
      <PageHead title={tr("Paramètres")} help={tr("Affichage, maps et connexions.")} />
      <Tabs value={tab} onChange={t => setSp(t === 'compte' ? {} : { onglet: t })} items={[['compte', tr("Affichage")], ['maps', tr("Maps et studios")], ['ia', tr("IA connectées")], ['roblox', tr("Compte Roblox")], ['uefn', tr("POP Roblox")]]} />
      {tab === 'compte' && <Affichage />}
      {tab === 'maps' && <MapsStudios />}
      {tab === 'ia' && <><AccountAI /><MapAgents /></>}
      {tab === 'roblox' && <RobloxCompte />}
      {tab === 'uefn' && (map ? <Suspense fallback={null}><UefnLinkSettings /></Suspense> : <p className="muted">{tr("Ouvrez une map pour la relier à UEFN.")}</p>)}
    </main>
  )
}

/** Affichage (#493) : remettre la barre latérale comme à l'origine (ordre des onglets, catégories dépliées). */
function Affichage() {
  const { me, reload, toast } = useApp()
  const nav = me?.ui_prefs?.nav
  const perso = !!nav && ((nav.collapsed ?? []).length > 0 || Object.keys(nav.order ?? {}).length > 0)
  return <section className="card">
    <CardHead icon={<PanelLeft size={18} />} title={tr("Affichage")} sub={tr("Repliez une catégorie de la barre latérale en cliquant son titre ; pour déplacer un onglet dans sa catégorie, survolez-le et glissez la poignée ⋮⋮. Les didacticiels ne s’affichent qu’une fois par onglet.")} />
    <button className="btn" disabled={!perso} onClick={async () => {
      const all = { ...(me?.ui_prefs ?? {}) }; delete all.nav
      try { await api.put('/api/me/ui-prefs', all); await reload(); toast(tr("Barre latérale rétablie.")) } catch (e: any) { toast(e.message, true) }
    }}>{tr("Rétablir l’ordre d’origine")}</button>
    <button className="btn" style={{ marginLeft: 8 }} disabled={!(me?.ui_prefs?.tours ?? []).length} onClick={async () => {
      const all = { ...(me?.ui_prefs ?? {}) }; delete all.tours
      try { await api.put('/api/me/ui-prefs', all); await reload(); toast(tr("Les didacticiels reviendront au prochain passage sur chaque onglet.")) } catch (e: any) { toast(e.message, true) }
    }}>{tr("Revoir les didacticiels")}</button>
  </section>
}
