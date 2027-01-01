-- 组件市场（X9 X10 X11 X12，以及 V7 的举报）。
-- components 记录管理员停用状态与外部导入的原作者/来源；停用后所有地方停止运行，内容不丢，可恢复。
ALTER TABLE components ADD COLUMN disabled_at BIGINT;
ALTER TABLE components ADD COLUMN disabled_by TEXT REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE components ADD COLUMN disabled_reason TEXT;
ALTER TABLE components ADD COLUMN origin_author TEXT;
ALTER TABLE components ADD COLUMN origin_source TEXT;

-- 上架到本站市场的条目：同一组件一行。下架后已在用的继续能用，会看到状态说明。
CREATE TABLE market_listings (
  component_id TEXT PRIMARY KEY REFERENCES components(id),
  version BIGINT NOT NULL,
  category TEXT NOT NULL,
  search_text TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'listed' CHECK (state IN ('listed', 'unlisted')),
  summary TEXT NOT NULL DEFAULT '',
  listed_at BIGINT NOT NULL,
  updated_at BIGINT NOT NULL,
  unlisted_at BIGINT
);
CREATE INDEX market_listings_browse ON market_listings (state, category, updated_at DESC, component_id);
CREATE INDEX market_listings_updated ON market_listings (state, updated_at DESC, component_id);

-- 市场截图：文件本体存在 platform::Files 里，和聊天附件分开。
CREATE TABLE market_shots (
  id TEXT PRIMARY KEY,
  component_id TEXT NOT NULL REFERENCES components(id) ON DELETE CASCADE,
  blob TEXT NOT NULL,
  mime TEXT NOT NULL,
  size BIGINT NOT NULL,
  sort BIGINT NOT NULL,
  created_at BIGINT NOT NULL
);
CREATE INDEX market_shots_component ON market_shots (component_id, sort, id);

-- 添加的外部市场索引（普通 JSON 文件）。
CREATE TABLE market_indexes (
  id TEXT PRIMARY KEY,
  url TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL DEFAULT '',
  added_by TEXT REFERENCES users(id) ON DELETE SET NULL,
  created_at BIGINT NOT NULL
);

-- 举报记录（V7、X12）：用户举报，管理员查看并处理。
CREATE TABLE market_reports (
  id TEXT PRIMARY KEY,
  component_id TEXT NOT NULL REFERENCES components(id) ON DELETE CASCADE,
  reporter_id TEXT REFERENCES users(id) ON DELETE SET NULL,
  reason TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'dismissed', 'actioned')),
  resolution TEXT,
  handled_by TEXT REFERENCES users(id) ON DELETE SET NULL,
  created_at BIGINT NOT NULL,
  handled_at BIGINT
);
CREATE INDEX market_reports_state ON market_reports (state, created_at DESC, id);
CREATE INDEX market_reports_component ON market_reports (component_id, created_at DESC, id);
