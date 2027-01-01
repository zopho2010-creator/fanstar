-- 记忆。scope 和 place_id 说明谁能用：chat 是群里所有成员，bot 是一个 Bot，user 是一个人（只在他和自己 Bot 的私聊里）。
CREATE TABLE memories (
  id TEXT PRIMARY KEY, scope TEXT NOT NULL, place_id TEXT NOT NULL,
  owner_id TEXT NOT NULL REFERENCES users(id),  -- 算在谁的 5000 条里；bot 和 user 的只有这个人看得到
  text TEXT NOT NULL, hash TEXT NOT NULL,       -- 密钥已经遮住；hash 用来认出相同的内容
  always BOOLEAN NOT NULL DEFAULT false,
  pending BOOLEAN NOT NULL DEFAULT false,       -- Bot 提的“关于用户”，等本人确认，确认前不用
  decided_by TEXT, decided_at BIGINT,           -- 有值的是“决定”
  void_at BIGINT, void_by TEXT, replaced_by TEXT REFERENCES memories(id),  -- 被推翻的决定，留着给人看，不再带给 Bot
  by_kind TEXT NOT NULL, by_id TEXT NOT NULL, source JSONB NOT NULL DEFAULT '{}',  -- 来自哪条消息、哪次运行或哪个文件
  created_at BIGINT NOT NULL, updated_at BIGINT NOT NULL, deleted BOOLEAN NOT NULL DEFAULT false, rev BIGINT NOT NULL
);
CREATE UNIQUE INDEX memories_same ON memories (scope, place_id, hash) WHERE NOT deleted AND void_at IS NULL;
CREATE INDEX memories_place ON memories (scope, place_id, rev);
CREATE INDEX memories_owner ON memories (owner_id, rev);
CREATE TABLE memory_mutes (                     -- 这条记忆不带给这个 Bot
  memory_id TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE, bot_id TEXT NOT NULL, PRIMARY KEY (memory_id, bot_id)
);
CREATE TABLE memory_uses (                      -- 哪次运行带了哪几条
  run_id TEXT NOT NULL, memory_id TEXT NOT NULL REFERENCES memories(id), chat_id TEXT NOT NULL REFERENCES chats(id), used_at BIGINT NOT NULL, rev BIGINT NOT NULL,
  PRIMARY KEY (run_id, memory_id)
);
CREATE INDEX memory_uses_rev ON memory_uses (chat_id, rev);
ALTER TABLE groups ADD COLUMN goal TEXT NOT NULL DEFAULT '';   -- 群的目标，写在“关于”里，也告诉新来的
