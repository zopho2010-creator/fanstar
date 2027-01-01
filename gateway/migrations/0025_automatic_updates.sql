-- 电脑端自动更新。files：装在那里的每个文件的 SHA-256，只改了窗口时也看得出有新版；旧的电脑端不报，只比 build。
-- update_tried：自动更新试过的那一版，update_tries：试了几次，update_next：什么时候可以再试，为空表示不再试。
ALTER TABLE machines ADD COLUMN files JSONB NOT NULL DEFAULT '{}';
ALTER TABLE machines ADD COLUMN update_tried TEXT;
ALTER TABLE machines ADD COLUMN update_tries INTEGER NOT NULL DEFAULT 0;
ALTER TABLE machines ADD COLUMN update_next BIGINT;
