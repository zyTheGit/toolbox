//! Windows 平台划词监听与取词实现（WH_MOUSE_LL + UIA + 剪贴板回退）。

use std::path::Path;
use std::sync::mpsc::{self, SyncSender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;
use windows::core::PWSTR;
use windows::Win32::Foundation::{
    CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, S_FALSE, S_OK, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationTextPattern, IUIAutomationTextPattern2,
    IUIAutomationTextRangeArray, UIA_TextPattern2Id, UIA_TextPatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetDoubleClickTime, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetAncestor, GetClassNameW, GetForegroundWindow,
    GetMessageW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, SetForegroundWindow,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WindowFromPoint, GA_ROOT, MSG,
    MSLLHOOKSTRUCT, WH_MOUSE_LL, WM_LBUTTONDOWN, WM_LBUTTONUP,
};

#[derive(Clone, Copy)]
enum MouseEvent {
    Down { x: i32, y: i32 },
    Up { x: i32, y: i32 },
}

static HOOK_SENDER: OnceLock<SyncSender<MouseEvent>> = OnceLock::new();

struct ComGuard(bool);

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// 启动全局鼠标钩子线程与手势判定工作线程。
pub fn start_listener(app: AppHandle) {
    let (tx, rx) = mpsc::sync_channel::<MouseEvent>(64);
    let _ = HOOK_SENDER.set(tx);

    // 工作线程：顺序处理鼠标事件，避免阻塞低级钩子回调。
    std::thread::Builder::new()
        .name("selection-gesture-worker".into())
        .spawn(move || {
            let mut down_pos: Option<(i32, i32)> = None;
            let mut down_in_popover = false;
            let mut last_up: Option<(i32, i32, Instant)> = None;

            while let Ok(ev) = rx.recv() {
                match ev {
                    MouseEvent::Down { x, y } => {
                        down_in_popover = is_point_in_own_popover(x, y);
                        down_pos = if down_in_popover { None } else { Some((x, y)) };
                    }
                    MouseEvent::Up { x, y } => {
                        if down_in_popover || is_point_in_own_popover(x, y) {
                            down_pos = None;
                            down_in_popover = false;
                            last_up = None;
                            continue;
                        }

                        let is_drag = down_pos
                            .take()
                            .map(|(dx, dy)| (x - dx).abs() > 10 || (y - dy).abs() > 10)
                            .unwrap_or(false);

                        let dbl_ms = unsafe { GetDoubleClickTime() } as u128;
                        let is_double_click = !is_drag
                            && last_up
                                .map(|(lx, ly, at)| {
                                    at.elapsed().as_millis() <= dbl_ms
                                        && (x - lx).abs() <= 6
                                        && (y - ly).abs() <= 6
                                })
                                .unwrap_or(false);

                        if is_drag || is_double_click {
                            last_up = None;
                            if let Some(target_hwnd) = check_foreground_allowed() {
                                super::on_selection_gesture(&app, x, y, target_hwnd);
                            }
                        } else {
                            last_up = Some((x, y, Instant::now()));
                        }
                    }
                }
            }
        })
        .ok();

    // 钩子线程：安装 WH_MOUSE_LL 并运行 Win32 消息循环。
    std::thread::Builder::new()
        .name("selection-mouse-hook".into())
        .spawn(move || unsafe {
            let Ok(hook) = SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(mouse_hook_proc),
                HINSTANCE::default(),
                0,
            ) else {
                return;
            };
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWindowsHookEx(hook);
        })
        .ok();
}

unsafe extern "system" fn mouse_hook_proc(
    ncode: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if ncode >= 0 {
        let msg = wparam.0 as u32;
        if msg == WM_LBUTTONDOWN || msg == WM_LBUTTONUP {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let event = if msg == WM_LBUTTONDOWN {
                MouseEvent::Down {
                    x: info.pt.x,
                    y: info.pt.y,
                }
            } else {
                MouseEvent::Up {
                    x: info.pt.x,
                    y: info.pt.y,
                }
            };
            if let Some(sender) = HOOK_SENDER.get() {
                let _ = sender.try_send(event);
            }
        }
    }
    CallNextHookEx(None, ncode, wparam, lparam)
}

fn is_point_in_own_popover(x: i32, y: i32) -> bool {
    unsafe {
        let hwnd = WindowFromPoint(POINT { x, y });
        if hwnd.0.is_null() {
            return false;
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        let target = if root.0.is_null() { hwnd } else { root };

        let mut pid = 0u32;
        GetWindowThreadProcessId(target, Some(&mut pid));
        if pid != std::process::id() {
            return false;
        }
        let mut buf = [0u16; 64];
        let len = GetWindowTextW(target, &mut buf);
        if len <= 0 {
            return false;
        }
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        title == super::window::POPOVER_TITLE
    }
}

fn check_foreground_allowed() -> Option<isize> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }

        // 排除桌面与系统任务栏。
        let mut cls_buf = [0u16; 128];
        let cls_len = GetClassNameW(fg, &mut cls_buf);
        if cls_len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
            if matches!(
                cls.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "NotifyIconOverflowWindow"
            ) {
                return None;
            }
        }

        // 排除全屏应用（游戏、全屏视频等）。
        if is_fullscreen(fg) {
            return None;
        }

        // 检查进程名黑名单与总开关。
        let proc_name = foreground_process_name(fg)?;
        if !super::is_enabled_and_allowed(&proc_name) {
            return None;
        }

        Some(fg.0 as isize)
    }
}

unsafe fn is_fullscreen(hwnd: HWND) -> bool {
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return false;
    }
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    if monitor.0.is_null() {
        return false;
    }
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(monitor, &mut mi).as_bool() {
        return false;
    }
    let mr = mi.rcMonitor;
    rect.left <= mr.left && rect.top <= mr.top && rect.right >= mr.right && rect.bottom >= mr.bottom
}

unsafe fn foreground_process_name(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return None;
    }
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(
        handle,
        PROCESS_NAME_WIN32,
        PWSTR(buf.as_mut_ptr()),
        &mut len,
    )
    .is_ok();
    let _ = CloseHandle(handle);
    if !ok || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    let name = Path::new(&full)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&full)
        .to_lowercase();
    Some(name)
}

/// 采集当前选中文本：优先 UIA 无侵入取词，失败时回退到备份剪贴板 + Ctrl+C + 还原。
pub fn capture_selected_text(app: &AppHandle, target_hwnd: isize) -> String {
    if let Some(text) = try_uia_capture(target_hwnd) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    clipboard_fallback_capture(app, target_hwnd)
}

fn try_uia_capture(target_hwnd: isize) -> Option<String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _guard = ComGuard(hr == S_OK || hr == S_FALSE);

        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let element = uia.GetFocusedElement().ok().or_else(|| {
            if target_hwnd != 0 {
                uia.ElementFromHandle(HWND(target_hwnd as *mut _)).ok()
            } else {
                None
            }
        })?;

        if let Ok(pattern2) =
            element.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
        {
            if let Ok(ranges) = pattern2.GetSelection() {
                if let Some(text) = extract_text_ranges(&ranges) {
                    return Some(text);
                }
            }
        }

        if let Ok(pattern) =
            element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        {
            if let Ok(ranges) = pattern.GetSelection() {
                return extract_text_ranges(&ranges);
            }
        }

        None
    }
}

unsafe fn extract_text_ranges(ranges: &IUIAutomationTextRangeArray) -> Option<String> {
    let count = ranges.Length().ok()?;
    if count <= 0 {
        return None;
    }
    let mut out = String::new();
    for i in 0..count {
        if let Ok(range) = ranges.GetElement(i) {
            if let Ok(bstr) = range.GetText(-1) {
                let s = bstr.to_string();
                if !s.is_empty() {
                    if !out.is_empty() {
                        out.push('\n');
                    }
                    out.push_str(&s);
                }
            }
        }
    }
    if out.trim().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn clipboard_fallback_capture(app: &AppHandle, target_hwnd: isize) -> String {
    let old_clip = app.clipboard().read_text().ok();
    let _ = app.clipboard().write_text("");

    if target_hwnd != 0 {
        unsafe {
            let _ = SetForegroundWindow(HWND(target_hwnd as *mut _));
        }
        std::thread::sleep(Duration::from_millis(30));
    }

    send_ctrl_c();
    std::thread::sleep(Duration::from_millis(80));

    let captured = app
        .clipboard()
        .read_text()
        .unwrap_or_default()
        .trim()
        .to_string();

    let _ = app.clipboard().write_text(old_clip.unwrap_or_default());
    captured
}

fn key_input(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn send_ctrl_c() {
    let inputs = [
        // 释放可能残留的修饰键，避免组合成 Ctrl+Shift+C 等。
        key_input(VK_SHIFT, KEYEVENTF_KEYUP),
        key_input(VK_MENU, KEYEVENTF_KEYUP),
        key_input(VK_LWIN, KEYEVENTF_KEYUP),
        key_input(VK_RWIN, KEYEVENTF_KEYUP),
        // 发送 Ctrl+C。
        key_input(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
        key_input(VIRTUAL_KEY(b'C' as u16), KEYBD_EVENT_FLAGS(0)),
        key_input(VIRTUAL_KEY(b'C' as u16), KEYEVENTF_KEYUP),
        key_input(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}
