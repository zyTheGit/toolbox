//! 系统级划词悬浮翻译核心模块：状态管理、悬浮图标/卡片调度与翻译编排。

#[cfg(not(target_os = "windows"))]
mod stub;
mod window;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(not(target_os = "windows"))]
use stub as platform;
#[cfg(target_os = "windows")]
use windows as platform;

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::models::{AppConfig, TranslateRequest, WordDictEntry};
use crate::state::{push_warning, AppState};

const MAX_SELECTION_CHARS: usize = 4000;
const ICON_AUTO_HIDE_MS: u64 = 4500;
const ICON_HOVER_EXTEND_MS: u64 = 1500;
const FOCUS_LOSS_GRACE_MS: u64 = 250;

/// 推送给划词悬浮窗前端的状态载荷。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SelectionPopoverPayload {
    pub mode: String,
    pub pinned: bool,
    pub source_text: String,
    pub translated_text: String,
    pub provider_name: String,
    pub direction: String,
    pub error: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dict: Option<WordDictEntry>,
}

impl SelectionPopoverPayload {
    fn hidden() -> Self {
        Self {
            mode: "hidden".into(),
            pinned: false,
            source_text: String::new(),
            translated_text: String::new(),
            provider_name: String::new(),
            direction: String::new(),
            error: String::new(),
            dict: None,
        }
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct OpenInMainPayload {
    source_text: String,
    translated_text: String,
}

struct SelectionRuntime {
    initialized: bool,
    enabled: bool,
    blacklist: Vec<String>,
    payload: SelectionPopoverPayload,
    target_hwnd: isize,
    last_pos: (i32, i32),
    generation: u64,
    card_opened_at: Option<Instant>,
}

impl SelectionRuntime {
    fn new() -> Self {
        Self {
            initialized: false,
            enabled: false,
            blacklist: Vec::new(),
            payload: SelectionPopoverPayload::hidden(),
            target_hwnd: 0,
            last_pos: (0, 0),
            generation: 0,
            card_opened_at: None,
        }
    }
}

static RUNTIME: OnceLock<Mutex<SelectionRuntime>> = OnceLock::new();

fn runtime() -> &'static Mutex<SelectionRuntime> {
    RUNTIME.get_or_init(|| Mutex::new(SelectionRuntime::new()))
}

fn emit_state(app: &AppHandle, payload: &SelectionPopoverPayload) {
    let _ = app.emit("selection-state", payload);
}

/// 初始化划词监听（幂等，仅首次调用启动平台钩子）并应用配置。
pub fn init(app: &AppHandle, config: &AppConfig) {
    let should_start = {
        let mut rt = runtime().lock();
        if rt.initialized {
            false
        } else {
            rt.initialized = true;
            true
        }
    };
    if should_start {
        platform::start_listener(app.clone());
    }
    apply(app, config);
}

/// 更新启用状态与黑名单快照；若禁用则立即隐藏浮窗。
pub fn apply(app: &AppHandle, config: &AppConfig) {
    let enabled = config.selection_translate.enabled;
    let blacklist: Vec<String> = config
        .selection_translate
        .blacklist
        .iter()
        .map(|item| item.trim().to_lowercase())
        .filter(|item| !item.is_empty())
        .collect();

    {
        let mut rt = runtime().lock();
        rt.enabled = enabled;
        rt.blacklist = blacklist;
    }

    if !enabled {
        hide(app);
    }
}

/// 读取当前悬浮窗状态快照。
pub fn current_state() -> SelectionPopoverPayload {
    runtime().lock().payload.clone()
}

/// 切换悬浮卡片钉住状态。
pub fn set_pin(app: &AppHandle, pinned: bool) {
    let payload = {
        let mut rt = runtime().lock();
        rt.payload.pinned = pinned;
        rt.payload.clone()
    };
    emit_state(app, &payload);
}

/// 隐藏划词悬浮窗并重置状态。
pub fn hide(app: &AppHandle) {
    let payload = {
        let mut rt = runtime().lock();
        rt.generation = rt.generation.wrapping_add(1);
        rt.payload = SelectionPopoverPayload::hidden();
        rt.card_opened_at = None;
        rt.payload.clone()
    };
    emit_state(app, &payload);
    window::hide_window(app);
}

/// 点击悬浮图标后触发：展开卡片 → 取词 → 翻译 → 更新结果并按配置记录历史。
pub async fn trigger_translate(app: AppHandle) -> Result<(), String> {
    let (target_hwnd, last_pos, generation, loading_payload) = {
        let mut rt = runtime().lock();
        rt.generation = rt.generation.wrapping_add(1);
        let gen = rt.generation;
        rt.card_opened_at = Some(Instant::now());
        rt.payload = SelectionPopoverPayload {
            mode: "loading".into(),
            pinned: rt.payload.pinned,
            source_text: String::new(),
            translated_text: String::new(),
            provider_name: String::new(),
            direction: String::new(),
            error: String::new(),
            dict: None,
        };
        (rt.target_hwnd, rt.last_pos, gen, rt.payload.clone())
    };

    emit_state(&app, &loading_payload);
    window::expand_to_card(&app, last_pos);

    let app_for_capture = app.clone();
    let captured = tauri::async_runtime::spawn_blocking(move || {
        platform::capture_selected_text(&app_for_capture, target_hwnd)
    })
    .await
    .map_err(|e| format!("取词任务异常: {e}"))?;

    let text: String = captured.trim().chars().take(MAX_SELECTION_CHARS).collect();
    if text.is_empty() {
        let still_same = runtime().lock().generation == generation;
        if still_same {
            hide(&app);
        }
        return Ok(());
    }

    let config = {
        let state = app.state::<AppState>();
        state.config()
    };

    let request = TranslateRequest {
        text: text.clone(),
        direction: "auto".into(),
        provider: None,
    };
    let outcome = crate::core::translate::translate(&request, &config).await;

    // 若翻译耗时期间用户已隐藏或触发了新的划词，则丢弃过期结果。
    let current_gen = runtime().lock().generation;
    if current_gen != generation {
        return Ok(());
    }

    match outcome {
        Ok(res) => {
            if config.history.enabled {
                let state = app.state::<AppState>();
                if let Err(err) = state.history.add(&text, &res, config.history.max_entries) {
                    push_warning(&state.warnings, format!("保存划词翻译历史失败: {err}"));
                }
            }
            let direction = if res.source == "zh" { "zh2en" } else { "en2zh" }.to_string();
            let payload = {
                let mut rt = runtime().lock();
                if rt.generation != generation {
                    return Ok(());
                }
                rt.payload = SelectionPopoverPayload {
                    mode: "result".into(),
                    pinned: rt.payload.pinned,
                    source_text: text,
                    translated_text: res.text,
                    provider_name: res.provider_name,
                    direction,
                    error: String::new(),
                    dict: res.dict,
                };
                rt.payload.clone()
            };
            emit_state(&app, &payload);
        }
        Err(err) => {
            let payload = {
                let mut rt = runtime().lock();
                if rt.generation != generation {
                    return Ok(());
                }
                rt.payload = SelectionPopoverPayload {
                    mode: "error".into(),
                    pinned: rt.payload.pinned,
                    source_text: text,
                    translated_text: String::new(),
                    provider_name: String::new(),
                    direction: String::new(),
                    error: err,
                    dict: None,
                };
                rt.payload.clone()
            };
            emit_state(&app, &payload);
        }
    }

    Ok(())
}

/// 打开主窗口并把当前划词译文同步到主翻译页。
pub fn open_in_main(app: &AppHandle, source_text: String, translated_text: String) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    let _ = app.emit(
        "selection-open-in-main",
        OpenInMainPayload {
            source_text,
            translated_text,
        },
    );
    let pinned = runtime().lock().payload.pinned;
    if !pinned {
        hide(app);
    }
}

/// 平台鼠标钩子识别到划词手势后触发：弹出小图标并启动超时自动隐藏。
pub(crate) fn on_selection_gesture(app: &AppHandle, x: i32, y: i32, target_id: isize) {
    let icon_pos = (x + 10, y + 12);
    let (generation, payload) = {
        let mut rt = runtime().lock();
        if !rt.enabled {
            return;
        }
        if rt.payload.pinned && matches!(rt.payload.mode.as_str(), "loading" | "result" | "error") {
            return;
        }
        rt.generation = rt.generation.wrapping_add(1);
        let gen = rt.generation;
        rt.target_hwnd = target_id;
        rt.last_pos = icon_pos;
        rt.card_opened_at = None;
        rt.payload = SelectionPopoverPayload {
            mode: "icon".into(),
            pinned: false,
            source_text: String::new(),
            translated_text: String::new(),
            provider_name: String::new(),
            direction: String::new(),
            error: String::new(),
            dict: None,
        };
        (gen, rt.payload.clone())
    };

    emit_state(app, &payload);
    window::show_icon_at(app, icon_pos.0, icon_pos.1);

    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(ICON_AUTO_HIDE_MS)).await;
        loop {
            let should_check = {
                let rt = runtime().lock();
                rt.generation == generation && rt.payload.mode == "icon"
            };
            if !should_check {
                return;
            }
            if window::is_cursor_inside_popover(&app_handle) {
                tokio::time::sleep(Duration::from_millis(ICON_HOVER_EXTEND_MS)).await;
                continue;
            }
            hide(&app_handle);
            return;
        }
    });
}

/// 悬浮窗失去焦点时触发：未钉住且处于可关闭状态时自动隐藏。
pub(crate) fn on_focus_lost(app: &AppHandle) {
    let should_hide = {
        let rt = runtime().lock();
        if rt.payload.pinned {
            return;
        }
        let in_grace = rt
            .card_opened_at
            .map(|t| t.elapsed() < Duration::from_millis(FOCUS_LOSS_GRACE_MS))
            .unwrap_or(false);
        if in_grace {
            return;
        }
        matches!(rt.payload.mode.as_str(), "result" | "error" | "icon")
    };
    if should_hide {
        hide(app);
    }
}

/// 检查当前是否启用划词翻译且前台进程不在黑名单中。
pub(crate) fn is_enabled_and_allowed(process_name_lower: &str) -> bool {
    let rt = runtime().lock();
    if !rt.enabled {
        return false;
    }
    !rt.blacklist.iter().any(|item| item == process_name_lower)
}
