-- 主人可以让别人看到这个 Bot 的剩余额度：分享给好友时按人设，群里按这个群设。默认不给看。
ALTER TABLE bot_shares ADD COLUMN show_quota BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE chat_bots ADD COLUMN show_quota BOOLEAN NOT NULL DEFAULT false;
