-- Compte Roblox et clé Open Cloud (#4).
-- La clé elle-même n'est JAMAIS ici : elle est dans le trousseau du système (voir server/src/roblox/coffre.rs).

-- Ce que POP Roblox sait de la clé (une seule ligne, id = 1) : nom, propriétaire, permissions lues par
-- l'introspection de Roblox, et les fonctions que Kl1600 a activées.
CREATE TABLE roblox_compte (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  fonctions TEXT NOT NULL DEFAULT '[]',     -- identifiants des fonctions activées (roblox/permissions.rs)
  cle_nom TEXT,                             -- nom donné à la clé sur le Creator Hub
  proprietaire INTEGER,                     -- authorizedUserId
  scopes TEXT,                              -- permissions de la clé (JSON, réponse d'introspection résumée)
  expiration TEXT,                          -- expirationTimeUtc
  active INTEGER,
  expiree INTEGER,
  verifiee_at TEXT,
  enregistree_at TEXT
);

-- Expérience (universe) et places Roblox liées à une map de POP.
CREATE TABLE roblox_liens (
  map_id INTEGER PRIMARY KEY REFERENCES maps(id) ON DELETE CASCADE,
  universe_id INTEGER NOT NULL,
  universe_nom TEXT,
  places TEXT NOT NULL DEFAULT '[]',        -- [{ "id": 123, "nom": "…", "principale": true }]
  at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Journal des appels Open Cloud qui modifient quelque chose sur Roblox, avec de quoi les annuler
-- (appel inverse) ou, si Roblox ne permet pas de les défaire, l'action qui les compense (texte affiché tel quel).
CREATE TABLE roblox_actions (
  id INTEGER PRIMARY KEY,
  map_id INTEGER REFERENCES maps(id) ON DELETE SET NULL,
  user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  source TEXT NOT NULL DEFAULT 'web',       -- web | mcp | annulation
  action TEXT NOT NULL,                     -- code court (ex. place.publier)
  resume TEXT NOT NULL,                     -- phrase en français
  methode TEXT NOT NULL,
  chemin TEXT NOT NULL,                     -- chemin sous https://apis.roblox.com
  corps TEXT,                               -- corps envoyé, tronqué (ou masqué s'il est sensible)
  permission TEXT NOT NULL,                 -- permission Open Cloud utilisée
  annulation TEXT,                          -- JSON : appel inverse { methode, chemin, corps, permission, resume }
  compense TEXT,                            -- action qui compense, quand l'appel ne peut pas être défait
  statut TEXT NOT NULL DEFAULT 'envoyee',   -- envoyee | faite | echouee | annulee
  http INTEGER,
  reponse TEXT,
  erreur TEXT,
  annule_par INTEGER REFERENCES roblox_actions(id) ON DELETE SET NULL,
  at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX idx_roblox_actions ON roblox_actions(map_id, id);
