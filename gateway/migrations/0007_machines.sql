-- 电脑端自己的更新，一台电脑多个账户，导入电脑上已有的会话。
ALTER TABLE machines
  ADD COLUMN build TEXT NOT NULL DEFAULT '',   -- 电脑端程序的 SHA-256，用来比较有没有新的
  ADD COLUMN host_update JSONB;                -- 它自己更新到哪一步
ALTER TABLE bots ADD COLUMN account TEXT;      -- 用这台电脑上哪个账户；空：电脑自己的登录
ALTER TABLE sessions
  ADD COLUMN carry TEXT;                       -- 从别家导入：第一条消息前面带上以前的内容
CREATE INDEX sessions_native ON sessions (machine_id, harness, native_id) WHERE native_id IS NOT NULL;
