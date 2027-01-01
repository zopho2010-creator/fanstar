-- 模型 API，以及不需要电脑、由网关自己运行的 Bot。
CREATE TABLE apis (                             -- 属于主人的同步范围
  id TEXT PRIMARY KEY, owner_id TEXT NOT NULL REFERENCES users(id), name TEXT NOT NULL,
  protocol TEXT NOT NULL CHECK (protocol IN ('openai','anthropic')), base_url TEXT NOT NULL,
  key BYTEA NOT NULL,                           -- 加密过的；主密钥不在数据库里
  keyed_at BIGINT NOT NULL,                     -- 地址或密钥最近一次改动
  models JSONB NOT NULL DEFAULT '[]',           -- [{id, name, images, tools, context, output, typed}]，后几项知道才有
  chosen JSONB,                                 -- 只用这些模型的编号；空：全部
  enabled BOOLEAN NOT NULL DEFAULT true,
  problem TEXT, detail TEXT,                    -- 最近一次用它时出的错：bad_key、quota……；空：没有
  balance_from JSONB,                           -- 自己填的余额接口 {path, field, unit}
  balance JSONB,                                -- 最近读到的 {left, unit, at, path}；left 为空：不限
  client_id TEXT,                               -- 添加时网页或 APP 给的编号：重复发送不会加两个
  created_at BIGINT NOT NULL, deleted_at BIGINT, rev BIGINT NOT NULL, UNIQUE (owner_id, client_id)
);
CREATE TABLE api_grants (                       -- 管理员让某个用户用自己的 API；属于那个用户的同步范围
  api_id TEXT NOT NULL REFERENCES apis(id), user_id TEXT NOT NULL REFERENCES users(id),
  models JSONB,                                 -- 只能用这些；空：全部
  created_at BIGINT NOT NULL, revoked_at BIGINT, rev BIGINT NOT NULL, PRIMARY KEY (api_id, user_id)
);
CREATE INDEX api_grants_user ON api_grants (user_id);
CREATE TABLE api_usage (                        -- 用过一次 API 的运行一行；聊天删了也还在
  run_id TEXT PRIMARY KEY, api_id TEXT NOT NULL REFERENCES apis(id),
  payer_id TEXT NOT NULL, asked_by TEXT NOT NULL, bot_id TEXT NOT NULL, model TEXT NOT NULL,   -- payer：Bot 的主人
  input BIGINT, output BIGINT, cached BIGINT,   -- 接口报的数；没有报就空着，不估算
  at BIGINT NOT NULL
);
CREATE INDEX api_usage_payer ON api_usage (payer_id, at);
CREATE INDEX api_usage_api ON api_usage (api_id, at);

-- 没有电脑的 Bot 只有 API；有电脑的也可以让它的程序用 API。
ALTER TABLE bots ALTER COLUMN machine_id DROP NOT NULL, ALTER COLUMN harness DROP NOT NULL, ADD COLUMN api_id TEXT REFERENCES apis(id),
  ADD CONSTRAINT bots_place CHECK ((machine_id IS NULL) = (harness IS NULL) AND (machine_id IS NOT NULL OR api_id IS NOT NULL));
CREATE INDEX bots_api ON bots (api_id) WHERE api_id IS NOT NULL;
ALTER TABLE runs ALTER COLUMN machine_id DROP NOT NULL, ALTER COLUMN journal_id DROP NOT NULL, ADD COLUMN api_id TEXT REFERENCES apis(id),
  ADD COLUMN worker TEXT,                       -- 没有电脑时：哪份网关在做；只有它的话算数
  ADD COLUMN lease_until BIGINT;                -- 靠它续期；过了就是那份网关不在了
CREATE INDEX runs_gateway_active ON runs (id) WHERE machine_id IS NULL AND state IN ('starting','running','waiting');
ALTER TABLE sessions ADD COLUMN summary TEXT,   -- 没有电脑时：较早内容的总结，包括到哪次运行为止
  ADD COLUMN summary_upto TEXT;
