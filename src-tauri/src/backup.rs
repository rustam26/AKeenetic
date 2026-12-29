use std::path::PathBuf;
/// Копии лежат в ~/Library/Application Support: в отличие от «Документов» и «Рабочего стола»,
/// эту папку iCloud не синхронизирует, а в копиях — ключи WireGuard.
pub fn backup_dir() -> PathBuf {
    dirs::data_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default()
        .join("AKeenetic")
        .join("backups")
}

/// Создаёт папку для копий, доступную только владельцу.
pub fn ensure_backup_dir(dir: &std::path::Path) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| {
            tr_fmt!(
                "Не удалось создать папку для копии {}: {e}",
                "Could not create the backup folder {}: {e}",
                dir.display()
            )
        })?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())
}

/// Пишет копию конфигурации так, чтобы её мог прочитать только владелец.
pub fn write_backup(dir: &std::path::Path, config: &[String]) -> Result<PathBuf, String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    ensure_backup_dir(dir)?;
    let path = dir.join(format!(
        "running-config-{}.txt",
        chrono::Local::now().format("%Y%m%d-%H%M%S-%f")
    ));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut f| f.write_all((config.join("\n") + "\n").as_bytes()))
        .map_err(|e| {
            tr_fmt!(
                "Не удалось сохранить копию конфигурации: {e}",
                "Could not save the configuration backup: {e}"
            )
        })?;
    Ok(path)
}

pub fn write_private(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_file_name(format!(
        ".akeenetic-{}-{}.tmp",
        std::process::id(),
        chrono::Local::now().format("%s%f")
    ));
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = file
        .write_all(data)
        .and_then(|_| file.sync_all())
        .and_then(|_| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}
