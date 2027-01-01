-- Bot 发送的文件留在它的电脑上，服务器只中转：blob 是缩小的预览图，没有就是空的。
ALTER TABLE files ADD COLUMN machine_id TEXT;
ALTER TABLE files ADD COLUMN held TEXT;
CREATE INDEX files_held ON files (machine_id) WHERE held IS NOT NULL;
