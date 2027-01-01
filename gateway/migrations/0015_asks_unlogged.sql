-- 问电脑的问题几秒后就没用了，大文件也从这里一块一块经过：不写进数据库日志，断电丢了也没关系。
ALTER TABLE machine_asks SET UNLOGGED;
