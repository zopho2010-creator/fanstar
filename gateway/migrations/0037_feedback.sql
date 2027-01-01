-- What people tell the administrators: something is wrong, or an idea.
CREATE TABLE feedback (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id), client_id TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('problem','idea')), text TEXT NOT NULL,
  message_id TEXT, chat_id TEXT, run_id TEXT,   -- the message it is about, when they want it along; it may be gone later
  device TEXT, version TEXT, pictures JSONB NOT NULL DEFAULT '[]', -- [{blob, mime}]
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open','done')), reply TEXT, replied_at BIGINT, created_at BIGINT NOT NULL,
  UNIQUE (user_id, client_id)
);
CREATE INDEX feedback_state ON feedback (state, created_at);
