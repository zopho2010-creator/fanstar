-- Bot 的提议多了三种：发到其他聊天、创建群聊、修改 Bot。about 是它关于什么，what 是要做的事；交给别的 Bot 的仍然用 to_bot 和 note。
ALTER TABLE proposals ALTER COLUMN to_bot DROP NOT NULL,
  ADD COLUMN kind TEXT NOT NULL DEFAULT 'handover' CHECK (kind IN ('handover', 'message', 'group', 'bot')),
  ADD COLUMN about TEXT NOT NULL DEFAULT '',
  ADD COLUMN what JSONB;
-- 一次回复可以提议几件事，同一件事以最后一次为准。
DROP INDEX proposals_run;
CREATE UNIQUE INDEX proposals_about ON proposals (run_id, kind, about);
