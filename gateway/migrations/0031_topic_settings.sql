-- 上下文用到百分之几时自动压缩；空：跟着 Bot 的默认，Bot 也没设就是 95。
ALTER TABLE bots ADD COLUMN compact_at SMALLINT CHECK (compact_at BETWEEN 50 AND 95);
ALTER TABLE chat_bots ADD COLUMN compact_at SMALLINT CHECK (compact_at BETWEEN 50 AND 95);
-- 电脑上的程序报上来的命令和 Skill；空：还没报过。
ALTER TABLE bots ADD COLUMN commands JSONB;

-- 模型和推理强度改成每个话题各自一份，空就是跟着 Bot 的默认。以前私聊里存的是默认值的副本，去掉；
-- 群里没单独选过、却和默认不同的，是那段上下文开始时的模型，记成单独选过，免得更新后突然换掉。
UPDATE scopes SET head = head + 1 WHERE kind = 'chat' AND id IN (SELECT chat_id FROM chat_bots);
UPDATE chat_bots c SET rev = s.head,
  model = CASE WHEN h.kind = 'direct' THEN nullif(c.model, b.model)
               WHEN c.model IS NULL AND b.model IS NOT NULL AND x.model <> b.model THEN x.model ELSE c.model END,
  effort = CASE WHEN h.kind = 'direct' THEN nullif(c.effort, b.effort)
                WHEN c.effort IS NULL AND b.effort IS NOT NULL AND x.effort <> b.effort THEN x.effort ELSE c.effort END
FROM bots b, chats h, sessions x, scopes s
WHERE b.id = c.bot_id AND h.id = c.chat_id AND x.id = c.session_id AND s.kind = 'chat' AND s.id = c.chat_id;
-- 0030 起的名字也要让已经打开过的页面收到。
UPDATE chats c SET rev = s.head FROM scopes s WHERE s.kind = 'chat' AND s.id = c.id AND c.title_by IS NOT NULL;
