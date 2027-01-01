-- 答完以后还留在后台运行的任务：[{id, name, at}]。由它运行的那台电脑整份报告，结束后去掉。
ALTER TABLE sessions ADD COLUMN behind JSONB;
CREATE INDEX sessions_behind ON sessions (machine_id) WHERE behind IS NOT NULL;
