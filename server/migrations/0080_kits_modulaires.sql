-- Kits modulaires de Fortnite (#817) : les pièces de construction d'un set, par rôle (mur, sol, escalier, étage
-- d'immeuble…). La taille et le statut de validation de chaque pièce viennent du catalogue (fortnite_assets, #815).
CREATE TABLE fortnite_kit_pieces (
  kit TEXT NOT NULL,                -- nom du kit (ArtDeco_Bank, HLOD_City…)
  role TEXT NOT NULL,               -- mur, mur-porte, porte, fenetre, sol, plafond, escalier, escalier-large, garde-corps, etage-bas, etage-milieu, toit
  style TEXT NOT NULL DEFAULT '',   -- variante d'un même rôle (immeubles : Brick, Deco, Sand)
  class TEXT NOT NULL,              -- classe de la pièce, avec _C (voir fortnite_assets.class)
  rank INTEGER NOT NULL DEFAULT 0,  -- ordre de préférence : la première pièce d'un rôle est celle que l'on pose
  PRIMARY KEY (kit, role, style, class)
);
