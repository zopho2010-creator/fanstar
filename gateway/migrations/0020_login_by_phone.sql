-- 扫码登录：没有登录的设备先要一个码，已登录的手机批准后，它用票据换一次登录（login_tickets）。
-- 5 分钟内有效；码和票据都只存哈希。
-- 从这一版起，电脑先登录再添加，pairings.login_hash 不再使用。
CREATE TABLE login_requests (
    code_hash   TEXT PRIMARY KEY,
    ticket_hash TEXT NOT NULL UNIQUE,
    device      TEXT NOT NULL,
    ip          TEXT NOT NULL,
    expires_at  BIGINT NOT NULL
);
