-- 上下文用到多少（token）时自动压缩，不再用百分比：每个模型的上限不同。0：接近模型上限时；空：聊天里跟着 Bot 的默认，Bot 也没设就是接近上限时。
ALTER TABLE bots ADD COLUMN context_limit BIGINT CHECK (context_limit >= 0);
-- 按模型找它最近报上来的上限。
CREATE INDEX runs_window ON runs (billed_to, (spec->>'model'), id) WHERE usage->>'size' IS NOT NULL;
