-- 模型 API 不能分享。以前由管理员开放的，网关启动时各复制一份给用的人（密钥要重新加密，这里做不到），api_grants 之后不再使用。
-- “不支持工具”以前会记错：工具的说明少写了一项，有的 API 因此拒绝，被当成模型不支持。全部清掉，用到时重新判断。
UPDATE scopes SET head = head + 1 WHERE kind = 'user' AND id IN (SELECT owner_id FROM apis WHERE models @> '[{"tools": false}]');
UPDATE apis a SET rev = s.head, models = (SELECT jsonb_agg(CASE WHEN m->'tools' = 'false' THEN m - 'tools' ELSE m END ORDER BY n)
                                          FROM jsonb_array_elements(a.models) WITH ORDINALITY x (m, n))
FROM scopes s WHERE s.kind = 'user' AND s.id = a.owner_id AND a.models @> '[{"tools": false}]';
