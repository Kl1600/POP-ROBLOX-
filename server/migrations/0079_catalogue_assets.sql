-- Catalogue des assets de Fortnite (#815) : les props et pièces de construction de la galerie Fortnite qu'une IA peut
-- poser, avec leur taille, leur catégorie d'habillage et ce que l'envoi en session en a dit. Commun à tous les studios
-- (ce sont les assets de Fortnite) ; seuls le serveur (graine d'Escape) et les relais (scan, validation) l'écrivent.
CREATE TABLE fortnite_assets (
  id INTEGER PRIMARY KEY,
  class TEXT NOT NULL UNIQUE,               -- chemin complet de la classe, avec _C
  name TEXT NOT NULL,                       -- nom court (fin du chemin, sans _C)
  set_name TEXT NOT NULL DEFAULT '',        -- set ou thème (ArtDeco_Bank, Helios…)
  category TEXT NOT NULL DEFAULT '',        -- catégorie d'habillage ('' : pas encore classé)
  flags TEXT NOT NULL DEFAULT '',           -- face_avant, pivot, pose_par_origine, sans_collision, modulaire (séparés par des virgules)
  size_x REAL, size_y REAL, size_z REAL,    -- taille en cm, sans rotation, échelle 1
  bounds TEXT,                              -- bornes autour du pivot : JSON {"min": [x, y, z], "max": [x, y, z]}
  body TEXT,                                -- taille du corps d'une lumière posée par son pivot : JSON [largeur, hauteur]
  status TEXT NOT NULL DEFAULT 'inconnu' CHECK (status IN ('verifie', 'refuse', 'inconnu')),
  checked_at TEXT,                          -- date de la dernière validation par un envoi en session
  uefn_version TEXT,                        -- version d'UEFN de ce scan ou de cette validation
  query TEXT NOT NULL DEFAULT '',           -- mot cherché qui a trouvé l'asset
  thumb_key TEXT,                           -- vignette dans le stockage objet
  source TEXT NOT NULL DEFAULT 'scan',      -- escape (graine) ou scan
  created_at TEXT NOT NULL DEFAULT (datetime('now')),
  updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX fortnite_assets_category ON fortnite_assets (category, status);
