-- #72 : chaque entraînement garde deux modèles (régression logistique et arbres) ; seul le plus précis sur des maps
-- jamais vues est utilisé.
ALTER TABLE ia_models ADD COLUMN kind TEXT NOT NULL DEFAULT 'logistique';
ALTER TABLE ia_models ADD COLUMN used INTEGER NOT NULL DEFAULT 1;
