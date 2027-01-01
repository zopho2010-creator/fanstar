-- 性格和职责合成一段人设，职责在前，内容不变。duty 从这里起只是名片上的那一行：人设的第一句，由网关写。
UPDATE bots SET persona = concat_ws(E'\n', nullif(duty, ''), nullif(persona, ''));
UPDATE bots SET duty = trim(left(coalesce(substring(persona from '^[^\n。！？!?]+'), ''), 60));
-- 打开着的页面也要知道。
UPDATE scopes SET head = head + 1 WHERE kind = 'user' AND id IN (SELECT owner_id FROM bots);
UPDATE bots b SET rev = s.head FROM scopes s WHERE s.kind = 'user' AND s.id = b.owner_id;
UPDATE scopes SET head = head + 1 WHERE kind = 'chat' AND id IN (SELECT chat_id FROM chat_members WHERE actor_kind = 'bot');
UPDATE chat_members m SET rev = s.head FROM scopes s WHERE s.kind = 'chat' AND s.id = m.chat_id AND m.actor_kind = 'bot';
-- 相处中形成的人设也是记忆：scope 是 persona，place_id 是这个 Bot。
