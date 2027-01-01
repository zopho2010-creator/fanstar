-- 侧栏和组件。内容属于“某个聊天里的那一份组件”（placement），不属于组件本身。
CREATE TABLE bundles (                          -- 说明和网页代码，按内容的哈希存，存了就不改
  hash TEXT PRIMARY KEY, manifest JSONB NOT NULL, html TEXT NOT NULL, created_at BIGINT NOT NULL
);
CREATE TABLE components (                       -- 没有作者的是繁星自带的
  id TEXT PRIMARY KEY, author_id TEXT REFERENCES users(id), origin_id TEXT REFERENCES components(id), created_at BIGINT NOT NULL
);
CREATE TABLE component_versions (
  component_id TEXT NOT NULL REFERENCES components(id), version BIGINT NOT NULL, hash TEXT NOT NULL REFERENCES bundles(hash),
  created_at BIGINT NOT NULL, PRIMARY KEY (component_id, version)
);
CREATE INDEX component_versions_hash ON component_versions (hash);
CREATE TABLE library (                          -- 我的组件
  user_id TEXT NOT NULL REFERENCES users(id), component_id TEXT NOT NULL REFERENCES components(id), version BIGINT NOT NULL,
  from_id TEXT, created_at BIGINT NOT NULL, PRIMARY KEY (user_id, component_id)
);
CREATE TABLE drafts (                           -- Bot 做的、还没收下的组件；只有提出的人看得到
  id TEXT PRIMARY KEY, chat_id TEXT NOT NULL REFERENCES chats(id), user_id TEXT NOT NULL REFERENCES users(id), bot_id TEXT NOT NULL, run_id TEXT NOT NULL,
  component_id TEXT REFERENCES components(id), hash TEXT NOT NULL REFERENCES bundles(hash), created_at BIGINT NOT NULL, rev BIGINT NOT NULL
);
CREATE INDEX drafts_rev ON drafts (chat_id, rev);
CREATE TABLE placements (
  id TEXT PRIMARY KEY, chat_id TEXT NOT NULL REFERENCES chats(id), component_id TEXT NOT NULL REFERENCES components(id), version BIGINT NOT NULL,
  sort BIGINT NOT NULL, placed_by TEXT, created_at BIGINT NOT NULL, removed_at BIGINT, counts JSONB NOT NULL DEFAULT '[]', bytes BIGINT NOT NULL DEFAULT 0,
  items_rev BIGINT NOT NULL DEFAULT 0,
  snapshot JSONB,                               -- 内容格式变之前的样子，退回旧版本时用
  rev BIGINT NOT NULL
);
CREATE INDEX placements_rev ON placements (chat_id, rev);
CREATE INDEX placements_component ON placements (component_id);
CREATE TABLE items (                            -- change_id：最后一次改它的是哪次改动，撤销时用来判断后来有没有别人动过
  placement_id TEXT NOT NULL REFERENCES placements(id), collection TEXT NOT NULL, id TEXT NOT NULL, body JSONB NOT NULL, by_kind TEXT NOT NULL, by_id TEXT NOT NULL,
  created_at BIGINT NOT NULL, updated_at BIGINT NOT NULL, deleted BOOLEAN NOT NULL DEFAULT false, remind_at BIGINT, change_id TEXT NOT NULL, rev BIGINT NOT NULL,
  PRIMARY KEY (placement_id, collection, id)
);
CREATE INDEX items_rev ON items (placement_id, rev);
CREATE INDEX items_remind ON items (remind_at) WHERE remind_at IS NOT NULL;
CREATE TABLE item_changes (                     -- 一次改动；保留 30 天
  id TEXT PRIMARY KEY, chat_id TEXT NOT NULL REFERENCES chats(id), placement_id TEXT NOT NULL REFERENCES placements(id), run_id TEXT, by_kind TEXT NOT NULL, by_id TEXT NOT NULL,
  added BIGINT NOT NULL, changed BIGINT NOT NULL, removed BIGINT NOT NULL, undone BOOLEAN NOT NULL DEFAULT false, created_at BIGINT NOT NULL, rev BIGINT NOT NULL
);
CREATE INDEX item_changes_rev ON item_changes (chat_id, rev);
CREATE INDEX item_changes_of ON item_changes (placement_id, created_at);
CREATE TABLE item_history (                     -- 改动之前的样子；before 为空表示那时还没有这一项
  change_id TEXT NOT NULL REFERENCES item_changes(id) ON DELETE CASCADE, collection TEXT NOT NULL, id TEXT NOT NULL, before JSONB, PRIMARY KEY (change_id, collection, id)
);
ALTER TABLE groups ADD COLUMN panel_locked BOOLEAN NOT NULL DEFAULT false;   -- 只有群主能管理组件
ALTER TABLE files ADD COLUMN kept BOOLEAN NOT NULL DEFAULT false;            -- 组件的内容里用着，虽然不在任何消息里

-- 已有的聊天也从自带的组件开始，和新建的一样。
INSERT INTO components (id, created_at) SELECT id, 0 FROM unnest(ARRAY['c_todo', 'c_album', 'c_status', 'c_files', 'c_about']) id;
UPDATE scopes SET head = head + 1 WHERE kind = 'chat';
INSERT INTO placements (id, chat_id, component_id, version, sort, created_at, items_rev, rev)
SELECT 'w_' || left(md5(c.id || d.component), 26), c.id, d.component, 1, d.sort, c.created_at, s.head, s.head
FROM chats c JOIN scopes s ON s.kind = 'chat' AND s.id = c.id
CROSS JOIN LATERAL (SELECT EXISTS (SELECT 1 FROM chat_members m WHERE m.chat_id = c.id AND m.actor_kind = 'bot') AS bot) b
JOIN (VALUES ('group', 'c_todo', 1), ('group', 'c_album', 2), ('group', 'c_files', 3), ('group', 'c_about', 4),
             ('bot', 'c_status', 1), ('bot', 'c_files', 2), ('user', 'c_todo', 1), ('user', 'c_album', 2)) d(place, component, sort)
  ON d.place = CASE WHEN c.kind = 'group' THEN 'group' WHEN b.bot THEN 'bot' ELSE 'user' END;
