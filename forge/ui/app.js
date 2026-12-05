// Page locale de POP Roblox : écran de démarrage pendant que le serveur intégré démarre, puis l'application s'ouvre.
// Elle reste visible seulement si le serveur ne démarre pas (avec « Réessayer »), ou pour relier un projet.
const invoke = window.__TAURI__.core.invoke;
// Barre de titre (#78) : glisser déplace la fenêtre, double-clic l'agrandit, boutons à droite. macOS (issue #3) : les
// boutons natifs restent à gauche et la barre ne dessine pas les siens.
(() => {
  const barre = document.getElementById('barre');
  invoke('plateforme').then(p => { if (p === 'macos') barre.classList.add('mac'); }).catch(() => {});
  const fen = action => invoke('fenetre', { action }).catch(() => {});
  barre.addEventListener('mousedown', e => { if (e.button === 0 && e.detail === 1 && !e.target.closest('button')) fen('deplacer'); });
  barre.addEventListener('dblclick', e => { if (!e.target.closest('button')) fen('agrandir'); });
  barre.querySelectorAll('button').forEach(b => b.addEventListener('click', () => fen(b.dataset.action)));
  // F5, ou Ctrl+R (Cmd+R sous macOS) : recharger la page locale.
  addEventListener('keydown', e => {
    if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'r')) { e.preventDefault(); location.reload(); }
  });
})();
const $ = (id) => document.getElementById(id);

// Écran de démarrage (#690) : logo animé et petites phrases tant que Forge cherche POP et ouvre le studio.
const PHRASES = {
  connexion: [
    'POP Roblox démarre le studio…',
    'On réveille le serveur local. Il a fait une grosse nuit.',
    'On vérifie que c’est bien POP au bout du fil, et pas un grille-pain.',
    'Le relais s’étire avant l’effort.',
    'On allume la lumière dans l’atelier…',
  ],
  ouverture: [
    'POP Roblox a répondu. On ouvre le studio…',
    'Les agents enfilent leur casque de chantier.',
    'On dépoussière les tâches de la map.',
    'Presque prêt : on range les câbles sous le bureau.',
  ],
};
let phrases = PHRASES.connexion, rang = 0, minuteur = null;
function dire(liste) {
  phrases = liste; rang = 0;
  const el = $('phrase');
  el.textContent = phrases[0];
  clearInterval(minuteur);
  minuteur = setInterval(() => {
    el.classList.add('cache');
    setTimeout(() => {
      rang = rang + 1 < phrases.length ? rang + 1 : 1;
      el.textContent = phrases[rang];
      el.classList.remove('cache');
    }, 250);
  }, 1500);
}
// Une carte (POP Roblox n'a pas démarré, relier un projet) remplace l'écran de démarrage.
function carte() {
  clearInterval(minuteur);
  $('demarrage').hidden = true;
  $('carte').hidden = false;
}
dire(PHRASES.connexion);

// Le serveur local ne répond pas : « Réessayer » (et un nouvel essai toutes les 10 s).
let essai = null;
function injoignable(adresse, erreur) {
  carte();
  $('intro').textContent = 'POP Roblox n’a pas pu démarrer.';
  $('detail').textContent = adresse + ' : ' + erreur;
  $('injoignable').hidden = false;
  clearInterval(essai);
  essai = setInterval(() => lancer(true), 10000);
}

async function lancer(silencieux) {
  if (!silencieux) { $('reessayer').disabled = true; $('reessayer').textContent = 'Connexion…'; }
  try {
    const r = await invoke('start');
    // POP répond : Forge l'a ouvert, cette page disparaît (l'écran de démarrage reste jusque-là).
    if (!r.error) { clearInterval(essai); if (!$('demarrage').hidden) dire(PHRASES.ouverture); return; }
    injoignable(r.address, r.error);
  } catch (err) {
    injoignable('POP Roblox', String(err));
  } finally {
    $('reessayer').disabled = false; $('reessayer').textContent = 'Réessayer';
  }
}

$('reessayer').addEventListener('click', () => lancer(false));

// ---- Relier un projet UEFN (UEFN Link dans Forge) ----
async function relierEcran() {
  carte();
  $('intro').textContent = 'Reliez un projet UEFN à votre map POP.';
  $('r').hidden = false;
  $('etat').textContent = 'Relais : ' + await invoke('etat_relais');
  const liste = await invoke('projets');
  const sel = $('projet');
  for (const p of liste) sel.add(new Option(p.split(/[\\/]/).pop() + ' — ' + p, p));
  sel.add(new Option('Autre dossier…', ''));
  const autre = () => { $('autre').hidden = sel.value !== ''; };
  sel.addEventListener('change', autre);
  autre();
  $('code').focus();
  setInterval(async () => { $('etat').textContent = 'Relais : ' + await invoke('etat_relais'); }, 2000);
}

$('r').addEventListener('submit', async (e) => {
  e.preventDefault();
  $('okr').disabled = true;
  $('okr').textContent = 'Liaison…';
  $('erreurr').textContent = '';
  const projet = $('projet').value || $('autre').value;
  try {
    const etat = await invoke('relier', { code: $('code').value, projet });
    $('etat').textContent = 'Relais : ' + etat;
    $('okr').textContent = 'Relié';
  } catch (err) {
    $('erreurr').textContent = String(err);
    $('okr').disabled = false;
    $('okr').textContent = 'Relier ce projet';
  }
});

$('retour').addEventListener('click', async () => {
  const r = await invoke('start');
  if (r.error) $('erreurr').textContent = r.error;
});

(async () => {
  if (new URLSearchParams(location.search).has('relier')) return relierEcran();
  lancer(true);
})();
