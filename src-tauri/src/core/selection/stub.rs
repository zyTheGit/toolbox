//! 非 Windows 平台的划词监听与取词占位实现。

use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;

/// 非 Windows 平台暂不注册全局鼠标钩子。
pub fn start_listener(_app: AppHandle) {}

/// 非 Windows 平台回退读取当前剪贴板文本。
pub fn capture_selected_text(app: &AppHandle, _target_hwnd: isize) -> String {
    app.clipboard()
        .read_text()
        .unwrap_or_default()
        .trim()
        .to_string()
}
