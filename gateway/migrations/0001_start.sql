-- platform
CREATE TABLE scopes (                           -- 每个同步范围的最新版本号
  kind TEXT NOT NULL CHECK (kind IN ('user','chat')), id TEXT NOT NULL, head BIGINT NOT NULL, PRIMARY KEY (kind, id)
);
CREATE TABLE push_targets (                     -- 网页推送、苹果、安卓各是一种 kind
  address TEXT PRIMARY KEY, kind TEXT NOT NULL, user_id TEXT NOT NULL, login_id TEXT NOT NULL, keys JSONB NOT NULL DEFAULT '{}', created_at BIGINT NOT NULL
);
CREATE INDEX push_targets_user ON push_targets (user_id);
CREATE TABLE pushes (                           -- 待发送的通知，发完就删
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL, payload JSONB NOT NULL, created_at BIGINT NOT NULL,
  leased_until BIGINT NOT NULL DEFAULT 0       -- 哪份网关正在处理；到期没做完，别的接手
);
CREATE TABLE presence (                         -- 正在看的页面；过期就算离开
  page_id TEXT PRIMARY KEY, user_id TEXT NOT NULL, until BIGINT NOT NULL
);

-- identity
CREATE TABLE users (
  id TEXT PRIMARY KEY, username TEXT NOT NULL, display_name TEXT NOT NULL,
  password TEXT NOT NULL,                       -- 算法$参数$盐$哈希
  role TEXT NOT NULL CHECK (role IN ('admin','user')), enabled BOOLEAN NOT NULL DEFAULT true,
  avatar TEXT, preferences JSONB NOT NULL DEFAULT '{}', created_at BIGINT NOT NULL, deleted_at BIGINT, rev BIGINT NOT NULL
);
CREATE UNIQUE INDEX users_username ON users (lower(username));
CREATE TABLE logins (
  id TEXT PRIMARY KEY, token_hash TEXT NOT NULL UNIQUE, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  client TEXT NOT NULL DEFAULT 'web',           -- web、ios、android
  device_name TEXT, created_at BIGINT NOT NULL, last_seen_at BIGINT NOT NULL, expires_at BIGINT NOT NULL
);
CREATE INDEX logins_user ON logins (user_id);
CREATE TABLE attempts (key TEXT NOT NULL, at BIGINT NOT NULL);           -- 限速用，几份网关共用
CREATE INDEX attempts_key ON attempts (key, at);
CREATE TABLE invites (
  id TEXT PRIMARY KEY, code_hash TEXT NOT NULL UNIQUE, inviter_id TEXT NOT NULL REFERENCES users(id),
  created_at BIGINT NOT NULL, expires_at BIGINT NOT NULL, used_by TEXT REFERENCES users(id), revoked_at BIGINT
);
CREATE INDEX invites_inviter ON invites (inviter_id, created_at);
CREATE TABLE settings (name TEXT PRIMARY KEY, value JSONB NOT NULL);     -- 管理员的开关

-- social
CREATE TABLE contacts (                         -- 我的通讯录；两个用户互为好友是两行，Bot 只有一行
  user_id TEXT NOT NULL REFERENCES users(id), other_kind TEXT NOT NULL CHECK (other_kind IN ('user','bot')), other_id TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('friend','removed','blocked')), remark TEXT, created_at BIGINT NOT NULL, rev BIGINT NOT NULL,
  PRIMARY KEY (user_id, other_kind, other_id)
);
CREATE TABLE friend_requests (                  -- 属于收到申请的人的同步范围
  id TEXT PRIMARY KEY, from_id TEXT NOT NULL REFERENCES users(id), to_id TEXT NOT NULL REFERENCES users(id), note TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK (state IN ('pending','accepted','ignored')), created_at BIGINT NOT NULL, rev BIGINT NOT NULL
);
CREATE UNIQUE INDEX friend_requests_pending ON friend_requests (from_id, to_id) WHERE state = 'pending';
CREATE INDEX friend_requests_to ON friend_requests (to_id, rev);

-- machines
CREATE TABLE machines (                         -- 属于主人的同步范围
  id TEXT PRIMARY KEY, owner_id TEXT NOT NULL REFERENCES users(id), name TEXT NOT NULL,
  credential_hash TEXT NOT NULL UNIQUE, platform TEXT NOT NULL, version TEXT, protocol BIGINT,
  journal_id TEXT,                              -- 那台电脑的本地记录编号；换了就说明记录没了
  harnesses JSONB NOT NULL DEFAULT '[]',        -- 最近一次上报
  online_until BIGINT NOT NULL DEFAULT 0,       -- 靠心跳续期
  online BOOLEAN NOT NULL DEFAULT false, conn TEXT,   -- 现在用的是哪条连接；新的替换旧的
  last_seen_at BIGINT, created_at BIGINT NOT NULL, removed_at BIGINT, rev BIGINT NOT NULL
);
CREATE INDEX machines_owner ON machines (owner_id);
CREATE TABLE machine_dirs (
  machine_id TEXT NOT NULL REFERENCES machines(id), path TEXT NOT NULL, last_used_at BIGINT NOT NULL, PRIMARY KEY (machine_id, path)
);
CREATE TABLE pairings (
  code_hash TEXT PRIMARY KEY, credential_hash TEXT NOT NULL UNIQUE, name TEXT NOT NULL, platform TEXT NOT NULL, ip TEXT NOT NULL, expires_at BIGINT NOT NULL
);
CREATE TABLE machine_asks (                     -- 马上要结果的查询；电脑可能连在别的网关上
  id TEXT PRIMARY KEY, machine_id TEXT NOT NULL, op TEXT NOT NULL, args JSONB NOT NULL, taken BOOLEAN NOT NULL DEFAULT false,
  result JSONB, error JSONB, created_at BIGINT NOT NULL
);
CREATE INDEX machine_asks_open ON machine_asks (machine_id) WHERE NOT taken;

-- bots
CREATE TABLE bots (                             -- 属于主人的同步范围
  id TEXT PRIMARY KEY, owner_id TEXT NOT NULL REFERENCES users(id), name TEXT NOT NULL,
  shape INTEGER NOT NULL, color INTEGER NOT NULL, duty TEXT NOT NULL DEFAULT '',
  machine_id TEXT NOT NULL REFERENCES machines(id), harness TEXT NOT NULL, directory TEXT,   -- directory 为空：用专属文件夹
  model TEXT, effort TEXT,                      -- 为空：用 Harness 的默认值
  permission TEXT NOT NULL DEFAULT 'ask' CHECK (permission IN ('read','ask','edits','full')),
  joinable BOOLEAN NOT NULL DEFAULT false,      -- 允许别人拉进他们的群
  created_at BIGINT NOT NULL, archived_at BIGINT, deleted BOOLEAN NOT NULL DEFAULT false,   -- 没聊过的直接删掉，不进归档
  rev BIGINT NOT NULL
);
CREATE UNIQUE INDEX bots_name ON bots (owner_id, lower(name)) WHERE archived_at IS NULL;
CREATE INDEX bots_machine ON bots (machine_id);
CREATE TABLE bot_shares (                       -- 权限是 Bot 对某个用户的；主人和对方各看得到一份，所以有两个版本号
  bot_id TEXT NOT NULL REFERENCES bots(id), user_id TEXT NOT NULL REFERENCES users(id), owner_id TEXT NOT NULL REFERENCES users(id),
  level TEXT NOT NULL CHECK (level IN ('workspace','folders','commands')),
  folders JSONB NOT NULL DEFAULT '[]',          -- [{path, write}]
  created_at BIGINT NOT NULL, revoked_at BIGINT, owner_rev BIGINT NOT NULL, user_rev BIGINT NOT NULL, PRIMARY KEY (bot_id, user_id)
);
CREATE INDEX bot_shares_user ON bot_shares (user_id);
CREATE INDEX bot_shares_owner ON bot_shares (owner_id);

-- chat：不知道 AI 的存在
CREATE TABLE chats (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('direct','group')), title TEXT, owner_id TEXT,
  direct_key TEXT UNIQUE,                       -- 两个成员的编号排序后拼成，保证只有一个窗口
  last_seq BIGINT NOT NULL DEFAULT 0, created_at BIGINT NOT NULL, rev BIGINT NOT NULL
);
CREATE TABLE chat_members (                     -- 大家都看得到的
  chat_id TEXT NOT NULL REFERENCES chats(id), actor_kind TEXT NOT NULL CHECK (actor_kind IN ('user','bot')),
  actor_id TEXT NOT NULL, nickname TEXT,        -- 群内名称，只在重名时需要
  joined_at BIGINT NOT NULL, left_at BIGINT, rev BIGINT NOT NULL, PRIMARY KEY (chat_id, actor_kind, actor_id)
);
CREATE INDEX chat_members_actor ON chat_members (actor_kind, actor_id) WHERE left_at IS NULL;
CREATE TABLE chat_prefs (                       -- 只有自己看得到的，属于用户的同步范围
  user_id TEXT NOT NULL REFERENCES users(id), chat_id TEXT NOT NULL REFERENCES chats(id),
  read_seq BIGINT NOT NULL DEFAULT 0, mention_seq BIGINT NOT NULL DEFAULT 0,   -- 最近一次有人 @ 我
  news BOOLEAN NOT NULL DEFAULT false,          -- 看过的那条回复后来才写完
  hidden_before_seq BIGINT NOT NULL DEFAULT 0,  -- “删除聊天”只影响自己；入群前的消息也看不到
  muted BOOLEAN NOT NULL DEFAULT false, pinned BOOLEAN NOT NULL DEFAULT false, archived BOOLEAN NOT NULL DEFAULT false,
  gone BOOLEAN NOT NULL DEFAULT false,          -- 已经不在这个聊天里
  rev BIGINT NOT NULL, PRIMARY KEY (user_id, chat_id)
);
CREATE TABLE messages (
  id TEXT PRIMARY KEY, chat_id TEXT NOT NULL REFERENCES chats(id), seq BIGINT NOT NULL,
  sender_kind TEXT NOT NULL CHECK (sender_kind IN ('user','bot','system')), sender_id TEXT,
  reply_to TEXT REFERENCES messages(id), parts JSONB NOT NULL,                 -- Bot 的回复写完后，这里是它说的话，供预览、引用和转发
  client_id TEXT, created_at BIGINT NOT NULL, recalled_at BIGINT, rev BIGINT NOT NULL,
  UNIQUE (chat_id, seq), UNIQUE (chat_id, sender_id, client_id)
);
CREATE INDEX messages_rev ON messages (chat_id, rev);
CREATE INDEX messages_reply ON messages (reply_to) WHERE reply_to IS NOT NULL;
CREATE TABLE files (                            -- 一个聊天里的一份附件；转发时新建一行，指向同一份内容
  id TEXT PRIMARY KEY, chat_id TEXT NOT NULL REFERENCES chats(id), owner_id TEXT NOT NULL REFERENCES users(id),
  message_id TEXT REFERENCES messages(id), blob TEXT NOT NULL, name TEXT NOT NULL, mime TEXT NOT NULL,
  size BIGINT NOT NULL, sha256 TEXT NOT NULL, width INTEGER, height INTEGER, created_at BIGINT NOT NULL
);
CREATE INDEX files_message ON files (message_id);
CREATE INDEX files_blob ON files (blob);

-- runs：下面这些都属于聊天的同步范围
CREATE TABLE sessions (                         -- 一段上下文
  id TEXT PRIMARY KEY, chat_id TEXT NOT NULL REFERENCES chats(id), bot_id TEXT NOT NULL REFERENCES bots(id), previous_id TEXT,
  machine_id TEXT, harness TEXT, place JSONB, model TEXT, effort TEXT, native_id TEXT,        -- 第一次运行时才填
  title TEXT, created_at BIGINT NOT NULL, last_used_at BIGINT NOT NULL
);
CREATE INDEX sessions_chat ON sessions (chat_id, bot_id, last_used_at);
CREATE TABLE chat_bots (                        -- 某个 Bot 在某个聊天里的状态
  chat_id TEXT NOT NULL REFERENCES chats(id), bot_id TEXT NOT NULL REFERENCES bots(id), session_id TEXT NOT NULL REFERENCES sessions(id),
  model TEXT, effort TEXT, permission TEXT,     -- 在聊天里换的，只影响这个聊天
  directory TEXT,                               -- 在这个群里用的目录
  branch JSONB,                                 -- 独立分支现在的样子：{name, ahead, files, error}
  seen_seq BIGINT NOT NULL DEFAULT 0,           -- 群消息已经给它看到哪里
  paused BOOLEAN NOT NULL DEFAULT false,        -- 上次没有正常完成，先不自动往下做
  rev BIGINT NOT NULL, PRIMARY KEY (chat_id, bot_id)
);
CREATE TABLE runs (
  id TEXT PRIMARY KEY, chat_id TEXT NOT NULL REFERENCES chats(id), bot_id TEXT NOT NULL REFERENCES bots(id), session_id TEXT NOT NULL REFERENCES sessions(id),
  machine_id TEXT NOT NULL REFERENCES machines(id), journal_id TEXT NOT NULL,  -- 建立时那台电脑的本地记录编号
  requested_by TEXT NOT NULL REFERENCES users(id), decider_id TEXT NOT NULL REFERENCES users(id),   -- 谁能回答确认
  billed_to TEXT NOT NULL REFERENCES users(id), -- 现在总是 Bot 的主人
  root_id TEXT NOT NULL REFERENCES messages(id), upto_seq BIGINT NOT NULL,     -- 带给它的群消息到哪里
  spec JSONB NOT NULL, usage JSONB,
  state TEXT NOT NULL CHECK (state IN ('starting','running','waiting','done','failed','stopped','unknown')),
  reason TEXT, detail TEXT, stop_requested BOOLEAN NOT NULL DEFAULT false, stopped_by TEXT,
  yields BOOLEAN NOT NULL DEFAULT false,        -- 为了插队而停：停下后接着做，不算停住
  wanted BIGINT NOT NULL DEFAULT 1,             -- 应有的样子改过几次；变了就要告诉电脑
  ver BIGINT NOT NULL DEFAULT 0,                -- 已收到电脑的哪个版本
  created_at BIGINT NOT NULL, progress_at BIGINT NOT NULL, ended_at BIGINT, rev BIGINT NOT NULL
);
CREATE UNIQUE INDEX runs_one_active ON runs (chat_id, bot_id) WHERE state IN ('starting','running','waiting');
CREATE INDEX runs_machine_active ON runs (machine_id) WHERE state IN ('starting','running','waiting');
CREATE INDEX runs_rev ON runs (chat_id, rev);
CREATE TABLE inbox (                            -- 哪个 Bot 要处理哪条消息；没有 run_id 就是还没处理
  message_id TEXT NOT NULL REFERENCES messages(id), bot_id TEXT NOT NULL REFERENCES bots(id), turn BIGINT NOT NULL DEFAULT 0,   -- 第几次要它做
  chat_id TEXT NOT NULL REFERENCES chats(id), seq BIGINT NOT NULL, session_id TEXT NOT NULL REFERENCES sessions(id),
  requested_by TEXT NOT NULL REFERENCES users(id), run_id TEXT REFERENCES runs(id),
  root_id TEXT NOT NULL REFERENCES messages(id),   -- 最初由人发的那条消息
  via TEXT NOT NULL CHECK (via IN ('user','relay','summary')), hop BIGINT NOT NULL DEFAULT 0, from_bot TEXT,
  body JSONB,                                   -- 交给电脑的内容，指派时写好就不再变
  accepted BOOLEAN NOT NULL DEFAULT false,      -- 电脑确认已经交给模型
  dropped BOOLEAN NOT NULL DEFAULT false,       -- 撤回了，或者不做了
  hurry BOOLEAN NOT NULL DEFAULT false,         -- 现在就说：排在别的前面
  created_at BIGINT NOT NULL, rev BIGINT NOT NULL, PRIMARY KEY (message_id, bot_id, turn)
);
CREATE INDEX inbox_waiting ON inbox (chat_id, bot_id, seq) WHERE run_id IS NULL AND NOT dropped;
CREATE INDEX inbox_run ON inbox (run_id);
CREATE INDEX inbox_rev ON inbox (chat_id, rev);
CREATE INDEX inbox_root ON inbox (root_id);
CREATE TABLE replies (                          -- 一次运行的回复；插话后从新的一条接着写
  message_id TEXT PRIMARY KEY REFERENCES messages(id), run_id TEXT NOT NULL REFERENCES runs(id), from_pos BIGINT NOT NULL, UNIQUE (run_id, from_pos)
);
CREATE TABLE run_parts (
  run_id TEXT NOT NULL REFERENCES runs(id), pos BIGINT NOT NULL, chat_id TEXT NOT NULL, body JSONB NOT NULL, rev BIGINT NOT NULL, PRIMARY KEY (run_id, pos)
);
CREATE INDEX run_parts_rev ON run_parts (chat_id, rev);
CREATE TABLE answers (                          -- 对“确认”和“提问”的回答；主键保证先到先得
  run_id TEXT NOT NULL REFERENCES runs(id), pos BIGINT NOT NULL, answer JSONB NOT NULL, user_id TEXT NOT NULL, created_at BIGINT NOT NULL, PRIMARY KEY (run_id, pos)
);

-- collab：群聊规则
CREATE TABLE groups (
  chat_id TEXT PRIMARY KEY REFERENCES chats(id), coordinator_id TEXT,
  relay_limit BIGINT NOT NULL DEFAULT 10 CHECK (relay_limit BETWEEN 1 AND 50), worktrees BOOLEAN NOT NULL DEFAULT true, rev BIGINT NOT NULL
);
CREATE TABLE rounds (                           -- 一条人发的消息引出的一轮接力
  root_id TEXT PRIMARY KEY REFERENCES messages(id), chat_id TEXT NOT NULL REFERENCES chats(id), hops BIGINT NOT NULL DEFAULT 0, allowed BIGINT NOT NULL, rev BIGINT NOT NULL
);
CREATE INDEX rounds_rev ON rounds (chat_id, rev);
