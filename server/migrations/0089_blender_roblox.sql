-- Blender → Roblox : modèle de la galerie Blender envoyé sur Roblox par l'Assets API.
CREATE TABLE blender_roblox (
  galerie_id TEXT NOT NULL,                 -- dossier du modèle dans la galerie Blender (link/src/galerie.rs)
  map_id INTEGER NOT NULL REFERENCES maps(id) ON DELETE CASCADE,
  nom TEXT NOT NULL,
  asset_id INTEGER NOT NULL,                -- asset Roblox de type Model
  moderation TEXT NOT NULL DEFAULT '',      -- moderationResult.moderationState (Approved, Reviewing, Rejected…)
  textures TEXT NOT NULL DEFAULT '{}',      -- { "T_Bois.png": id de l'asset Image }
  texture TEXT,                             -- rbxassetid:// de la texture de couleur posée à l'insertion
  attendu TEXT,                             -- taille attendue en studs [X, Y (haut), Z]
  journal INTEGER,                          -- ligne de roblox_actions de l'envoi du modèle
  at TEXT NOT NULL DEFAULT (datetime('now')),
  PRIMARY KEY (map_id, galerie_id)
);
CREATE INDEX idx_blender_roblox_asset ON blender_roblox(asset_id);
