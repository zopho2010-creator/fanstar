-- Bot 自己用 Git 新建的分支，是在哪个聊天里建的。repo 是仓库在那台电脑上的位置，同一仓库的各个工作目录相同。
CREATE TABLE made_branches (
  machine_id TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE, repo TEXT NOT NULL, name TEXT NOT NULL,
  chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE, bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
  made_at BIGINT NOT NULL, PRIMARY KEY (machine_id, repo, name)
);
CREATE INDEX made_branches_chat ON made_branches (chat_id);
