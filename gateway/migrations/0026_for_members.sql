-- 群里的 Bot：操作权限对群成员同样适用。只有 Bot 的主人能打开，每个群分别设置，默认只对主人。
ALTER TABLE chat_bots ADD COLUMN for_members BOOLEAN NOT NULL DEFAULT false;
