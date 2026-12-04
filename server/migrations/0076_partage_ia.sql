-- #683 : accord du studio pour que les chiffres privés d'une map (impressions, clics) servent, sans nom, à entraîner l'IA
-- de POP. Décoché par défaut ; qui et quand sont gardés.
ALTER TABLE maps ADD COLUMN ia_partage INTEGER NOT NULL DEFAULT 0;
ALTER TABLE maps ADD COLUMN ia_partage_par INTEGER REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE maps ADD COLUMN ia_partage_at TEXT;
