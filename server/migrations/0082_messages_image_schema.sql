-- Un agent montre une image (capture de l'île ou image qu'il envoie) ou un schéma Mermaid à son humain (#758).
ALTER TABLE agent_messages ADD COLUMN image_key TEXT;
ALTER TABLE agent_messages ADD COLUMN schema_mermaid TEXT;
