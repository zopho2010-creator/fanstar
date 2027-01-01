-- 称呼和个人偏好：只给自己的 Bot 看，由本人写，Bot 只能提议。
ALTER TABLE users ADD COLUMN call_name TEXT NOT NULL DEFAULT '', ADD COLUMN wishes TEXT NOT NULL DEFAULT '';
-- 记忆只属于一个 Bot：bot 是私聊里的；member 是一个群里的，place_id 是“群/Bot”，只有这个 Bot 和它的主人看得到。
-- user 和 intro 只剩下待确认的提议：前者加到个人偏好，后者加到群简介（groups.goal），归群主确认。chat 和 persona 不再使用。
UPDATE memories m SET scope = 'bot', always = true WHERE scope = 'persona' AND NOT deleted AND void_at IS NULL
  AND NOT EXISTS (SELECT 1 FROM memories o WHERE o.scope = 'bot' AND o.place_id = m.place_id AND o.hash = m.hash AND NOT o.deleted AND o.void_at IS NULL);
UPDATE memories m SET scope = 'member', place_id = m.place_id || '/' || m.by_id, owner_id = b.owner_id, pending = false, rev = 1
  FROM bots b WHERE m.scope = 'chat' AND m.by_kind = 'bot' AND b.id = m.by_id AND m.decided_at IS NULL AND NOT m.deleted AND m.void_at IS NULL;
UPDATE memories m SET scope = 'intro', owner_id = c.owner_id, pending = true, rev = 1
  FROM chats c WHERE m.scope = 'chat' AND c.id = m.place_id AND c.owner_id IS NOT NULL AND NOT m.deleted AND m.void_at IS NULL;
UPDATE memories SET pending = true WHERE scope = 'user' AND NOT deleted AND void_at IS NULL;
