-- 一次运行除了带了哪几条记忆（given），还保存了哪几条（saved）；instead 是替换了以前的一条。
ALTER TABLE memory_uses ADD COLUMN given BOOLEAN NOT NULL DEFAULT true, ADD COLUMN saved BOOLEAN NOT NULL DEFAULT false,
  ADD COLUMN instead BOOLEAN NOT NULL DEFAULT false;
