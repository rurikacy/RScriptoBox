use crate::{commands::AppState, library, models::AppResult};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{
    menu::MenuBuilder,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, State,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use windows::{
    core::{w, PCWSTR},
    Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
};

// Keep local executable choices out of portable database and WebDAV backups.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    editor: Editor,
    pub close_to_tray: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(tag = "mode", content = "path", rename_all = "lowercase")]
enum Editor {
    #[default]
    Vscode,
    System,
    Custom(String),
}

impl Preferences {
    pub fn load(root: &Path) -> Self {
        fs::read(root.join("desktop.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn save(&self, root: &Path) -> AppResult<()> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        let tmp = root.join("desktop.json.tmp");
        fs::write(&tmp, bytes)
            .and_then(|_| fs::rename(tmp, root.join("desktop.json")))
            .map_err(|e| format!("无法保存桌面偏好：{e}"))
    }

    pub fn editor_path(&self) -> AppResult<Option<PathBuf>> {
        match &self.editor {
            Editor::Vscode => Ok(find_vscode()),
            Editor::System => Ok(None),
            Editor::Custom(path) => checked_editor(path).map(Some),
        }
    }
}

fn checked_editor(value: &str) -> AppResult<PathBuf> {
    let path = library::local_path(value, true)?;
    if path.is_file()
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        Ok(path)
    } else {
        Err("请选择本地文本编辑器的 .exe 文件".into())
    }
}

fn find_vscode() -> Option<PathBuf> {
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut buf = [0u16; 260];
        let mut bytes = std::mem::size_of_val(&buf) as u32;
        let result = unsafe {
            RegGetValueW(
                hive,
                w!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\Code.exe"),
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if result.is_ok() {
            let value = String::from_utf16_lossy(&buf);
            if let Ok(path) = checked_editor(value.trim_end_matches('\0').trim_matches('"')) {
                return Some(path);
            }
        }
    }
    [
        ("LOCALAPPDATA", r"Programs\Microsoft VS Code\Code.exe"),
        ("ProgramFiles", r"Microsoft VS Code\Code.exe"),
        ("ProgramFiles(x86)", r"Microsoft VS Code\Code.exe"),
    ]
    .into_iter()
    .filter_map(|(key, suffix)| std::env::var_os(key).map(|root| PathBuf::from(root).join(suffix)))
    .find_map(|path| checked_editor(path.to_str()?).ok())
}

#[tauri::command]
pub fn get_desktop_preferences(state: State<'_, AppState>) -> Preferences {
    Preferences::load(&state.store.root)
}

#[tauri::command]
pub async fn update_desktop_preferences(
    app: AppHandle,
    state: State<'_, AppState>,
    choice: String,
) -> AppResult<Preferences> {
    let root = &state.store.root;
    let mut prefs = Preferences::load(root);
    match choice.as_str() {
        "tray" => prefs.close_to_tray = true,
        "exit" => prefs.close_to_tray = false,
        "vscode" => prefs.editor = Editor::Vscode,
        "system" => prefs.editor = Editor::System,
        "custom" => {
            let Some(file) = app
                .dialog()
                .file()
                .set_title("选择你信任的文本编辑器")
                .add_filter("应用程序", &["exe"])
                .blocking_pick_file()
            else {
                return Ok(prefs);
            };
            let path = file.into_path().map_err(|e| e.to_string())?;
            let path = checked_editor(&path.to_string_lossy())?;
            prefs.editor = Editor::Custom(path.to_string_lossy().into_owned());
        }
        _ => return Err("未知桌面偏好".into()),
    }
    prefs.save(root)?;
    Ok(prefs)
}

const TRAY_ID: &str = "main-tray";

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if window.show().is_ok() {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }
}

pub fn ensure_tray(app: &AppHandle) -> tauri::Result<()> {
    if app.tray_by_id(TRAY_ID).is_none() {
        let menu = MenuBuilder::new(app)
            .text("show-main", "打开主窗口")
            .text("quit-app", "退出程序")
            .build()?;
        let mut builder = TrayIconBuilder::with_id(TRAY_ID)
            .tooltip("RScriptoBox")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_tray_icon_event(|tray, event| {
                if matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                ) {
                    show_main(tray.app_handle());
                }
            })
            .on_menu_event(|app, event| match event.id().as_ref() {
                "show-main" => show_main(app),
                "quit-app" if !confirm_busy_exit(app, &app.state::<AppState>()) => app.exit(0),
                _ => {}
            });
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
        builder.build(app)?;
    }
    Ok(())
}

pub fn confirm_busy_exit(app: &AppHandle, state: &AppState) -> bool {
    let installing = state.runtimes.has_mutation_lock().unwrap_or(true);
    if !installing && state.runner.active_count() == 0 {
        return false;
    }
    show_main(app);
    let message = if installing {
        "存在正在安装或待复检的环境。退出后安装可能继续，下次启动仍需复检。活动脚本将强制停止。是否退出？"
    } else {
        "仍有脚本运行。退出会强制结束任务树，脚本的数据写入可能中断。是否退出？"
    };
    let runner = state.runner.clone();
    let app = app.clone();
    app.dialog()
        .message(message)
        .title("退出 RScriptoBox")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancel)
        .show(move |confirmed| {
            if confirmed {
                runner.stop_all();
                std::thread::spawn(move || {
                    for _ in 0..100 {
                        if runner.active_count() == 0 {
                            app.exit(0);
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    app.dialog()
                        .message("任务尚未完成停止，请检查任务状态后重试退出。")
                        .title("等待任务停止")
                        .show(|_| {});
                });
            }
        });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_preferences_default_to_vscode_and_exit_and_round_trip() {
        let root = std::env::temp_dir().join(crate::models::new_id());
        fs::create_dir(&root).unwrap();
        let mut prefs = Preferences::load(&root);
        assert!(matches!(prefs.editor, Editor::Vscode));
        assert!(!prefs.close_to_tray);
        prefs.editor = Editor::System;
        prefs.save(&root).unwrap();
        assert!(Preferences::load(&root).editor_path().unwrap().is_none());
        let editor = root.join("My Editor.EXE");
        fs::write(&editor, []).unwrap();
        prefs.editor = Editor::Custom(editor.to_string_lossy().into_owned());
        prefs.close_to_tray = true;
        prefs.save(&root).unwrap();
        let loaded = Preferences::load(&root);
        assert!(loaded.close_to_tray);
        assert!(loaded.editor_path().unwrap().unwrap().is_file());
        fs::remove_file(editor).unwrap();
        assert!(loaded.editor_path().is_err());
        assert!(checked_editor(root.join("desktop.json").to_str().unwrap()).is_err());
        assert!(checked_editor("editor.exe").is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
