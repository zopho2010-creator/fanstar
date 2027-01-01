-- 能力库：skill 和 MCP 只登记一次，能力包从库里选，Bot 选一个能力包。

CREATE TABLE abilities (
    id          TEXT PRIMARY KEY,
    owner_id    TEXT NOT NULL REFERENCES users (id),
    kind        TEXT NOT NULL CHECK (kind IN ('skill', 'mcp')),
    name        TEXT NOT NULL,
    about       TEXT NOT NULL DEFAULT '',
    license     TEXT NOT NULL DEFAULT '',
    source      TEXT NOT NULL DEFAULT '',                   -- 从哪台电脑或谁那里来
    only_for    TEXT,                                       -- 正文里写死了哪家才有的工具
    looks       BOOLEAN NOT NULL DEFAULT false,             -- 主人说它只查东西：只能看的 Bot 也能用
    version     INTEGER NOT NULL DEFAULT 1,                 -- 现在用的；可以退回
    proposed_by TEXT,                                       -- 哪个 Bot 提议的，主人还没收下
    why         TEXT NOT NULL DEFAULT '',
    created_at  BIGINT NOT NULL,
    removed_at  BIGINT,
    rev         BIGINT NOT NULL
);
CREATE INDEX abilities_sync ON abilities (owner_id, rev);
CREATE UNIQUE INDEX abilities_name ON abilities (owner_id, kind, name) WHERE removed_at IS NULL AND proposed_by IS NULL;

CREATE TABLE ability_versions (
    ability_id  TEXT NOT NULL REFERENCES abilities (id),
    version     INTEGER NOT NULL,
    hash        TEXT NOT NULL,
    body        JSONB NOT NULL,                             -- skill 的文件，或 MCP 的启动方式；密钥的位置只写名称
    needs       JSONB NOT NULL DEFAULT '[]',                -- 需要哪些密钥
    created_at  BIGINT NOT NULL,
    PRIMARY KEY (ability_id, version)
);
CREATE INDEX ability_versions_hash ON ability_versions (hash);

CREATE TABLE ability_secrets (
    ability_id  TEXT NOT NULL REFERENCES abilities (id),
    name        TEXT NOT NULL,
    value       BYTEA NOT NULL,                             -- 加密；钥匙不在数据库里
    PRIMARY KEY (ability_id, name)
);

CREATE TABLE packs (
    id          TEXT PRIMARY KEY,
    owner_id    TEXT NOT NULL REFERENCES users (id),
    name        TEXT NOT NULL,
    about       TEXT NOT NULL DEFAULT '',
    may         TEXT NOT NULL DEFAULT 'free' CHECK (may IN ('look', 'ask', 'free')),
    items       JSONB NOT NULL DEFAULT '[]',                -- 能力的编号
    docs        JSONB NOT NULL DEFAULT '[]',
    rules       JSONB NOT NULL DEFAULT '[]',
    checks      JSONB NOT NULL DEFAULT '[]',
    created_at  BIGINT NOT NULL,
    removed_at  BIGINT,
    rev         BIGINT NOT NULL
);
CREATE INDEX packs_sync ON packs (owner_id, rev);
CREATE UNIQUE INDEX packs_name ON packs (owner_id, lower(name)) WHERE removed_at IS NULL;

ALTER TABLE bots ADD COLUMN pack_id TEXT;                   -- 空：机器默认
ALTER TABLE runs ADD COLUMN inventory JSONB;                -- 这次 Harness 报告的能力清单
CREATE INDEX runs_inventory ON runs (bot_id, id) WHERE inventory IS NOT NULL;
