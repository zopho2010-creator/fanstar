-- 个人简介：自己写的一段话，只给好友看。
ALTER TABLE users ADD COLUMN about TEXT NOT NULL DEFAULT '';
