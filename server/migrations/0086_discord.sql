-- #945 : connexion avec Discord. Identifiant Discord du compte, une fois relié.
ALTER TABLE users ADD COLUMN discord_login_id TEXT;
CREATE UNIQUE INDEX IF NOT EXISTS users_discord_login_id ON users(discord_login_id) WHERE discord_login_id IS NOT NULL;
