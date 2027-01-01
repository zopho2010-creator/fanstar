-- 程序在这次运行中自己换用的模型；没有换过就是空，用的是 spec 里选的那个。
ALTER TABLE runs ADD COLUMN model TEXT;
