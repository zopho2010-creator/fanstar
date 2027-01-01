-- 聊天右边的插件桌面：放哪些大家一样（placements），怎么摆各人自己定。
-- desk：[{id, size}]，按先后排；没有写进来的排在最后，用默认大小。
ALTER TABLE chat_prefs ADD COLUMN desk JSONB;

-- “关于”“文件”不再是插件。所有聊天都有待办和相册；有 Bot 的聊天和群最上面有“状态”。
UPDATE scopes SET head = head + 1 WHERE kind = 'chat';
UPDATE placements p SET removed_at = (extract(epoch FROM now()) * 1000)::bigint, rev = s.head
FROM scopes s WHERE s.kind = 'chat' AND s.id = p.chat_id AND p.component_id IN ('c_about', 'c_files') AND p.removed_at IS NULL;
UPDATE placements p SET sort = 0, rev = s.head FROM scopes s WHERE s.kind = 'chat' AND s.id = p.chat_id AND p.component_id = 'c_status';
INSERT INTO placements (id, chat_id, component_id, version, sort, created_at, items_rev, rev)
SELECT 'w_' || left(md5(c.id || d.component || 'desk'), 26), c.id, d.component, v.version, d.sort, c.created_at, s.head, s.head
FROM chats c JOIN scopes s ON s.kind = 'chat' AND s.id = c.id
JOIN (VALUES ('c_status', 0), ('c_todo', 1000), ('c_album', 1001)) d(component, sort)
  ON d.component <> 'c_status' OR c.kind = 'group' OR EXISTS (SELECT 1 FROM chat_members m WHERE m.chat_id = c.id AND m.actor_kind = 'bot')
JOIN LATERAL (SELECT max(version) AS version FROM component_versions WHERE component_id = d.component) v ON v.version IS NOT NULL
WHERE NOT EXISTS (SELECT 1 FROM placements p WHERE p.chat_id = c.id AND p.component_id = d.component);
