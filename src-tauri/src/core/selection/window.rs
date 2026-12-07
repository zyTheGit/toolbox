//! 划词悬浮窗生命周期与跨显示器防溢出定位。

use tauri::{
    AppHandle, LogicalSize, Manager, Monitor, PhysicalPosition, Position, Size, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

pub const POPOVER_LABEL: &str = "selection-popover";
pub const POPOVER_TITLE: &str = "划词翻译";

const ICON_WIDTH: f64 = 42.0;
const ICON_HEIGHT: f64 = 42.0;
const CARD_WIDTH: f64 = 360.0;
const CARD_HEIGHT: f64 = 260.0;
const EDGE_MARGIN: i32 = 8;

/// 确保 `selection-popover` 窗口已创建；若已存在则直接复用。
pub fn ensure_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    if let Some(win) = app.get_webview_window(POPOVER_LABEL) {
        return Ok(win);
    }

    let win = WebviewWindowBuilder::new(
        app,
        POPOVER_LABEL,
        WebviewUrl::App("index.html?window=selection".into()),
    )
    .title(POPOVER_TITLE)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .visible(false)
    .focused(false)
    .inner_size(ICON_WIDTH, ICON_HEIGHT)
    .build()
    .map_err(|e| format!("创建划词悬浮窗失败: {e}"))?;

    let app_handle = app.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            super::hide(&app_handle);
        }
        WindowEvent::Focused(false) => {
            super::on_focus_lost(&app_handle);
        }
        _ => {}
    });

    Ok(win)
}

/// 在指定物理坐标附近显示 42x42 悬浮图标（不抢占当前前台窗口焦点）。
pub fn show_icon_at(app: &AppHandle, phys_x: i32, phys_y: i32) {
    let Ok(win) = ensure_window(app) else {
        return;
    };
    let _ = win.set_size(Size::Logical(LogicalSize::new(ICON_WIDTH, ICON_HEIGHT)));
    let (clamped_x, clamped_y) = clamp_to_monitor(app, phys_x, phys_y, ICON_WIDTH, ICON_HEIGHT);
    let _ = win.set_position(Position::Physical(PhysicalPosition::new(
        clamped_x, clamped_y,
    )));
    let _ = win.show();
}

/// 展开为 360x260 翻译结果卡片，并聚焦以支持 Esc 快捷键与失焦自动隐藏。
pub fn expand_to_card(app: &AppHandle, fallback_phys: (i32, i32)) {
    let Ok(win) = ensure_window(app) else {
        return;
    };
    let (base_x, base_y) = win
        .outer_position()
        .map(|pos| (pos.x, pos.y))
        .unwrap_or(fallback_phys);

    let _ = win.set_size(Size::Logical(LogicalSize::new(CARD_WIDTH, CARD_HEIGHT)));
    let (clamped_x, clamped_y) = clamp_to_monitor(app, base_x, base_y, CARD_WIDTH, CARD_HEIGHT);
    let _ = win.set_position(Position::Physical(PhysicalPosition::new(
        clamped_x, clamped_y,
    )));
    let _ = win.show();
    let _ = win.set_focus();
}

/// 隐藏悬浮窗。
pub fn hide_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(POPOVER_LABEL) {
        let _ = win.hide();
    }
}

/// 判断鼠标当前是否位于悬浮窗矩形内（用于延后图标自动隐藏）。
pub fn is_cursor_inside_popover(app: &AppHandle) -> bool {
    let Some(win) = app.get_webview_window(POPOVER_LABEL) else {
        return false;
    };
    let (Ok(pos), Ok(size), Ok(cursor)) =
        (win.outer_position(), win.outer_size(), app.cursor_position())
    else {
        return false;
    };
    let cx = cursor.x.round() as i32;
    let cy = cursor.y.round() as i32;
    cx >= pos.x
        && cy >= pos.y
        && cx <= pos.x.saturating_add(size.width as i32)
        && cy <= pos.y.saturating_add(size.height as i32)
}

fn find_monitor_at(app: &AppHandle, phys_x: i32, phys_y: i32) -> Option<Monitor> {
    if let Ok(monitors) = app.available_monitors() {
        for monitor in monitors {
            let area = monitor.work_area();
            let left = area.position.x;
            let top = area.position.y;
            let right = left.saturating_add(area.size.width as i32);
            let bottom = top.saturating_add(area.size.height as i32);
            if phys_x >= left && phys_x <= right && phys_y >= top && phys_y <= bottom {
                return Some(monitor);
            }
        }
    }
    app.primary_monitor().ok().flatten()
}

fn clamp_to_monitor(
    app: &AppHandle,
    phys_x: i32,
    phys_y: i32,
    logical_w: f64,
    logical_h: f64,
) -> (i32, i32) {
    let Some(monitor) = find_monitor_at(app, phys_x, phys_y) else {
        return (phys_x, phys_y);
    };
    let scale = monitor.scale_factor();
    let phys_w = (logical_w * scale).round() as i32;
    let phys_h = (logical_h * scale).round() as i32;
    let area = monitor.work_area();

    let min_x = area.position.x + EDGE_MARGIN;
    let min_y = area.position.y + EDGE_MARGIN;
    let max_x = area
        .position
        .x
        .saturating_add(area.size.width as i32)
        .saturating_sub(phys_w + EDGE_MARGIN)
        .max(min_x);
    let max_y = area
        .position
        .y
        .saturating_add(area.size.height as i32)
        .saturating_sub(phys_h + EDGE_MARGIN)
        .max(min_y);

    (phys_x.clamp(min_x, max_x), phys_y.clamp(min_y, max_y))
}
