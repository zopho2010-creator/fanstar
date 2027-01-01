-- 导出自己的数据：后台打包，每人最多一份；做好后只有本人能下载，过期就删。
CREATE TABLE exports (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL UNIQUE REFERENCES users(id),
  state TEXT NOT NULL CHECK (state IN ('waiting','ready','failed')), size BIGINT,
  tries INTEGER NOT NULL DEFAULT 0, leased_until BIGINT NOT NULL DEFAULT 0,       -- 哪份网关正在做；到期没做完，别的接手
  created_at BIGINT NOT NULL, expires_at BIGINT NOT NULL
);

-- 续期：换新密钥后，旧的再认十分钟，期间用旧的再要一次得到同一个新的
ALTER TABLE logins ADD COLUMN old_hash TEXT UNIQUE, ADD COLUMN old_until BIGINT NOT NULL DEFAULT 0, ADD COLUMN renewed BYTEA;
