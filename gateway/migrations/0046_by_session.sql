-- 每条消息、每次报告上下文都要按会话找任务和收到的内容。
CREATE INDEX runs_session ON runs (session_id, id);
CREATE INDEX inbox_session ON inbox (session_id, seq);
