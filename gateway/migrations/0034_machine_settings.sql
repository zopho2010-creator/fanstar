-- 每台电脑各自的设置：自动更新，防止睡眠（off 关闭，work Bot 工作时，always 始终）。
ALTER TABLE machines ADD COLUMN auto_update BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE machines ADD COLUMN awake TEXT NOT NULL DEFAULT 'work' CHECK (awake IN ('off', 'work', 'always'));
-- 电脑端报的：能不能只关闭屏幕。
ALTER TABLE machines ADD COLUMN screen BOOLEAN NOT NULL DEFAULT false;
-- 以前管所有电脑的开关，每台沿用。
UPDATE machines SET auto_update = false FROM users WHERE users.id = machines.owner_id AND users.preferences->>'auto_update' = 'false';
