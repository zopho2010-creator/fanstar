-- 有窗口的电脑端：主人在手机上确认接入时，同时让这台电脑登录主人的账号。
-- login_hash：电脑自己生成的一次性票据，这里只有它的哈希；没有窗口的电脑端不带。
ALTER TABLE pairings ADD COLUMN login_hash TEXT;
-- 主人确认后才有一行，用一次就删，10 分钟内有效。
CREATE TABLE login_tickets (
    hash       TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    machine_id TEXT NOT NULL,
    device     TEXT NOT NULL,
    expires_at BIGINT NOT NULL
);
