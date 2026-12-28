//! Windows 路径归一化：接受反斜杠/正斜杠，剥掉 `\\?\` 前缀，解析符号链接。

use std::path::{Path, PathBuf};

/// 去掉 Windows canonicalize 产生的 `\\?\` 前缀，返回可直接展示/回传前端的路径。
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = raw.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

/// 归一化一个已存在的文件路径，并确认它确实是文件。
pub fn canonicalize_existing_file(input: impl AsRef<Path>) -> Result<PathBuf, String> {
    let path = input.as_ref();
    let display = path.to_string_lossy();
    if display.trim().is_empty() {
        return Err("路径不能为空".to_string());
    }
    let canonical = std::fs::canonicalize(path)
        .map_err(|e| format!("路径不存在或无法访问：{display}（{e}）"))?;
    let normalized = strip_verbatim_prefix(&canonical);
    let metadata = std::fs::metadata(&normalized)
        .map_err(|e| format!("无法读取路径信息：{}（{e}）", normalized.display()))?;
    if !metadata.is_file() {
        return Err(format!("不是文件：{}", normalized.display()));
    }
    Ok(normalized)
}

/// 归一化一个已存在的目录路径。
pub fn canonicalize_existing_dir(input: impl AsRef<Path>) -> Result<PathBuf, String> {
    let path = input.as_ref();
    let display = path.to_string_lossy();
    if display.trim().is_empty() {
        return Err("目录路径不能为空".to_string());
    }
    let canonical = std::fs::canonicalize(path)
        .map_err(|e| format!("目录不存在或无法访问：{display}（{e}）"))?;
    let normalized = strip_verbatim_prefix(&canonical);
    let metadata = std::fs::metadata(&normalized)
        .map_err(|e| format!("无法读取目录信息：{}（{e}）", normalized.display()))?;
    if !metadata.is_dir() {
        return Err(format!("不是目录：{}", normalized.display()));
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_prefix_is_stripped_for_drive_and_unc_paths() {
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\C:\Models\demo.gguf")),
            PathBuf::from(r"C:\Models\demo.gguf")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\UNC\server\share\demo.gguf")),
            PathBuf::from(r"\\server\share\demo.gguf")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"C:\Models\demo.gguf")),
            PathBuf::from(r"C:\Models\demo.gguf")
        );
    }

    #[test]
    fn existing_file_canonicalizes_relative_and_mixed_separator_input() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("demo.gguf");
        std::fs::write(&file, b"x").unwrap();

        let canonical = canonicalize_existing_file(&file).unwrap();
        assert!(!canonical.to_string_lossy().starts_with(r"\\?\"));
        assert!(canonical.is_absolute());

        let with_forward_slash = file.to_string_lossy().replace('\\', "/");
        assert_eq!(
            canonicalize_existing_file(&with_forward_slash).unwrap(),
            canonical
        );
    }

    #[test]
    fn directory_is_rejected_as_file_and_missing_path_reports_reason() {
        let dir = tempfile::tempdir().unwrap();
        let as_file = canonicalize_existing_file(dir.path()).unwrap_err();
        assert!(as_file.contains("不是文件"));

        let missing = canonicalize_existing_dir(dir.path().join("nope")).unwrap_err();
        assert!(missing.contains("目录不存在"));
    }
}
