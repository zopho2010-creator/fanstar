-- 和一个 Bot 可以有几个话题。话题也是一个聊天：成员一样，消息、上下文和未读各自分开；插件只放在原来的聊天里。
-- parent_id：原来的聊天，direct_key 只有它有。from_chat、from_seq：从哪个聊天的哪条消息分出来的，空白开始的没有。
ALTER TABLE chats ADD COLUMN parent_id TEXT REFERENCES chats(id);
ALTER TABLE chats ADD COLUMN from_chat TEXT REFERENCES chats(id);
ALTER TABLE chats ADD COLUMN from_seq BIGINT;
-- 话题删除后内容也清掉，这里记清掉的时间。
ALTER TABLE chats ADD COLUMN erased_at BIGINT;
CREATE INDEX chats_parent ON chats (parent_id) WHERE parent_id IS NOT NULL;
