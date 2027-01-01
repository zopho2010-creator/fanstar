-- 后台任务结束后，电脑上的程序会自己接着说一段。这一段也排队、也是一次运行，只是没有人发过消息。
ALTER TABLE inbox DROP CONSTRAINT inbox_via_check;
ALTER TABLE inbox ADD CONSTRAINT inbox_via_check CHECK (via IN ('user','relay','summary','background'));
