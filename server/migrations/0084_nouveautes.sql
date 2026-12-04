-- #885 : consentement aux nouveautés de POP Forge (prospection par e-mail), séparé de la liste d'attente.
-- Une ligne par adresse ; le retrait supprime la ligne. `token` sert au lien de désinscription de chaque envoi : il est
-- gardé tel quel (et non haché) pour pouvoir écrire ce lien dans chaque e-mail ; il ne donne que le droit de se désinscrire.
CREATE TABLE news_consents (
  id INTEGER PRIMARY KEY,
  email TEXT NOT NULL UNIQUE COLLATE NOCASE,
  lang TEXT NOT NULL DEFAULT 'fr',
  text_version TEXT NOT NULL,
  source TEXT NOT NULL DEFAULT 'liste_attente',
  token TEXT NOT NULL UNIQUE,
  consented_at TEXT NOT NULL DEFAULT (datetime('now'))
);
