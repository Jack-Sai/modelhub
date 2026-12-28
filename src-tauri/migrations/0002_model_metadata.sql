-- 模型表补充：配置默认值需要 block_count；embedding_length 与估算标记供展示与后续使用。
ALTER TABLE models ADD COLUMN block_count INTEGER;
ALTER TABLE models ADD COLUMN embedding_length INTEGER;
ALTER TABLE models ADD COLUMN param_size_estimated INTEGER NOT NULL DEFAULT 0;

-- 同一模型最多一个默认配置（应用层事务之外再加数据库约束兜底）。
CREATE UNIQUE INDEX IF NOT EXISTS idx_configs_one_default_per_model
    ON configs(model_id) WHERE is_default = 1;
