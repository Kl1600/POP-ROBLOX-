-- #677 : signal « mise en avant dans Discover », déduit des joueurs heure par heure des 3 premiers jours (API officielle).
-- Gardé après la purge de fn_hourly (9 jours) pour que l'IA puisse apprendre dessus.
CREATE TABLE fn_discover (
  code TEXT PRIMARY KEY,
  saut REAL,          -- plus grand bond d'une heure à l'autre (logarithme du rapport)
  pic REAL,           -- pic de joueurs face à la médiane (logarithme du rapport)
  heures INTEGER NOT NULL DEFAULT 0,
  mesure_at TEXT NOT NULL DEFAULT (datetime('now'))
);
