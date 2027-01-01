-- 几条消息合在一起转发时，里面的话也能搜到。以前没有这种消息，已有的索引不用重建。
CREATE OR REPLACE FUNCTION message_words(parts JSONB) RETURNS TEXT LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
  SELECT string_agg(word, E'\n') FROM (
    SELECT p->>'text' AS word FROM jsonb_array_elements(parts) AS p WHERE p->>'kind' IN ('text', 'file')
    UNION ALL
    SELECT q->>'text' FROM jsonb_path_query(parts, '$[*] ? (@.kind == "record").items[*].parts[*]') AS q WHERE q->>'kind' IN ('text', 'file')
  ) AS words
$$;
