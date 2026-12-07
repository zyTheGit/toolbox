//! 划词悬浮翻译前端调用命令。

use tauri::{AppHandle, Emitter, Manager};

use crate::core;
use crate::core::selection::SelectionPopoverPayload;
use crate::state::AppState;

/// 触发划词取词并执行翻译。
#[tauri::command]
pub async fn selection_trigger_translate(app: AppHandle) -> Result<(), String> {
    core::selection::trigger_translate(app).await
}

/// 获取当前划词悬浮窗状态。
#[tauri::command]
pub fn selection_get_state() -> Result<SelectionPopoverPayload, String> {
    Ok(core::selection::current_state())
}

/// 设置划词悬浮卡片是否钉住。
#[tauri::command]
pub fn selection_set_pin(app: AppHandle, pinned: bool) -> Result<(), String> {
    core::selection::set_pin(&app, pinned);
    Ok(())
}

/// 隐藏划词悬浮窗。
#[tauri::command]
pub fn selection_hide(app: AppHandle) -> Result<(), String> {
    core::selection::hide(&app);
    Ok(())
}

/// 在主窗口打开并填入当前划词原文与译文。
#[tauri::command]
pub fn selection_open_in_main(
    app: AppHandle,
    source_text: String,
    translated_text: String,
) -> Result<(), String> {
    core::selection::open_in_main(&app, source_text, translated_text);
    Ok(())
}

/// 供托盘菜单与命令共用的划词开关切换。
pub fn toggle_selection_enabled(app: &AppHandle) -> Result<bool, String> {
    let state = app.state::<AppState>();
    state.ensure_writable()?;
    let enabled = {
        let _guard = state.config_save.lock();
        let mut next = state.config.read().clone();
        next.selection_translate.enabled = !next.selection_translate.enabled;
        let enabled = next.selection_translate.enabled;
        core::config::save(&state.paths, &next)?;
        *state.config.write() = next;
        state.bump_config_revision();
        enabled
    };

    let realized = state.config();
    core::selection::apply(app, &realized);
    let _ = app.emit("selection-enabled-changed", enabled);
    Ok(enabled)
}

/// 切换全局划词悬浮翻译开关，持久化配置并广播状态变更。
#[tauri::command]
pub fn selection_toggle_enabled(app: AppHandle) -> Result<bool, String> {
    toggle_selection_enabled(&app)
}

/// 代理拉取英文单词真人发音音频（返回 data URL）。
#[tauri::command]
pub async fn translate_word_audio(word: String, accent: String) -> Result<String, String> {
    core::translate::dict::fetch_pronunciation_audio(&word, &accent).await
}
