-- Fin signalée par l'agent (#649) : end_session, ou sa tâche réservée passée à « fait » ou libérée. POP et Forge le
-- retirent du studio tout de suite ; tout appel MCP suivant efface la fin (l'agent a repris).
ALTER TABLE api_tokens ADD COLUMN fini_at TEXT;
