-- 和 Bot 长期合作需要的东西。
ALTER TABLE sessions ADD COLUMN seen_panel BIGINT NOT NULL DEFAULT 0;        -- 侧栏的样子已经告诉它到哪个版本
CREATE TABLE task_links (                       -- 哪条消息让哪个 Bot 做或验收哪个任务
  message_id TEXT NOT NULL, bot_id TEXT NOT NULL REFERENCES bots(id), chat_id TEXT NOT NULL REFERENCES chats(id),
  placement_id TEXT NOT NULL REFERENCES placements(id) ON DELETE CASCADE, item_id TEXT NOT NULL,
  role TEXT NOT NULL CHECK (role IN ('work', 'review')),
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'cut', 'closed')),   -- cut：为了先回答别的停了一下，下次接着
  created_at BIGINT NOT NULL,
  PRIMARY KEY (message_id, bot_id, item_id)
);
CREATE INDEX task_links_item ON task_links (placement_id, item_id);
CREATE INDEX task_links_open ON task_links (chat_id, bot_id) WHERE state <> 'closed';
