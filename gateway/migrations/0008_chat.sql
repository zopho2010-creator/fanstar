-- 搜索。中文没有空格，pg_trgm 又只看三个字以上、并且在这种字符规则下完全跳过中文，所以自己切：每两个相邻的字一段。
-- 一段文字的最后一个字单独成段，因此只搜一个字也能用“以它开头的段”找到。索引直接建在消息上，不另存一份文字。
CREATE FUNCTION search_grams(words TEXT) RETURNS TSVECTOR LANGUAGE sql IMMUTABLE PARALLEL SAFE COST 1000 AS $$
  SELECT coalesce(array_to_tsvector(array_agg(DISTINCT CASE WHEN next !~ '\s' THEN c || next ELSE c END)), ''::tsvector)
  FROM (SELECT c, lead(c) OVER (ORDER BY i) AS next FROM unnest(string_to_array(lower(left(words, 100000)), NULL)) WITH ORDINALITY AS x (c, i)) y
  WHERE c !~ '\s'
$$;
-- 要找的词都切成同样的段；空格隔开的几个词都要有。
CREATE FUNCTION search_query(wanted TEXT[]) RETURNS TSQUERY LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
  SELECT coalesce(string_agg('''' || replace(replace(gram, '\', '\\'), '''', '''''') || '''' || CASE WHEN length(gram) = 1 THEN ':*' ELSE '' END, ' & '), '')::tsquery
  FROM (SELECT DISTINCT substr(word, i, 2) AS gram FROM unnest(wanted) AS word, generate_series(1, greatest(length(word) - 1, 1)) AS i) x
$$;
-- 一条消息里能搜到的字：说的话，和语音转出的文字。
CREATE FUNCTION message_words(parts JSONB) RETURNS TEXT LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
  SELECT string_agg(p->>'text', E'\n') FROM jsonb_array_elements(parts) AS p WHERE p->>'kind' IN ('text', 'file')
$$;
CREATE INDEX messages_search ON messages USING gin (search_grams(message_words(parts))) WHERE sender_kind <> 'system' AND recalled_at IS NULL;
-- 录音的长度。有长度的附件就是一条语音。
ALTER TABLE files ADD COLUMN seconds INTEGER;
CREATE INDEX files_search ON files USING gin (search_grams(name)) WHERE message_id IS NOT NULL AND seconds IS NULL;

-- 表情回应：跟着消息一起同步（改的是那条消息的 rev），不是新消息。
CREATE TABLE reactions (
  message_id TEXT NOT NULL REFERENCES messages(id), user_id TEXT NOT NULL REFERENCES users(id), emoji TEXT NOT NULL,
  created_at BIGINT NOT NULL, PRIMARY KEY (message_id, user_id, emoji)
);
CREATE TABLE stickers (                         -- 我收藏的表情图片；内容和消息附件共用一份
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id), blob TEXT NOT NULL, name TEXT NOT NULL, mime TEXT NOT NULL,
  size BIGINT NOT NULL, sha256 TEXT NOT NULL, width INTEGER, height INTEGER, created_at BIGINT NOT NULL, UNIQUE (user_id, sha256)
);
CREATE INDEX stickers_blob ON stickers (blob);

ALTER TABLE chat_prefs ADD COLUMN sort INTEGER;                      -- 置顶的聊天自己拖的顺序；为空：新置顶的，排在前面
ALTER TABLE users ADD COLUMN readonly BOOLEAN NOT NULL DEFAULT false; -- 只读：和这个人有关的 Bot 都只能看文件

-- 每个请求的编号：消息记下是哪个请求发的，运行记下最近是哪个请求动了它，一起交给电脑。
ALTER TABLE inbox ADD COLUMN trace TEXT;
ALTER TABLE runs ADD COLUMN trace TEXT;
ALTER TABLE machine_asks ADD COLUMN trace TEXT;
CREATE INDEX runs_created ON runs (created_at);
CREATE TABLE counts (                           -- 按小时累计的次数，不含任何内容
  hour BIGINT NOT NULL, name TEXT NOT NULL, key TEXT NOT NULL, count BIGINT NOT NULL, PRIMARY KEY (hour, name, key)
);
CREATE TABLE gateways (                         -- 正在运行的网关；过期就算停了
  id TEXT PRIMARY KEY, version TEXT NOT NULL, started_at BIGINT NOT NULL, pages INTEGER NOT NULL, seen_at BIGINT NOT NULL
);
