-- Brief de style et plan validé (#816) : avant de construire, l'IA lit le brief de la map (expérience, thème, kit,
-- palette, ambiance, interdits, images de référence) et ne pose le blockout que d'après un plan que l'humain a validé.
CREATE TABLE style_briefs (
  map_id INTEGER PRIMARY KEY REFERENCES maps(id) ON DELETE CASCADE,
  experience TEXT NOT NULL DEFAULT '',    -- l'expérience en entrant, en une phrase
  theme TEXT NOT NULL DEFAULT '',
  kit_main TEXT NOT NULL DEFAULT '',      -- set ou kit Fortnite principal
  kit_second TEXT NOT NULL DEFAULT '',    -- au plus un secondaire
  palette TEXT NOT NULL DEFAULT '[]',     -- 3 à 5 couleurs #RRGGBB (JSON)
  ambiance TEXT NOT NULL DEFAULT '',      -- heure, lumière
  forbidden TEXT NOT NULL DEFAULT '[]',   -- interdits (JSON)
  updated_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
-- Images de référence fournies par l'humain (2 à 6), dans le stockage objet.
CREATE TABLE style_refs (
  id INTEGER PRIMARY KEY,
  map_id INTEGER NOT NULL REFERENCES maps(id) ON DELETE CASCADE,
  key TEXT NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX style_refs_map ON style_refs(map_id);
-- Usage d'une zone du plan (place, jardin, rue…) et repère (landmark).
ALTER TABLE plan_objects ADD COLUMN usage TEXT NOT NULL DEFAULT '';
ALTER TABLE plan_objects ADD COLUMN landmark INTEGER NOT NULL DEFAULT 0;
-- Versions du plan validées par un humain (empreinte des étages et des objets).
CREATE TABLE plan_validations (
  id INTEGER PRIMARY KEY,
  map_id INTEGER NOT NULL REFERENCES maps(id) ON DELETE CASCADE,
  version TEXT NOT NULL,
  validated_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  validated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX plan_validations_map ON plan_validations(map_id, id);
