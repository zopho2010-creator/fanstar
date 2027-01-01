-- 和一个 Bot 的几个话题里，点它那一行打开哪一个。记在原来的聊天那一行；为空就是原来的聊天。
ALTER TABLE chat_prefs ADD COLUMN main_id TEXT REFERENCES chats(id);
