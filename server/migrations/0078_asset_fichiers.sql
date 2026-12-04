-- Bibliothèque de Forge (#779) : un asset a un titre donné par la personne, et peut être un dossier entier (mesh,
-- textures…). Ses fichiers, avec leur chemin relatif, sont ici ; un ancien asset n'a pas de ligne (son fichier est
-- assets.object_key). `recu` : octets déjà reçus par POP pendant l'envoi, en morceaux.
ALTER TABLE assets ADD COLUMN title TEXT NOT NULL DEFAULT '';
UPDATE assets SET title = name WHERE title = '';
CREATE TABLE asset_files (
  asset_id INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  n INTEGER NOT NULL,                       -- rang du fichier dans l'asset (0, 1, 2…)
  path TEXT NOT NULL,                       -- chemin relatif (ex. Arbre/textures/ecorce.png)
  object_key TEXT NOT NULL UNIQUE,
  size INTEGER NOT NULL,
  recu INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (asset_id, n)
);
