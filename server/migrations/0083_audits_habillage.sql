-- Audit d'habillage (#819) : le dernier résultat par map (zones conformes, manques, constats avec leur correction).
CREATE TABLE level_audits (
  id INTEGER PRIMARY KEY,
  map_id INTEGER NOT NULL REFERENCES maps(id) ON DELETE CASCADE,
  result TEXT NOT NULL,              -- JSON : zones, outside, score, ok
  ok INTEGER NOT NULL DEFAULT 0,
  score_ok INTEGER NOT NULL DEFAULT 0,
  score_total INTEGER NOT NULL DEFAULT 0,
  created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX level_audits_map ON level_audits(map_id, id);
