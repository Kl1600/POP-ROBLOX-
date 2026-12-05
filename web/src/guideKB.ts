// Base de connaissances de Léo : comment utiliser POP. Pas d'IA : on compare les mots de la question
import { tr } from './i18n/t'
// (sans accents, au singulier, tolérant aux fautes de frappe) avec les mots-clés de chaque fiche.
export type Fiche = {
  id: string
  q: string                     // question type, affichée
  k: string                     // mots-clés et synonymes (séparés par des espaces)
  a: string                     // réponse courte
  steps?: string[]
  go?: [string, string]         // [route, libellé du bouton]
  pages?: string[]              // pages où la fiche est proposée en priorité
  action?: 'today'              // réponse calculée : la journée de l'utilisateur
}

export const KB: Fiche[] = [
  // ----- Journée -----
  { id: 'today', q: tr("Qu’est-ce que je fais maintenant ?"), k: tr("quoi faire maintenant aujourd hui journee priorite suivante prochaine conseil retard urgent par ou commencer"), a: tr("Voici votre journée et les tâches que je vous conseille."), action: 'today' },
  // ----- Tâches -----
  { id: 'task-new', q: tr("Comment créer une tâche ?"), k: tr("creer ajouter nouvelle tache todo ticket"), a: tr("Le bouton orange « Nouvelle tâche » est en haut de chaque page."), steps: [tr("Cliquez sur « Nouvelle tâche » en haut à droite."), tr("Donnez un titre court : une tâche doit tenir en une heure."), tr("Choisissez l’étiquette, la personne, le jour prévu et, si besoin, les numéros des tâches dont elle dépend."), tr("Cliquez sur « Créer la tâche ».")], go: ['/taches', tr("Ouvrir les tâches")], pages: ['/taches', '/'] },
  { id: 'task-status', q: tr("Comment changer le statut d’une tâche ?"), k: tr("statut deplacer colonne en cours fait termine finir bloque kanban glisser cocher valider"), a: tr("Glissez la carte d’une colonne à l’autre dans le Kanban (À faire, En cours, Bloqué, Fait), ou ouvrez la tâche et changez son statut."), steps: [tr("Ouvrez Tâches → Kanban."), tr("Glissez la carte dans la bonne colonne."), tr("Depuis le Dashboard, cochez la case pour la marquer faite ; « Annuler » la remet comme avant.")], go: ['/taches', tr("Ouvrir le Kanban")], pages: ['/taches', '/'] },
  { id: 'task-deps', q: tr("Pourquoi je ne peux pas commencer une tâche ?"), k: tr("dependance depend attend bloque commencer impossible pourquoi verrouille debloquer"), a: tr("Une tâche ne peut passer « En cours » que lorsque toutes les tâches dont elle dépend sont faites. Elle se débloque toute seule ensuite."), steps: [tr("Ouvrez la tâche : la section dépendances montre ce qu’elle attend."), tr("Terminez (ou faites terminer) ces tâches d’abord."), tr("Pour retirer une dépendance, modifiez le champ « Dépend de ».")], go: ['/taches', tr("Voir les tâches")], pages: ['/taches'] },
  { id: 'task-assign', q: tr("Comment assigner une tâche à quelqu’un ?"), k: tr("assigner attribuer donner personne membre responsable prendre tache"), a: tr("Ouvrez la tâche et choisissez la personne. Pour vous la donner directement, utilisez « Prendre » dans Léo."), steps: [tr("Cliquez sur la tâche pour l’ouvrir."), tr("Choisissez la personne dans « Assigné »."), tr("Ou, dans Léo → Mon jour, cliquez sur « Prendre » : la tâche est à vous et passe en cours.")], go: ['/taches', tr("Ouvrir les tâches")], pages: ['/taches'] },
  { id: 'task-delete', q: tr("Comment supprimer une tâche ?"), k: tr("supprimer effacer retirer tache doublon"), a: tr("Ouvrez la tâche, puis « Supprimer la tâche » tout en bas de sa fiche (réservé aux admins du studio)."), go: ['/taches', tr("Ouvrir les tâches")], pages: ['/taches'] },
  { id: 'task-comment', q: tr("Comment commenter ou mentionner quelqu’un ?"), k: tr("commenter commentaire mention mentionner arobase @ prevenir notifier message"), a: tr("Dans une tâche ou une page, écrivez @ suivi du prénom : la personne reçoit une notification (la cloche en haut)."), pages: ['/taches', '/pages'] },
  // ----- Planifier -----
  { id: 'plan-gen', q: tr("Comment générer le plan de ma map ?"), k: tr("generer generateur plan planning planifier decouper lot projet organisation"), a: tr("Le générateur découpe votre map en lots et en tâches d’une heure, avec dépendances, jours et personnes suggérés."), steps: [tr("Ouvrez Planifier."), tr("Répondez aux étapes du « Générateur de projet » puis cliquez sur « Suivant »."), tr("Vérifiez l’aperçu, puis cliquez sur « Générer le plan ».")], go: ['/planifier', tr("Ouvrir Planifier")], pages: ['/planifier'] },
  { id: 'plan-milestone', q: tr("Comment ajouter un objectif ou une date de sortie ?"), k: tr("objectif jalon date sortie deadline echeance milestone beta release objectif"), a: tr("Les objectifs se gèrent dans Planifier → Objectifs. Léo vous dit ensuite si vous êtes dans les temps."), go: ['/planifier', tr("Ouvrir Planifier")], pages: ['/planifier', '/'] },
  { id: 'plan-late', q: tr("Est-ce qu’on est en retard ?"), k: tr("retard en retard rythme temps objectif jalon avance estimation finir a temps"), a: tr("Léo compare les tâches à finir avant le prochain objectif avec votre rythme des 14 derniers jours."), action: 'today' },
  // ----- Pages -----
  { id: 'page-new', q: tr("Comment créer une page ?"), k: tr("creer nouvelle page document doc note wiki ecrire"), a: tr("Ouvrez Pages puis « Nouvelle page »."), steps: [tr("Ouvrez Pages."), tr("Cliquez sur « Nouvelle page »."), tr("Tapez « / » pour insérer un bloc, « # » pour un titre, « - » pour une liste, « [] » pour une case à cocher.")], go: ['/pages', tr("Ouvrir Pages")], pages: ['/pages'] },
  { id: 'page-delete', q: tr("Comment supprimer ou retrouver une page ?"), k: tr("supprimer effacer page corbeille restaurer retrouver perdue"), a: tr("Survolez la page dans l’arborescence, ouvrez le menu « … » puis Supprimer. Elle va dans la Corbeille (en bas de l’arborescence), d’où vous pouvez la restaurer."), go: ['/pages', tr("Ouvrir Pages")], pages: ['/pages'] },
  { id: 'page-share', q: tr("Comment partager une page ?"), k: tr("partager page lien public prive equipe lecture"), a: tr("Une page peut être privée, visible par l’équipe, ou partagée par lien public en lecture."), go: ['/pages', tr("Ouvrir Pages")], pages: ['/pages'] },
  { id: 'page-history', q: tr("Comment revenir à une ancienne version d’une page ?"), k: tr("historique version ancienne restaurer annuler revenir page"), a: tr("Chaque version d’une page est gardée : ouvrez son historique et restaurez la version voulue."), go: ['/pages', tr("Ouvrir Pages")], pages: ['/pages'] },
  // ----- Tableau blanc -----
  { id: 'board-new', q: tr("Comment créer un tableau blanc ?"), k: tr("creer nouveau tableau blanc whiteboard miro board dessiner"), a: tr("Ouvrez Tableau blanc puis « Nouveau tableau » (vide ou à partir d’un modèle)."), go: ['/tableau', tr("Ouvrir le tableau blanc")], pages: ['/tableau'] },
  { id: 'board-format', q: tr("Comment mettre en gras, en couleur ou souligner sur le tableau ?"), k: tr("gras couleur souligne italique barre police taille texte mise en forme couleur fond bordure tableau"), a: tr("Sélectionnez un objet : une barre de mise en forme apparaît au-dessus (police, taille, gras, couleurs, fond, bordure…). Double-cliquez pour ne mettre en forme qu’un morceau du texte."), steps: [tr("Cliquez sur l’objet."), tr("Utilisez la barre au-dessus : B gras, I italique, U souligné, couleur du texte, couleur de fond, bordure."), tr("Raccourcis : Ctrl+B, Ctrl+I, Ctrl+U.")], go: ['/tableau', tr("Ouvrir le tableau")], pages: ['/tableau'] },
  { id: 'board-zoom', q: tr("Comment zoomer ou me déplacer sur le tableau ?"), k: tr("zoom zoomer dezoomer deplacer naviguer molette trackpad pincer tout voir plein ecran"), a: tr("Molette ou pincement du trackpad pour zoomer, glisser à deux doigts pour vous déplacer. « Tout voir » (Ctrl+0) recadre sur tout le contenu, « Plein écran » agrandit le tableau."), go: ['/tableau', tr("Ouvrir le tableau")], pages: ['/tableau'] },
  { id: 'board-tasks', q: tr("Comment transformer des post-it en tâches ?"), k: tr("post-it postit transformer convertir tache vote voter idee"), a: tr("Sélectionnez les post-it, puis « Tâches » dans la barre au-dessus : choisissez la personne et l’étiquette, puis « Convertir »."), go: ['/tableau', tr("Ouvrir le tableau")], pages: ['/tableau'] },
  { id: 'board-export', q: tr("Comment exporter le tableau ?"), k: tr("exporter export telecharger png svg pdf image tableau"), a: tr("Bouton « Exporter » en haut à droite du tableau : PNG, SVG ou PDF."), go: ['/tableau', tr("Ouvrir le tableau")], pages: ['/tableau'] },
  // ----- Roblox Studio -----
  { id: 'studio-link', q: tr("Comment brancher Roblox Studio ?"), k: tr("relier connecter roblox studio mcp lier brancher place serveur activer assistant"), a: tr("Roblox Studio a un serveur MCP intégré : vous l’activez une fois dans Studio, puis votre IA peut lire la place, écrire les scripts Luau et lancer des tests."), steps: [tr("Mettez Roblox Studio à jour et ouvrez une place (une place de test pour les essais)."), tr("Dans Studio : Assistant → … → Manage MCP Servers → Enable Studio as MCP server."), tr("Un voyant vert confirme qu’un client est connecté."), tr("Les outils n’apparaissent pas ? Redémarrez Studio et le client MCP.")], pages: ['/parametres', '/'] },
  { id: 'ai-tasks', q: tr("Comment laisser mes IA gérer les tâches (créer, commencer, fermer) ?"), k: tr("ia ias intelligence artificielle claude cursor codex agent automatique gerer creer fermer terminer cloturer finir tache taches statut automatiquement mcp"), a: tr("Une fois connectée dans IA connectées avec les modifications autorisées, votre IA dispose d’outils pour les tâches : list_tasks, next_task, create_task, set_task_status (à faire, en cours, bloquée, faite) et comment_task. Chaque action est notée « IA » dans l’historique de la tâche."), steps: [tr("Ouvrez IA connectées et connectez votre outil (Claude Code, Cursor, Codex…)."), tr("Laissez « Autoriser les modifications » activé : en lecture seule, l’IA peut seulement lire les tâches."), tr("Demandez-lui par exemple : « Prends la tâche suivante avec next_task, passe-la en cours, et marque-la faite avec une note quand tu as fini. »"), tr("Une tâche qui attend d’autres tâches ne peut pas passer en cours : l’IA reçoit un message qui explique pourquoi.")], go: ['/ia', tr("Ouvrir IA connectées")], pages: ['/ia', '/taches'] },
  { id: 'ai-connect', q: tr("Comment connecter Claude, Cursor ou une autre IA ?"), k: tr("connecter ia claude cursor codex windsurf gemini chatgpt mcp jeton token assistant code"), a: tr("Dans IA connectées, choisissez votre IA sous « Connecter une IA en un clic » : ajoutez l’adresse de POP dans l’IA (ou installez-la en un clic pour Cursor et VS Code), puis cliquez « Autoriser » dans la page POP qui s’ouvre. Aucune clé à copier. Pour une IA qui ne propose pas de se connecter, créez une clé API."), steps: [tr("Ouvrez Paramètres → IA connectées."), tr("Choisissez votre IA (Claude, ChatGPT, Cursor, VS Code, Claude Code…) et suivez les 3 étapes."), tr("Dans la page POP qui s’ouvre, choisissez « Peut modifier » ou « Lecture seule », puis « Autoriser ».")], go: ['/ia', tr("Ouvrir IA connectées")], pages: ['/ia'] },
  // ----- Équipe -----
  { id: 'invite', q: tr("Comment inviter quelqu’un dans l’équipe ?"), k: tr("inviter ajouter membre equipe collegue ami associe lien invitation"), a: tr("Dans Équipe → Membres et rôles, créez une invitation et envoyez le lien (il expire après 7 jours)."), steps: [tr("Ouvrez Équipe."), tr("Onglet « Membres et rôles » → Inviter."), tr("Choisissez le rôle, puis copiez le lien et envoyez-le (e-mail, Discord).")], go: ['/equipe', tr("Ouvrir Équipe")], pages: ['/equipe'] },
  { id: 'roles', q: tr("Quels sont les rôles ?"), k: tr("role roles droit permission admin proprietaire membre freelance invite acces"), a: tr("Propriétaire : tout, y compris la paie. Admin : membres, intégrations, gains. Membre : pages, tableaux, tâches, planning. Freelance : ses tâches, pages et tableaux. Invité : lecture seule et commentaires."), go: ['/equipe', tr("Ouvrir Équipe")], pages: ['/equipe'] },
  { id: 'solo', q: tr("Est-ce que je peux travailler seul ?"), k: tr("seul solo perso personnel sans equipe sans studio tout seul independant"), a: tr("Oui. Vos maps perso (« Mes maps (seul) » dans le sélecteur de map) sont pour vous seul, sans studio. Quand vous voulez travailler à plusieurs, Équipe → « Seul ou en équipe » → « Passer en équipe » met la map dans un studio avec tout son contenu."), go: ['/equipe', tr("Ouvrir Équipe")] },
  { id: 'new-map', q: tr("Comment créer une autre map ou un studio ?"), k: tr("nouvelle map creer studio projet autre ajouter changer de map"), a: tr("Cliquez sur le sélecteur « Map » en haut à gauche : vous y changez de map et créez une map seul (« Nouvelle map perso ») ou dans un studio, ou un nouveau studio pour une équipe. C’est aussi dans le menu du compte (en haut à droite)."), go: ['/equipe?tab=maps', tr("Ouvrir les maps")], pages: ['/equipe'] },
  { id: 'discord', q: tr("Comment connecter Discord ou GitHub ?"), k: tr("discord github integration webhook bot rapport commande issues"), a: tr("Équipe → Intégrations : Discord pour le rapport du soir et les commandes (/tache-suivante, /fini, /rapport), GitHub pour relier issues et tâches."), go: ['/equipe?tab=integ', tr("Ouvrir les intégrations")], pages: ['/equipe'] },
  // ----- Lancer / Rémunérer -----
  { id: 'launch', q: tr("Comment préparer la sortie de ma map ?"), k: tr("lancer sortie publier publication moderation checklist jour j playtest"), a: tr("Lancer et suivre contient la vérification avant publication (règles de Roblox), l’onglet Test et la checklist heure par heure du jour J. La publication et le questionnaire de classification se font par vous, dans Roblox Studio et le Creator Hub."), go: ['/lancer', tr("Ouvrir Lancer et suivre")], pages: ['/lancer'] },
  { id: 'playtest', q: tr("Comment avoir des testeurs pour ma map ?"), k: tr("playtest testeur tester test retour avis joueurs credits"), a: tr("Dans Lancer et suivre → « Maps à tester » : testez les maps des autres pour gagner des crédits, puis dépensez-les pour faire tester la vôtre. Les retours arrivent dans « Retours reçus »."), go: ['/lancer', tr("Ouvrir Lancer et suivre")], pages: ['/lancer'] },
  { id: 'money', q: tr("Comment partager les gains de la map ?"), k: tr("argent gains revenus payer paie partager pourcentage remunerer salaire releve csv"), a: tr("Rémunérer : définissez les règles de partage (%, fixe, par tâche), importez les gains (manuel ou CSV) et chacun voit son relevé. POP calcule, il ne fait aucun virement."), go: ['/remunerer', tr("Ouvrir Rémunérer")], pages: ['/remunerer'] },
  // ----- Compte -----
  { id: 'password', q: tr("Comment changer mon mot de passe ?"), k: tr("mot de passe changer modifier oublie perdu compte nom email profil"), a: tr("Paramètres → votre compte : nom et mot de passe. Mot de passe oublié : lien « Mot de passe oublié » sur la page de connexion, ou demandez un lien à un admin."), go: ['/parametres', tr("Ouvrir Paramètres")] },
  { id: 'dark', q: tr("Comment passer en mode sombre ?"), k: tr("mode sombre nuit dark clair theme couleur"), a: tr("Cliquez sur l’icône lune en haut, à côté de la recherche.") },
  { id: 'search', q: tr("Comment chercher quelque chose ?"), k: tr("chercher rechercher trouver recherche ctrl k"), a: tr("Ctrl+K (Cmd+K) ouvre la recherche : tâches, pages, tableaux, membres et actions. Majuscules et accents ne comptent pas.") },
  { id: 'notif', q: tr("Où sont mes notifications ?"), k: tr("notification cloche alerte prevenu mention"), a: tr("La cloche en haut : vous êtes prévenu quand on vous assigne une tâche, qu’on vous mentionne avec @ ou qu’une tâche se débloque.") },
  { id: 'what', q: tr("C’est quoi POP ?"), k: tr("pop quoi sert a quoi presentation logiciel outil fonctionnalite resume"), a: tr("POP Roblox est l’outil personnel de Kl1600 pour créer sur Roblox Studio, qui tourne en local sur son PC : tâches d’une heure et planning, pages et tableau blanc, IA connectées qui connaissent la map. Pas d’abonnement ni de compte en ligne. Léo, l’assistant intégré, vous guide au quotidien."), go: ['/', tr("Dashboard")] },
  { id: 'sessions', q: tr("Comment déconnecter un autre appareil ?"), k: tr("appareil session deconnecter autre ordinateur telephone securite pirate vole compte"), a: tr("Paramètres → Appareils connectés : déconnectez l’appareil que vous ne reconnaissez pas, ou tous les autres d’un coup, puis changez votre mot de passe."), go: ['/parametres', tr("Ouvrir Paramètres")] },
  { id: 'export', q: tr("Comment exporter ou supprimer mes données ?"), k: tr("exporter export donnees rgpd telecharger supprimer compte effacer"), a: tr("Paramètres → « Télécharger mes données » pour un export complet, ou « Supprimer mon compte » (définitif). Un studio s’exporte depuis Équipe → Réglages du studio."), go: ['/parametres', tr("Ouvrir Paramètres")] },
  { id: 'studio-settings', q: tr("Comment renommer, transférer ou quitter un studio ?"), k: tr("studio renommer transferer proprietaire quitter supprimer studio reglages"), a: tr("Équipe → Réglages du studio : renommer, transférer la propriété à un membre, quitter ou supprimer le studio."), go: ['/equipe', tr("Ouvrir Équipe")] },
  { id: 'map-delete', q: tr("Comment renommer ou supprimer une map ?"), k: tr("map renommer supprimer effacer changer nom projet"), a: tr("Équipe → Maps du studio : chaque map a ses actions (renommer, supprimer). La dernière map d’un studio ne peut pas être supprimée."), go: ['/equipe?tab=maps', tr("Ouvrir les maps")] },
  { id: 'shortcuts', q: tr("Quels sont les raccourcis clavier ?"), k: tr("raccourci clavier touche shortcut ctrl"), a: tr("Ctrl+K recherche · Ctrl+Z annuler (tableau) · Ctrl+B/I/U gras, italique, souligné sur le tableau · Ctrl+0 tout voir · Échap fermer.") },
]

const STOP = new Set(tr("a au aux avec ce ces cette comment de des du en est et faire fait je j la le les leur ma me mes moi mon ne on ou par pas peut peux pour quand que quel quelle quels qui sa se ses son sur ta te tes ton tu un une vos votre vous y il elle dans d l qu c s n t m est-ce ca cela svp stp merci bonjour salut hey aide aider besoin veux voudrais faut dois peut-on possible").split(' '))
export const fold = (s: string) => s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase().replace(/œ/g, 'oe').replace(/[^a-z0-9@+ ]+/g, ' ')
const stem = (w: string) => w.length > 4 ? w.replace(/(ements|ement|ations|ation|euses|euse|eurs|eur|ees|ee|es|er|ez|s|x|e)$/, '') : w.length > 2 ? w.replace(/s$/, '') : w
const words = (s: string) => fold(s).split(/\s+/).filter(w => w && !STOP.has(w)).map(stem)
function near(a: string, b: string) {
  if (a === b) return true
  if (a.length >= 4 && b.length >= 4 && (a.startsWith(b) || b.startsWith(a))) return true
  if (Math.min(a.length, b.length) < 5 || Math.abs(a.length - b.length) > 1) return false
  // distance d'édition ≤ 1 (une faute de frappe)
  let i = 0, j = 0, d = 0
  while (i < a.length && j < b.length) { if (a[i] === b[j]) { i++; j++; continue } if (++d > 1) return false; if (a.length > b.length) i++; else if (b.length > a.length) j++; else { i++; j++ } }
  return d + (a.length - i) + (b.length - j) <= 1
}
const index = KB.map(f => ({ f, kw: [...new Set(words(f.k + ' ' + f.q))] }))
// Poids des mots : un mot présent dans peu de fiches (« ia », « discord ») compte plus qu'un mot courant (« tâche », « créer »).
const df = new Map<string, number>()
index.forEach(x => x.kw.forEach(w => df.set(w, (df.get(w) ?? 0) + 1)))
const idf = (w: string) => 1 + Math.log(index.length / (df.get(w) ?? 1))

/** Les fiches qui répondent le mieux à la question (score décroissant). */
export function ask(question: string, page = ''): { f: Fiche; score: number }[] {
  const qs = [...new Set(words(question))]
  if (!qs.length) return []
  return index.map(({ f, kw }) => {
    let s = 0
    for (const w of qs) {
      if (kw.includes(w)) s += 1.6 * idf(w)
      else { const k = kw.find(k => near(w, k)); if (k) s += 1.1 * idf(k) }
    }
    if (s && f.pages?.some(p => page === p || (p !== '/' && page.startsWith(p)))) s += 1.5
    return { f, score: s / Math.sqrt(qs.length + 1) }
  }).filter(x => x.score >= 1.6).sort((a, b) => b.score - a.score)
}
/** Questions proposées selon la page ouverte. */
export function suggested(page: string): Fiche[] {
  const here = KB.filter(f => f.pages?.some(p => page === p || (p !== '/' && page.startsWith(p))))
  const base = ['today', 'studio-link', 'task-new', 'invite']
  return [...here, ...base.map(id => KB.find(f => f.id === id)!)].filter((f, i, a) => a.indexOf(f) === i).slice(0, 5)
}
