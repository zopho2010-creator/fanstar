-- 留言助手（图 60）：主人选一个 Bot 接待好友，对方停下后把内容整理给主人。取代每个 Bot 的“好友临时聊天”，bots.guests 不再使用。
-- friends：哪些好友能用，空是全部。topic_id：发给主人的留言放在这个话题里。
CREATE TABLE assistants (
    user_id TEXT PRIMARY KEY REFERENCES users(id),
    bot_id TEXT REFERENCES bots(id),
    enabled BOOLEAN NOT NULL DEFAULT false,
    friends JSONB,
    status TEXT NOT NULL DEFAULT '',
    topic_id TEXT REFERENCES chats(id)
);
-- 已经转达到第几条。以前的临时聊天不补发。
ALTER TABLE chats ADD COLUMN told_seq BIGINT NOT NULL DEFAULT 0;
UPDATE chats SET told_seq = last_seq WHERE guest_until IS NOT NULL;
-- letter：不是谁发的消息，是整理一段留言。
ALTER TABLE inbox DROP CONSTRAINT inbox_via_check;
ALTER TABLE inbox ADD CONSTRAINT inbox_via_check CHECK (via IN ('user','relay','summary','background','letter'));
