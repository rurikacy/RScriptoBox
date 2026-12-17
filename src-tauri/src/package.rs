use crate::{
    library,
    models::*,
    storage::{safe_owned_directory, Store},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

const DIRECTORIES: &[&str] = &[
    "scripts",
    "originals",
    "logs",
    "install-logs",
    "envs",
    "backups",
];

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    format: u32,
    root: String,
    scripts: Vec<Script>,
    removed_scripts: Vec<Script>,
    runtimes: Vec<Runtime>,
    environments: Vec<Environment>,
    runs: Vec<Run>,
    install_jobs: Vec<InstallJob>,
    settings: Settings,
}

fn temporary(parent: &Path) -> AppResult<PathBuf> {
    let path = parent.join(format!(".rscripto-{}", new_id()));
    fs::create_dir(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

fn add_file(zip: &mut ZipWriter<File>, path: &Path, name: &str) -> AppResult<()> {
    use std::os::windows::fs::MetadataExt;
    let metadata = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 {
        return Err(format!("不支持链接或特殊文件：{}", path.display()));
    }
    zip.start_file(
        name,
        SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(metadata.len() >= u32::MAX as u64),
    )
    .map_err(|e| e.to_string())?;
    let copied = std::io::copy(&mut File::open(path).map_err(|e| e.to_string())?, zip)
        .map_err(|e| e.to_string())?;
    if copied != metadata.len() {
        return Err(format!("导出期间文件变化：{}", path.display()));
    }
    Ok(())
}

fn add_directory(zip: &mut ZipWriter<File>, root: &Path, path: &Path) -> AppResult<()> {
    safe_owned_directory(root, path)?;
    zip.add_directory(
        format!(
            "data/{}/",
            path.strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/")
        ),
        SimpleFileOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    for entry in fs::read_dir(path).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            add_directory(zip, root, &path)?;
        } else {
            add_file(
                zip,
                &path,
                &format!(
                    "data/{}",
                    path.strip_prefix(root)
                        .map_err(|e| e.to_string())?
                        .to_string_lossy()
                        .replace('\\', "/")
                ),
            )?;
        }
    }
    Ok(())
}

pub fn export(store: &Store, target: &Path) -> AppResult<serde_json::Value> {
    let parent = target.parent().ok_or("导出路径无效")?;
    let canonical_parent = library::local_path(&parent.to_string_lossy(), true)?;
    if canonical_parent.starts_with(library::local_path(&store.root.to_string_lossy(), true)?)
        || target.extension().and_then(|s| s.to_str()) != Some("zip")
    {
        return Err("请选择 data 目录以外的 .zip 保存路径".into());
    }
    let temp = temporary(&canonical_parent)?;
    let result = (|| {
        let mut manifest = Manifest {
            format: 1,
            root: store.root.to_string_lossy().into_owned(),
            scripts: store.load_scripts()?,
            removed_scripts: store.list("removed_scripts")?,
            runtimes: store.load_runtimes()?,
            environments: store.list("environments")?,
            runs: store.load_runs()?,
            install_jobs: store.list("install_jobs")?,
            settings: store.settings()?,
        };
        let mut zip =
            ZipWriter::new(File::create(temp.join("package.zip")).map_err(|e| e.to_string())?);
        let mut warnings = Vec::new();
        for name in DIRECTORIES {
            let path = store.root.join(name);
            if path.exists() {
                add_directory(&mut zip, &store.root, &path)?;
            }
        }
        for script in manifest
            .scripts
            .iter_mut()
            .chain(&mut manifest.removed_scripts)
        {
            uuid::Uuid::parse_str(&script.id).map_err(|e| e.to_string())?;
            if !Path::new(&script.path).starts_with(store.root.join("scripts")) {
                let path = PathBuf::from(&script.path);
                let relative = Path::new("scripts")
                    .join(new_id())
                    .join(path.file_name().ok_or("脚本文件名无效")?);
                if path.is_file() {
                    add_file(
                        &mut zip,
                        &path,
                        &format!("data/{}", relative.to_string_lossy().replace('\\', "/")),
                    )?;
                } else {
                    warnings.push(format!("工作台副本不存在：{}", script.path));
                }
                if script.source_path.is_none() {
                    script.source_path = Some(script.path.clone());
                }
                script.path = store.root.join(relative).to_string_lossy().into_owned();
            }
            if let Some(source) = script.source_path.as_deref() {
                let path = Path::new(source);
                if path.is_file() && !path.starts_with(&store.root) {
                    let relative = Path::new("originals")
                        .join(new_id())
                        .join(path.file_name().ok_or("原始文件名无效")?);
                    add_file(
                        &mut zip,
                        path,
                        &format!("data/{}", relative.to_string_lossy().replace('\\', "/")),
                    )?;
                    script.source_path =
                        Some(store.root.join(relative).to_string_lossy().into_owned());
                } else if !path.is_file() {
                    warnings.push(format!("原始文件不存在：{source}"));
                    script.source_path = None;
                }
            }
        }
        for script in &manifest.scripts {
            if !Path::new(&script.path).is_file() {
                warnings.push(format!("工作台副本不存在：{}", script.path));
            }
        }
        zip.start_file(
            "manifest.json",
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
        )
        .map_err(|e| e.to_string())?;
        serde_json::to_writer(&mut zip, &manifest).map_err(|e| e.to_string())?;
        zip.finish()
            .map_err(|e| e.to_string())?
            .sync_all()
            .map_err(|e| e.to_string())?;
        fs::rename(temp.join("package.zip"), target).map_err(|e| e.to_string())?;
        Ok(serde_json::json!({"warnings": warnings, "scripts": manifest.scripts.len()}))
    })();
    let _ = fs::remove_dir_all(&temp);
    result
}

fn archive_path(name: &str) -> AppResult<PathBuf> {
    if name.contains('\\') || name.contains(':') || name.chars().any(|c| c < ' ') {
        return Err("数据包文件路径无效".into());
    }
    for part in name.trim_end_matches('/').split('/') {
        let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        if part.is_empty()
            || part.ends_with(['.', ' '])
            || matches!(part, "." | "..")
            || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.as_bytes()[3].is_ascii_digit())
            || part.contains(['<', '>', '"', '|', '?', '*'])
        {
            return Err("数据包包含不安全的文件名".into());
        }
    }
    let path = PathBuf::from(name);
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err("数据包路径越界".into());
    }
    if name != "manifest.json"
        && !DIRECTORIES
            .iter()
            .any(|d| name.starts_with(&format!("data/{d}/")))
    {
        return Err("数据包包含未知目录".into());
    }
    Ok(path)
}

fn rebase(path: &str, old: &Path, root: &Path) -> Option<String> {
    let path = Path::new(path);
    let relative = if path.is_absolute() {
        path.strip_prefix(old).ok()?
    } else {
        path
    };
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return None;
    }
    Some(root.join(relative).to_string_lossy().into_owned())
}

fn prepare(manifest: &mut Manifest, store: &Store, extracted: &Path) -> AppResult<()> {
    if manifest.format != 1 {
        return Err("不支持的数据包版本".into());
    }
    let old = library::local_path(&manifest.root, false)?;
    let mut ids = HashSet::new();
    for script in manifest
        .scripts
        .iter_mut()
        .chain(&mut manifest.removed_scripts)
    {
        if !ids.insert(script.id.clone()) {
            return Err("数据包包含重复的脚本标识".into());
        }
        script.path = rebase(&script.path, &old, &store.root).ok_or("脚本路径越界")?;
        library::require_workspace_copy(store, script)?;
        let relative = Path::new(&script.path)
            .strip_prefix(store.root.join("scripts"))
            .map_err(|e| e.to_string())?;
        let directory = relative.components().next().ok_or("工作台目录无效")?;
        uuid::Uuid::parse_str(&directory.as_os_str().to_string_lossy())
            .map_err(|_| "工作台目录标识无效")?;
        if library::kind(Path::new(&script.path))? != script.kind {
            return Err("数据包脚本类型与文件名不匹配".into());
        }
        script.source_path = script
            .source_path
            .as_deref()
            .and_then(|p| rebase(p, &old, &store.root));
        if script.source_path.as_deref().is_some_and(|p| {
            !Path::new(p).starts_with(store.root.join("originals"))
                && !Path::new(p).starts_with(store.root.join("scripts"))
        }) {
            return Err("原始文件路径越界".into());
        }
        script.cwd = if script.cwd.is_empty() {
            String::new()
        } else {
            rebase(&script.cwd, &old, &store.root).unwrap_or_default()
        };
        script.trusted_hash = None;
        script.environment_id = None;
        script.exists = extracted
            .join(
                Path::new(&script.path)
                    .strip_prefix(&store.root)
                    .map_err(|e| e.to_string())?,
            )
            .is_file();
        library::validate(script)?;
    }
    for run in &mut manifest.runs {
        if let Some(path) = rebase(&run.script_path, &old, &store.root) {
            run.script_path = path;
        }
        if ["starting", "running", "waiting_children", "stopping"].contains(&run.state.as_str()) {
            run.state = "interrupted".into();
            run.finished_at = Some(now());
        }
        // Historical command arguments stay as recorded; they are never executed on import.
    }
    for runtime in &mut manifest.runtimes {
        runtime.status = "needs_recheck".into();
        runtime.source = "imported".into();
    }
    for environment in &mut manifest.environments {
        if let Some(path) = rebase(&environment.interpreter_path, &old, &store.root) {
            environment.interpreter_path = path;
        }
        environment.requirements_path = environment
            .requirements_path
            .as_deref()
            .and_then(|p| rebase(p, &old, &store.root));
        environment.dependency_status = "needs_recheck".into();
    }
    for job in &mut manifest.install_jobs {
        if [
            "installing",
            "creating",
            "verifying",
            "verification_required",
            "reboot_required",
        ]
        .contains(&job.state.as_str())
        {
            job.state = "interrupted".into();
            job.finished_at = Some(now());
        }
    }
    Ok(())
}

pub fn import(store: &Store, source: &Path) -> AppResult<serde_json::Value> {
    let temp = temporary(store.root.parent().ok_or("数据目录无效")?)?;
    let result = (|| {
        let mut archive = ZipArchive::new(File::open(source).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let mut names = HashSet::new();
        let mut total = 0u64;
        if archive.len() > 100000 {
            return Err("数据包文件过多".into());
        }
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
            let path = archive_path(entry.name())?;
            if !names.insert(entry.name().trim_end_matches('/').to_lowercase())
                || entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000)
            {
                return Err("数据包含重复路径或链接".into());
            }
            total = total.checked_add(entry.size()).ok_or("数据包大小溢出")?;
            if total > 100 * 1024 * 1024 * 1024
                || entry.size() > 8 * 1024 * 1024 * 1024
                || (entry.name() == "manifest.json" && entry.size() > 32 * 1024 * 1024)
            {
                return Err("数据包超过大小限制（总计 100 GiB，单文件 8 GiB，清单 32 MiB）".into());
            }
            let target = temp.join(path);
            library::local_path(&target.to_string_lossy(), false)?;
            if entry.is_dir() {
                fs::create_dir_all(&target).map_err(|e| e.to_string())?;
                continue;
            }
            fs::create_dir_all(target.parent().ok_or("数据包路径无效")?)
                .map_err(|e| e.to_string())?;
            let expected = entry.size();
            let mut output = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(target)
                .map_err(|e| e.to_string())?;
            let copied = std::io::copy(&mut entry.by_ref().take(expected + 1), &mut output)
                .map_err(|e| e.to_string())?;
            if copied != expected {
                return Err("数据包文件大小不符".into());
            }
        }
        let mut manifest: Manifest = serde_json::from_reader(
            File::open(temp.join("manifest.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        prepare(&mut manifest, store, &temp.join("data"))?;
        let staged = Store::open(temp.join("validation"))?;
        // Saving settings prunes history. The log directories are not in this staging store.
        staged.save_settings(&manifest.settings)?;
        for (table, values) in [
            ("scripts", serde_json::to_value(&manifest.scripts)),
            (
                "removed_scripts",
                serde_json::to_value(&manifest.removed_scripts),
            ),
            ("runtimes", serde_json::to_value(&manifest.runtimes)),
            ("environments", serde_json::to_value(&manifest.environments)),
            ("runs", serde_json::to_value(&manifest.runs)),
            ("install_jobs", serde_json::to_value(&manifest.install_jobs)),
        ] {
            let values = values.map_err(|e| e.to_string())?;
            let mut ids = HashSet::new();
            for value in values.as_array().ok_or("数据包记录无效")? {
                let id = value["id"].as_str().ok_or("数据包记录缺少标识")?;
                uuid::Uuid::parse_str(id).map_err(|e| e.to_string())?;
                if !ids.insert(id) {
                    return Err("数据包记录标识重复".into());
                }
                staged.put(table, id, value)?;
            }
        }
        staged.backup(&temp.join("incoming.db"))?;
        drop(staged);
        let backup = store
            .root
            .parent()
            .unwrap()
            .join(format!("RScriptoBox-before-import-{}.zip", new_id()));
        export(store, &backup)?;
        store.backup(&temp.join("previous.db"))?;
        let previous = temp.join("previous");
        fs::create_dir(&previous).map_err(|e| e.to_string())?;
        let mut moved_old = Vec::new();
        let mut moved_new = Vec::new();
        let replace = (|| -> AppResult<()> {
            for name in DIRECTORIES {
                let current = store.root.join(name);
                if current.exists() {
                    safe_owned_directory(&store.root, &current)?;
                    fs::rename(&current, previous.join(name)).map_err(|e| e.to_string())?;
                    moved_old.push(*name);
                }
                let incoming = temp.join("data").join(name);
                if incoming.exists() {
                    fs::rename(incoming, &current).map_err(|e| e.to_string())?;
                } else {
                    fs::create_dir(&current).map_err(|e| e.to_string())?;
                }
                moved_new.push(*name);
            }
            store.restore(&temp.join("incoming.db"))
        })();
        if let Err(error) = replace {
            let rollback = (|| -> AppResult<()> {
                for name in moved_new.iter().rev() {
                    let path = store.root.join(name);
                    safe_owned_directory(&store.root, &path)?;
                    fs::remove_dir_all(path).map_err(|e| e.to_string())?;
                }
                for name in moved_old.iter().rev() {
                    fs::rename(previous.join(name), store.root.join(name))
                        .map_err(|e| e.to_string())?;
                }
                store.restore(&temp.join("previous.db"))
            })();
            if let Err(rollback) = rollback {
                return Err(format!(
                    "导入失败：{error}；回滚失败：{rollback}。原数据保留在 {}，完整备份：{}",
                    temp.display(),
                    backup.display()
                ));
            }
            return Err(format!(
                "导入失败，已回滚：{error}；完整备份：{}",
                backup.display()
            ));
        }
        Ok(
            serde_json::json!({"scripts": manifest.scripts.len(), "backup": backup.to_string_lossy()}),
        )
    })();
    // A failed rollback leaves the staging directory available for manual recovery.
    if result
        .as_ref()
        .err()
        .is_none_or(|e| !e.contains("回滚失败"))
    {
        let _ = fs::remove_dir_all(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_paths_reject_traversal_devices_and_streams() {
        for name in [
            "../evil.py",
            "data/scripts/../../evil.py",
            "data/scripts/CON.py",
            "data/scripts/a.py:secret",
            "data/scripts/a. /evil",
            "data\\scripts\\a.py",
            "library.db",
        ] {
            assert!(archive_path(name).is_err(), "{name}");
        }
        assert!(archive_path("data/scripts/工具/hello.py").is_ok());
    }
    #[test]
    fn package_roundtrip_rebases_originals_and_history_and_rejects_corruption() {
        let root = std::env::temp_dir().join(format!("rscripto-package-{}", new_id()));
        fs::create_dir(&root).unwrap();
        let source = root.join("原始.py");
        fs::write(&source, b"print('original')").unwrap();
        let first = Store::open(root.join("first")).unwrap();
        let runtime_id = new_id();
        let runtime: Runtime = serde_json::from_value(serde_json::json!({"id":runtime_id,"kind":"imported-test-kind","executablePath":"C:\\Windows\\System32\\cmd.exe","version":"1","architecture":"x64","source":"manual","status":"ready","checkedAt":now()})).unwrap();
        first.put("runtimes", &runtime_id, &runtime).unwrap();
        library::add(&first, vec![source.to_string_lossy().into()]).unwrap();
        let mut script = first.load_scripts().unwrap().remove(0);
        assert!(script.manage_children);
        script.manage_children = false;
        first.save_script(&script).unwrap();
        fs::write(&script.path, b"print('edited')").unwrap();
        let mut removed = script.clone();
        removed.id = new_id();
        removed.name = "deleted".into();
        first.put("removed_scripts", &removed.id, &removed).unwrap();
        let run_id = new_id();
        let run: Run = serde_json::from_value(serde_json::json!({"id":run_id,"scriptId":script.id,"scriptName":script.name,"scriptPath":script.path,"runtimePath":"C:\\Windows\\System32\\cmd.exe","runMode":"terminal","state":"succeeded","reason":null,"rootExitCode":0,"startedAt":now(),"finishedAt":now(),"logTruncated":false,"planRedacted":{}})).unwrap();
        first.save_run(&run).unwrap();
        let mut expired = run.clone();
        expired.id = new_id();
        expired.started_at = "2000-01-01T00:00:00Z".into();
        expired.finished_at = Some(expired.started_at.clone());
        first.save_run(&expired).unwrap();
        fs::create_dir(first.root.join("logs").join(&expired.id)).unwrap();
        fs::create_dir(first.root.join("logs").join(&run_id)).unwrap();
        fs::write(
            first.root.join("logs").join(&run_id).join("output.bin"),
            b"saved history",
        )
        .unwrap();
        let package = root.join("export.zip");
        export(&first, &package).unwrap();
        let second = std::sync::Arc::new(Store::open(root.join("second")).unwrap());
        import(&second, &package).unwrap();
        second.cleanup_if_due().unwrap();
        assert!(!second.root.join("logs").join(&expired.id).exists());
        assert_eq!(second.load_runs().unwrap().len(), 1);
        crate::runtimes::RuntimeService::new(second.clone())
            .discover()
            .unwrap();
        let imported_runtime: Runtime = second.get("runtimes", &runtime_id).unwrap().unwrap();
        assert_eq!(imported_runtime.status, "needs_recheck");
        assert_eq!(imported_runtime.source, "imported");
        let restored = second.load_scripts().unwrap().remove(0);
        assert!(!restored.manage_children);
        assert_eq!(fs::read(&restored.path).unwrap(), b"print('edited')");
        assert_eq!(
            fs::read(restored.source_path.unwrap()).unwrap(),
            b"print('original')"
        );
        assert!(restored
            .path
            .starts_with(&second.root.to_string_lossy().to_string()));
        assert_eq!(second.list::<Script>("removed_scripts").unwrap().len(), 1);
        assert_eq!(
            second.load_runs().unwrap()[0].script_id.as_deref(),
            Some(script.id.as_str())
        );
        assert_eq!(
            fs::read(second.root.join("logs").join(&run_id).join("output.bin")).unwrap(),
            b"saved history"
        );
        // Re-exporting a reimported original must not collide with an older originals entry.
        library::relocate(&second, &script.id, &source.to_string_lossy()).unwrap();
        export(&second, &root.join("second.zip")).unwrap();
        fs::write(root.join("bad.zip"), b"broken").unwrap();
        assert!(import(&second, &root.join("bad.zip")).is_err());
        assert_eq!(second.load_scripts().unwrap().len(), 1);
        assert_eq!(fs::read(source).unwrap(), b"print('original')");
        drop((first, second));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn failed_directory_swap_rolls_back_files_and_library() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        let root = std::env::temp_dir().join(format!("rscripto-rollback-{}", new_id()));
        fs::create_dir(&root).unwrap();
        let original = root.join("tool.cmd");
        fs::write(&original, b"@echo original").unwrap();
        let store = Store::open(root.join("data")).unwrap();
        library::add(&store, vec![original.to_string_lossy().into()]).unwrap();
        let script = store.load_scripts().unwrap().remove(0);
        export(&store, &root.join("package.zip")).unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(store.root.join("logs"))
            .unwrap();
        let error = import(&store, &root.join("package.zip")).unwrap_err();
        assert!(error.contains("已回滚"), "{error}");
        assert_eq!(store.load_scripts().unwrap()[0].id, script.id);
        assert_eq!(fs::read(script.path).unwrap(), b"@echo original");
        assert_eq!(fs::read(original).unwrap(), b"@echo original");
        drop((lock, store));
        fs::remove_dir_all(root).unwrap();
    }
}
