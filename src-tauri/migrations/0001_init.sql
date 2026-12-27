-- 初始 schema：models / configs / services / settings
-- 所有时间戳均为 Unix 毫秒（INTEGER）。

CREATE TABLE IF NOT EXISTS models (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    file_path TEXT NOT NULL UNIQUE,
    file_size_bytes INTEGER NOT NULL,
    quant_type TEXT,
    param_size_b REAL,
    context_length INTEGER,
    architecture TEXT,
    estimated_vram_bytes INTEGER,
    last_used_at INTEGER,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS configs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    model_id INTEGER NOT NULL REFERENCES models(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    params_json TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_configs_model_id ON configs(model_id);

CREATE TABLE IF NOT EXISTS services (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    model_id INTEGER NOT NULL REFERENCES models(id) ON DELETE CASCADE,
    config_id INTEGER REFERENCES configs(id) ON DELETE SET NULL,
    port INTEGER,
    pid INTEGER,
    state TEXT NOT NULL CHECK (state IN ('starting', 'running', 'stopping', 'error', 'stopped')),
    log_path TEXT,
    started_at INTEGER,
    stopped_at INTEGER
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- 默认设置；INSERT OR IGNORE 保证重复执行不会覆盖用户已保存的值。
INSERT OR IGNORE INTO settings (key, value) VALUES
    ('llama_server_dir', ''),
    ('model_root_dir', ''),
    ('port_range_start', '9931'),
    ('port_range_end', '9999'),
    ('theme', 'system'),
    ('auto_scan', 'true');
