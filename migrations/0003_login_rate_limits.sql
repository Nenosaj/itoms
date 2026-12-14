CREATE INDEX auth_login_rate_expiry
ON auth_rate_limits (window_start)
WHERE scope LIKE 'login-name:%';

GRANT DELETE ON auth_rate_limits TO itoms_runtime;
