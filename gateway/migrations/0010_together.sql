-- 群里的分工、换一段上下文接着聊、交给别的 Bot。
ALTER TABLE chat_members ADD COLUMN duty TEXT;                 -- 群主给的职责，只在这个群里
ALTER TABLE chat_bots ADD COLUMN context_limit BIGINT;         -- 这个群里上下文用到多少就换一段新的；空的不限
ALTER TABLE sessions ADD COLUMN told_role TEXT;                -- 已经告诉它的设定（摘要）：变了就再说一次
ALTER TABLE sessions ADD COLUMN carry_from BIGINT;             -- 接着以前聊的：从这条消息起的内容要带上
ALTER TABLE groups ADD COLUMN repo TEXT;                       -- 不同电脑上的 Bot 通过这个 Git 仓库交换各自的分支
ALTER TABLE chat_bots ADD COLUMN repo TEXT;                    -- 主人同意推送到哪个仓库；群里换了地址要重新同意
ALTER TABLE chat_bots ADD COLUMN shared JSONB;                 -- 上一轮推送的结果
CREATE TABLE proposals (                                       -- Bot 提议把事情交给另一个 Bot，由人决定
  id TEXT PRIMARY KEY, chat_id TEXT NOT NULL REFERENCES chats(id), run_id TEXT NOT NULL REFERENCES runs(id),
  bot_id TEXT NOT NULL REFERENCES bots(id), to_bot TEXT NOT NULL REFERENCES bots(id), note TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'done', 'ignored')),
  created_at BIGINT NOT NULL, rev BIGINT NOT NULL
);
CREATE UNIQUE INDEX proposals_run ON proposals (run_id);
CREATE INDEX proposals_rev ON proposals (chat_id, rev);
