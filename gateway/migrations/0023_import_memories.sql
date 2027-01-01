-- 导入程序以前的记忆：一次导入一行，留着给人看结果、加回和撤销。
CREATE TABLE memory_imports (
  id TEXT PRIMARY KEY, owner_id TEXT NOT NULL REFERENCES users(id), machine_id TEXT NOT NULL, harness TEXT NOT NULL,
  bot_id TEXT NOT NULL,                     -- 项目里的内容存到哪个 Bot
  state TEXT NOT NULL DEFAULT 'working',    -- working、done、failed 或 undone
  note TEXT NOT NULL DEFAULT '',            -- 为什么没有成功
  read JSONB NOT NULL DEFAULT '[]',         -- 读过的笔记的指纹，下次不再读
  saved JSONB NOT NULL DEFAULT '[]',        -- 存成了哪几条记忆：id 和 to
  skipped JSONB NOT NULL DEFAULT '[]',      -- 没有导入的：to、text、why，加回以后有 id
  created_at BIGINT NOT NULL, touched_at BIGINT NOT NULL  -- 正在跟进的网关一直更新它
);
CREATE UNIQUE INDEX memory_imports_working ON memory_imports (owner_id, machine_id, harness) WHERE state = 'working';
CREATE INDEX memory_imports_owner ON memory_imports (owner_id, machine_id, harness, created_at);
