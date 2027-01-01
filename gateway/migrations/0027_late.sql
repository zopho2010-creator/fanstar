-- 电脑离线太久：恢复连接时，等了超过一小时的消息先不处理，由发消息的人决定。
ALTER TABLE inbox ADD COLUMN late BOOLEAN NOT NULL DEFAULT false;
