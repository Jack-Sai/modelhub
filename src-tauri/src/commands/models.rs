use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter, State};

use crate::db::models::{self, ListModelsOptions, Model, ModelListItem};
use crate::db::DbPool;
use crate::events;
use crate::gguf;
use crate::state::AppState;

async fn scan_and_store(pool: &DbPool, root_dir: &Path) -> Result<(), String> {
    let root = root_dir.to_path_buf();
    let discovered = tokio::task::spawn_blocking(move || gguf::discover_models(&root))
        .await
        .map_err(|e| format!("扫描模型目录任务失败：{e}"))??;

    for model in discovered {
        models::upsert_model(pool, &model).await?;
    }
    Ok(())
}

async fn add_file_to_store(pool: &DbPool, path: &str) -> Result<Model, String> {
    let trimmed = path.trim().to_string();
    if trimmed.is_empty() {
        return Err("模型文件路径不能为空".to_string());
    }
    let discovered = tokio::task::spawn_blocking(move || gguf::inspect_model_file(trimmed))
        .await
        .map_err(|e| format!("解析模型文件任务失败：{e}"))??;
    models::upsert_model(pool, &discovered).await
}

#[tauri::command]
pub async fn scan_models(
    state: State<'_, AppState>,
    app: AppHandle,
    root_dir: String,
) -> Result<Vec<ModelListItem>, String> {
    let trimmed = root_dir.trim().to_string();
    if trimmed.is_empty() {
        return Err("模型根目录不能为空".to_string());
    }
    scan_and_store(&state.pool, &PathBuf::from(&trimmed)).await?;
    let _ = app.emit(events::MODELS_CHANGED, ());
    models::list_models(&state.pool, &ListModelsOptions::default()).await
}

#[tauri::command]
pub async fn add_model_file(
    state: State<'_, AppState>,
    app: AppHandle,
    path: String,
) -> Result<ModelListItem, String> {
    let saved = add_file_to_store(&state.pool, &path).await?;
    let _ = app.emit(events::MODELS_CHANGED, ());
    models::get_model_list_item(&state.pool, saved.id).await
}

#[tauri::command]
pub async fn list_models(
    state: State<'_, AppState>,
    options: Option<ListModelsOptions>,
) -> Result<Vec<ModelListItem>, String> {
    models::list_models(&state.pool, &options.unwrap_or_default()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::memory_pool;
    use crate::gguf::test_util::{write_gguf_file, TestGguf};

    fn sample_meta() -> TestGguf {
        TestGguf {
            architecture: Some("llama".into()),
            file_type: Some(15),
            context_length: Some(8192),
            block_count: Some(32),
            embedding_length: Some(4096),
            tokenizer_model: None,
        }
    }

    #[tokio::test]
    async fn scan_then_rescan_is_idempotent_and_add_file_reuses_same_row() {
        let pool = memory_pool().await;
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("alpha.gguf");
        let sharded = dir.path().join("beta-00001-of-00002.gguf");
        write_gguf_file(&first, &sample_meta());
        write_gguf_file(&sharded, &sample_meta());
        std::fs::write(dir.path().join("beta-00002-of-00002.gguf"), vec![0u8; 512]).unwrap();

        scan_and_store(&pool, dir.path()).await.unwrap();
        let after_first = models::list_models(&pool, &ListModelsOptions::default())
            .await
            .unwrap();
        assert_eq!(after_first.len(), 2);

        scan_and_store(&pool, dir.path()).await.unwrap();
        let after_second = models::list_models(&pool, &ListModelsOptions::default())
            .await
            .unwrap();
        assert_eq!(after_second.len(), 2, "重复扫描不应产生重复记录");
        let ids_before: Vec<i64> = after_first.iter().map(|item| item.model.id).collect();
        let ids_after: Vec<i64> = after_second.iter().map(|item| item.model.id).collect();
        assert_eq!(ids_before, ids_after);

        let added = add_file_to_store(&pool, &first.to_string_lossy())
            .await
            .unwrap();
        let existing = after_second
            .iter()
            .find(|item| item.model.name == "alpha")
            .unwrap();
        assert_eq!(added.id, existing.model.id, "同路径手动添加应复用已有记录");
    }

    #[tokio::test]
    async fn add_file_rejects_corrupt_and_empty_paths_with_explicit_error() {
        let pool = memory_pool().await;
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.gguf");
        std::fs::write(&bad, b"not gguf").unwrap();

        let err = add_file_to_store(&pool, &bad.to_string_lossy())
            .await
            .unwrap_err();
        assert!(err.contains("不是有效的 GGUF 文件"), "实际错误：{err}");

        let err = add_file_to_store(&pool, "   ").await.unwrap_err();
        assert!(err.contains("不能为空"), "实际错误：{err}");
    }
}
