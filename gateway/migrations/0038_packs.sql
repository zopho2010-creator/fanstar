-- 能力包只装 Skill 和 MCP（图 58）。原来由能力包给的限制改由操作权限决定：受限的 Bot 继续受限。
UPDATE bots SET permission = 'read' WHERE pack_id = 'pk_review' OR pack_id IN (SELECT id FROM packs WHERE may = 'look');
UPDATE bots SET permission = 'ask' WHERE permission IN ('edits', 'full') AND pack_id IN (SELECT id FROM packs WHERE may = 'ask');
UPDATE chat_bots c SET permission = b.permission FROM bots b
 WHERE b.id = c.bot_id AND c.permission IS NOT NULL
   AND (b.pack_id = 'pk_review' OR b.pack_id IN (SELECT id FROM packs WHERE may IN ('look', 'ask')))
   AND array_position(ARRAY['read', 'ask', 'edits', 'full'], c.permission) > array_position(ARRAY['read', 'ask', 'edits', 'full'], b.permission);
-- 内置的“电脑默认”“开发”“审查”取消。
UPDATE bots SET pack_id = NULL WHERE pack_id IN ('pk_default', 'pk_dev', 'pk_review');
-- packs 的 about、may、docs、rules、checks 不再使用，保留在表里。
