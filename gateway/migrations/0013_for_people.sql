-- Two kinds of Bots in the same chats: one to talk to, and one that works on a computer and shows how.
-- `persona`: how it talks. A Bot without a computer has nothing to work on.
ALTER TABLE bots ADD COLUMN work boolean NOT NULL DEFAULT true, ADD COLUMN persona text NOT NULL DEFAULT '';
UPDATE bots SET work = false WHERE machine_id IS NULL;
