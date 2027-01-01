-- 同一台电脑重装客户端、改名后仍认得出：电脑端用系统的机器编号算出的编号，只存哈希。以前的记录没有，连上一次就有了。
ALTER TABLE machines ADD COLUMN device TEXT;
ALTER TABLE pairings ADD COLUMN device TEXT;
