-- Rester connecté (#536) : session longue (90 jours, prolongée à chaque utilisation) ou session du navigateur ;
-- jeton de reprise de Forge (gardé chiffré par Forge sur le PC) pour rouvrir la session même si la WebView perd
-- son cookie. Seule l'empreinte du jeton est gardée ici.
ALTER TABLE sessions ADD COLUMN remember INTEGER NOT NULL DEFAULT 1;
ALTER TABLE sessions ADD COLUMN resume_hash TEXT;
CREATE INDEX sessions_resume ON sessions(resume_hash);
