-- Only a Bot is archived (`bots.archived_at`); its chat leaves the list with it. People and groups never are.
ALTER TABLE chat_prefs DROP COLUMN archived;
