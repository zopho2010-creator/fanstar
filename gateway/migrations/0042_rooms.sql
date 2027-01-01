-- 群成员让 Bot 在沙箱里工作时，对话和看到哪里都单独记，主人的那份不受影响。
ALTER TABLE sessions ADD COLUMN room BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE chat_bots ADD COLUMN room_session_id TEXT REFERENCES sessions(id), ADD COLUMN room_seen_seq BIGINT NOT NULL DEFAULT 0;
