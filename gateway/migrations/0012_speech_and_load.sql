-- 语音转出的文字：转过一次就留着，转发和搜索都用它。空：还没转过。
ALTER TABLE files ADD COLUMN text TEXT;
-- 网关所在的机器忙不忙：{host, cpu, memory: [用了, 一共], disk: [用了, 一共]}，字节
ALTER TABLE gateways ADD COLUMN load JSONB;
