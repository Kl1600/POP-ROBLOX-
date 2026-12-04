-- #932 : connexion avec Google. Identifiant Google (« sub ») du compte, une fois relié.
ALTER TABLE users ADD COLUMN google_sub TEXT;
CREATE UNIQUE INDEX IF NOT EXISTS users_google_sub ON users(google_sub) WHERE google_sub IS NOT NULL;
