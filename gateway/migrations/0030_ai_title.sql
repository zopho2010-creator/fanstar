-- 话题的名字从哪来：'said' 取自第一句话，'ai' 由模型概括，空是人起的，不再自动改。
ALTER TABLE chats ADD COLUMN title_by TEXT CHECK (title_by IN ('said','ai'));
-- 和 Bot 最初的那个聊天也是一个话题：以前没有名字，先取自第一句话。
UPDATE chats c SET title = t.title, title_by = 'said', rev = s.head
FROM scopes s, (
  SELECT DISTINCT ON (m.chat_id) m.chat_id, btrim(left(split_part(btrim(p->>'text', E' \n\r\t'), E'\n', 1), 20)) AS title
  FROM messages m, jsonb_array_elements(m.parts) p
  WHERE m.sender_kind = 'user' AND m.recalled_at IS NULL AND p->>'kind' = 'text' AND btrim(p->>'text', E' \n\r\t') <> ''
  ORDER BY m.chat_id, m.seq
) t
WHERE s.kind = 'chat' AND s.id = c.id AND t.chat_id = c.id AND c.kind = 'direct' AND c.title IS NULL AND c.guest_until IS NULL
  AND EXISTS (SELECT 1 FROM chat_members m WHERE m.chat_id = c.id AND m.actor_kind = 'bot');
