-- 手机号密码登录的 Argon2id 哈希；Steam 账号与仅绑定手机号的 Steam 账号为 NULL。
ALTER TABLE account ADD COLUMN password_hash TEXT;
