-- 分享的是电脑，不是 Bot：好友用上面的程序建自己的 Bot。主人和对方各看得到一份，所以有两个版本号。bot_shares 从这里起不再使用。
CREATE TABLE machine_shares (
  machine_id TEXT NOT NULL REFERENCES machines(id), user_id TEXT NOT NULL REFERENCES users(id), owner_id TEXT NOT NULL REFERENCES users(id),
  harnesses JSONB NOT NULL,                     -- 可用的程序的编号
  level TEXT NOT NULL CHECK (level IN ('workspace','folders','commands')),
  folders JSONB NOT NULL DEFAULT '[]',          -- [{path, write}]
  show_quota BOOLEAN NOT NULL DEFAULT false,
  created_at BIGINT NOT NULL, revoked_at BIGINT, owner_rev BIGINT NOT NULL, user_rev BIGINT NOT NULL, PRIMARY KEY (machine_id, user_id)
);
CREATE INDEX machine_shares_user ON machine_shares (user_id);
CREATE INDEX machine_shares_owner ON machine_shares (owner_id);
-- lent：在别人的电脑上，所以没有工作目录和账户可选。guests：好友可以临时聊。
ALTER TABLE bots ADD COLUMN lent BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE bots ADD COLUMN guests BOOLEAN NOT NULL DEFAULT true;
-- 和好友的 Bot 临时聊的聊天，到这个时间就清空。
ALTER TABLE chats ADD COLUMN guest_until BIGINT;
CREATE INDEX chats_guest ON chats (guest_until) WHERE guest_until IS NOT NULL AND erased_at IS NULL;
