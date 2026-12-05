use hqu_core::{AlertLevel, TaskbarPosition};

#[derive(Debug, Clone)]
pub struct TaskbarWidgetState {
    pub visible: bool,
    pub text: String,
    pub subtext: Option<String>,
    pub progress: Option<f64>,
    pub alert_level: AlertLevel,
    pub position: TaskbarPosition,
    pub offset_x: i32,
}

impl Default for TaskbarWidgetState {
    fn default() -> Self {
        Self {
            visible: true,
            text: "未登录 SAM".to_string(),
            subtext: None,
            progress: None,
            alert_level: AlertLevel::Inactive,
            position: TaskbarPosition::TaskbarRight,
            offset_x: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum TaskbarWidgetEvent {
    LeftClick { anchor_x: i32, anchor_y: i32 },
    DoubleClick,
    MenuRefresh,
    MenuOpenLogin,
    MenuOpenDashboard { anchor_x: i32, anchor_y: i32 },
    MenuHideWidget,
    MenuQuit,
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::{Arc, Mutex, OnceLock};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DIB_RGB_COLORS,
        DrawTextW, FW_MEDIUM, FW_SEMIBOLD, GetDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
        TRANSPARENT, ANTIALIASED_QUALITY, DEFAULT_CHARSET, DEFAULT_PITCH,
        DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
        FindWindowExW, FindWindowW, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics,
        GetWindowRect, IsWindowVisible, LoadCursorW, PostMessageW, RegisterClassW, SetForegroundWindow,
        SetTimer, SetWindowPos, ShowWindow, TrackPopupMenu, TranslateMessage, UpdateLayeredWindow,
        CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, IDC_HAND, MF_SEPARATOR, MF_STRING, MSG,
        SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, TPM_BOTTOMALIGN,
        TPM_LEFTALIGN, TPM_RETURNCMD, ULW_ALPHA, WM_APP, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
        WM_MOUSEMOVE, WM_MOUSELEAVE, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    const WM_UPDATE_STATE: u32 = WM_APP + 10;
    const TIMER_SYNC_ID: usize = 1;

    const CMD_REFRESH: u32 = 1001;
    const CMD_LOGIN: u32 = 1002;
    const CMD_DASHBOARD: u32 = 1003;
    const CMD_HIDE: u32 = 1004;
    const CMD_QUIT: u32 = 1005;

    struct SharedWidget {
        state: Mutex<TaskbarWidgetState>,
        hovered: Mutex<bool>,
        hwnd: Mutex<isize>,
        callback: Box<dyn Fn(TaskbarWidgetEvent) + Send + Sync>,
    }

    static WIDGET_GLOBAL: OnceLock<Arc<SharedWidget>> = OnceLock::new();

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn is_taskbar_light_theme() -> bool {
        let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let val_name = to_wide("SystemUsesLightTheme");
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
            .is_err()
            {
                return false;
            }
            let mut data: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            let ok = RegQueryValueExW(
                hkey,
                PCWSTR(val_name.as_ptr()),
                None,
                None,
                Some(&mut data as *mut u32 as *mut u8),
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            ok && data != 0
        }
    }

    fn is_foreground_fullscreen(self_hwnd: HWND, taskbar_hwnd: HWND) -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() || fg == self_hwnd || fg == taskbar_hwnd {
                return false;
            }
            let mut rect = RECT::default();
            if GetWindowRect(fg, &mut rect).is_err() {
                return false;
            }
            let screen_w = GetSystemMetrics(SM_CXSCREEN);
            let screen_h = GetSystemMetrics(SM_CYSCREEN);
            rect.left <= 0 && rect.top <= 0 && rect.right >= screen_w && rect.bottom >= screen_h
        }
    }

    fn compute_widget_rect(
        hwnd: HWND,
        state: &TaskbarWidgetState,
    ) -> Option<(i32, i32, i32, i32, bool)> {
        unsafe {
            let shell_cls = to_wide("Shell_TrayWnd");
            let tray_hwnd = FindWindowW(PCWSTR(shell_cls.as_ptr()), None).ok()?;
            if !IsWindowVisible(tray_hwnd).as_bool() {
                return None;
            }
            if is_foreground_fullscreen(hwnd, tray_hwnd) {
                return None;
            }

            let mut tb_rect = RECT::default();
            GetWindowRect(tray_hwnd, &mut tb_rect).ok()?;
            let tb_h = tb_rect.bottom - tb_rect.top;
            let screen_h = GetSystemMetrics(SM_CYSCREEN);
            // If taskbar is auto-hidden off-screen
            if tb_rect.top >= screen_h - 4 || tb_h < 24 {
                return None;
            }

            let dpi = GetDpiForWindow(tray_hwnd).max(96) as f32;
            let scale = dpi / 96.0;

            let char_count = state.text.chars().count().max(6) as f32;
            let base_w = if state.subtext.is_some() {
                122.0_f32.max(char_count * 10.5 + 26.0)
            } else {
                104.0_f32.max(char_count * 10.0 + 24.0)
            };
            let w = (base_w * scale).round() as i32;
            let h = ((tb_h - (6.0 * scale).round() as i32).max((32.0 * scale).round() as i32))
                .min(tb_h - 2);

            let notify_cls = to_wide("TrayNotifyWnd");
            let notify_hwnd =
                FindWindowExW(tray_hwnd, None, PCWSTR(notify_cls.as_ptr()), None).ok();
            let mut notify_rect = RECT::default();
            let has_notify = notify_hwnd
                .and_then(|nh| GetWindowRect(nh, &mut notify_rect).ok())
                .is_some();

            let pad = (8.0 * scale).round() as i32;
            let (x, y) = match state.position {
                TaskbarPosition::TaskbarRight => {
                    let right_anchor = if has_notify {
                        notify_rect.left - pad
                    } else {
                        tb_rect.right - (220.0 * scale).round() as i32
                    };
                    let x = right_anchor - w + state.offset_x;
                    let y = tb_rect.top + (tb_h - h) / 2;
                    (x, y)
                }
                TaskbarPosition::TaskbarLeft => {
                    let x = tb_rect.left + (140.0 * scale).round() as i32 + state.offset_x;
                    let y = tb_rect.top + (tb_h - h) / 2;
                    (x, y)
                }
                TaskbarPosition::FloatingOverlay => {
                    let right_anchor = if has_notify {
                        notify_rect.right - pad
                    } else {
                        tb_rect.right - (16.0 * scale).round() as i32
                    };
                    let x = right_anchor - w + state.offset_x;
                    let y = tb_rect.top - h - (8.0 * scale).round() as i32;
                    (x, y)
                }
            };

            let light_theme = is_taskbar_light_theme();
            Some((x, y, w, h, light_theme))
        }
    }

    /// Composite a rounded rectangle with smooth anti-aliased edges onto a BGRA premultiplied buffer.
    fn draw_rounded_rect_bgra(
        buf: &mut [u8],
        width: i32,
        height: i32,
        rx: f32,
        ry: f32,
        rw: f32,
        rh: f32,
        radius: f32,
        rgba: [u8; 4],
    ) {
        let x0 = (rx.floor() as i32 - 1).max(0);
        let y0 = (ry.floor() as i32 - 1).max(0);
        let x1 = ((rx + rw).ceil() as i32 + 1).min(width);
        let y1 = ((ry + rh).ceil() as i32 + 1).min(height);

        let cx = rx + rw * 0.5;
        let cy = ry + rh * 0.5;
        let hx = (rw * 0.5 - radius).max(0.0);
        let hy = (rh * 0.5 - radius).max(0.0);

        let src_a_base = rgba[3] as f32 / 255.0;

        for py in y0..y1 {
            for px in x0..x1 {
                let dx = ((px as f32 + 0.5) - cx).abs() - hx;
                let dy = ((py as f32 + 0.5) - cy).abs() - hy;
                let dist = (dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0)) - radius;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let sa = src_a_base * cov;
                let idx = ((py * width + px) * 4) as usize;
                let inv = 1.0 - sa;
                // Buffer is premultiplied BGRA
                let db = buf[idx] as f32;
                let dg = buf[idx + 1] as f32;
                let dr = buf[idx + 2] as f32;
                let da = buf[idx + 3] as f32;

                buf[idx] = (rgba[2] as f32 * sa + db * inv).round().clamp(0.0, 255.0) as u8;
                buf[idx + 1] = (rgba[1] as f32 * sa + dg * inv).round().clamp(0.0, 255.0) as u8;
                buf[idx + 2] = (rgba[0] as f32 * sa + dr * inv).round().clamp(0.0, 255.0) as u8;
                buf[idx + 3] = (sa * 255.0 + da * inv).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    /// Render anti-aliased text via a scratch grayscale DIB and composite with true alpha onto target BGRA buffer.
    unsafe fn draw_text_true_alpha(
        dst_buf: &mut [u8],
        width: i32,
        height: i32,
        text: &str,
        rect: RECT,
        font_height: i32,
        bold: bool,
        rgb: [u8; 3],
    ) {
        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(screen_dc);

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let dib = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) {
            Ok(bmp) => bmp,
            Err(_) => {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
                return;
            }
        };

        let old_bmp = SelectObject(mem_dc, dib);
        let scratch = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, (width * height * 4) as usize);
        scratch.fill(0);

        let face = to_wide("Microsoft YaHei UI");
        let font = CreateFontW(
            -font_height,
            0,
            0,
            0,
            if bold { FW_SEMIBOLD.0 as i32 } else { FW_MEDIUM.0 as i32 },
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            ANTIALIASED_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            PCWSTR(face.as_ptr()),
        );
        let old_font = SelectObject(mem_dc, font);
        SetBkMode(mem_dc, TRANSPARENT);
        SetTextColor(mem_dc, COLORREF(0x00FF_FFFF));

        let mut wide: Vec<u16> = OsStr::new(text).encode_wide().collect();
        let mut draw_rect = rect;
        DrawTextW(
            mem_dc,
            &mut wide,
            &mut draw_rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        // Composite grayscale alpha coverage from scratch green channel onto premultiplied BGRA dst_buf
        for i in (0..scratch.len()).step_by(4) {
            let cov_u8 = scratch[i + 1];
            if cov_u8 == 0 {
                continue;
            }
            let sa = cov_u8 as f32 / 255.0;
            let inv = 1.0 - sa;
            let db = dst_buf[i] as f32;
            let dg = dst_buf[i + 1] as f32;
            let dr = dst_buf[i + 2] as f32;
            let da = dst_buf[i + 3] as f32;

            dst_buf[i] = (rgb[2] as f32 * sa + db * inv).round().clamp(0.0, 255.0) as u8;
            dst_buf[i + 1] = (rgb[1] as f32 * sa + dg * inv).round().clamp(0.0, 255.0) as u8;
            dst_buf[i + 2] = (rgb[0] as f32 * sa + dr * inv).round().clamp(0.0, 255.0) as u8;
            dst_buf[i + 3] = (sa * 255.0 + da * inv).round().clamp(0.0, 255.0) as u8;
        }

        SelectObject(mem_dc, old_font);
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(font);
        let _ = DeleteObject(dib);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
    }

    unsafe fn paint_and_position(hwnd: HWND) {
        let Some(shared) = WIDGET_GLOBAL.get() else {
            return;
        };
        let state = shared.state.lock().unwrap().clone();
        let hovered = *shared.hovered.lock().unwrap();

        if !state.visible {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return;
        }

        let Some((x, y, w, h, light_theme)) = compute_widget_rect(hwnd, &state) else {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return;
        };

        let dpi = GetDpiForWindow(hwnd).max(96) as f32;
        let scale = dpi / 96.0;

        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let dib = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) {
            Ok(bmp) => bmp,
            Err(_) => {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
                return;
            }
        };

        let old_bmp = SelectObject(mem_dc, dib);
        let buf = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, (w * h * 4) as usize);
        buf.fill(0);

        // Background pill (subtle click-capture alpha=2 even when idle so mouse hover/clicks hit cleanly,
        // and crisp Fluent frosted pill when hovered or floating)
        let bg_rgba: [u8; 4] = if state.position == TaskbarPosition::FloatingOverlay {
            if light_theme {
                [248, 250, 252, if hovered { 242 } else { 228 }]
            } else {
                [24, 28, 38, if hovered { 242 } else { 224 }]
            }
        } else if hovered {
            if light_theme {
                [0, 0, 0, 18]
            } else {
                [255, 255, 255, 22]
            }
        } else {
            // Very slight alpha ensures Win32 hit-testing catches clicks on the entire pill
            if light_theme {
                [0, 0, 0, 2]
            } else {
                [255, 255, 255, 2]
            }
        };

        draw_rounded_rect_bgra(
            buf,
            w,
            h,
            1.0,
            1.0,
            (w - 2) as f32,
            (h - 2) as f32,
            6.0 * scale,
            bg_rgba,
        );

        let accent: [u8; 3] = match state.alert_level {
            AlertLevel::Normal => [34, 197, 94],    // emerald
            AlertLevel::Warning => [245, 158, 11],  // amber
            AlertLevel::Critical => [239, 68, 68],  // red
            AlertLevel::Inactive => [148, 163, 184], // muted slate
        };

        let text_rgb: [u8; 3] = match state.alert_level {
            AlertLevel::Warning => if light_theme { [180, 83, 9] } else { [251, 191, 36] },
            AlertLevel::Critical => if light_theme { [220, 38, 38] } else { [248, 113, 113] },
            AlertLevel::Inactive => if light_theme { [100, 116, 139] } else { [148, 163, 184] },
            AlertLevel::Normal => if light_theme { [15, 23, 42] } else { [248, 250, 252] },
        };

        let subtext_rgb: [u8; 3] = if light_theme { [71, 85, 105] } else { [148, 163, 184] };

        // Status dot on the left of the text or clean progress bar at the bottom
        let pad_x = (10.0 * scale).round() as i32;
        if let Some(ref sub) = state.subtext {
            // Two-line compact layout (traffic on top, live speed below)
            let top_rect = RECT {
                left: pad_x / 2,
                top: (2.0 * scale).round() as i32,
                right: w - pad_x / 2,
                bottom: h / 2 + (1.0 * scale).round() as i32,
            };
            let bot_rect = RECT {
                left: pad_x / 2,
                top: h / 2 - (1.0 * scale).round() as i32,
                right: w - pad_x / 2,
                bottom: h - (2.0 * scale).round() as i32,
            };
            draw_text_true_alpha(
                buf,
                w,
                h,
                &state.text,
                top_rect,
                (12.5 * scale).round() as i32,
                true,
                text_rgb,
            );
            draw_text_true_alpha(
                buf,
                w,
                h,
                sub,
                bot_rect,
                (10.5 * scale).round() as i32,
                false,
                subtext_rgb,
            );
        } else {
            // Single-line crisp text + sleek 3px rounded progress bar underneath
            let bar_h = (3.0 * scale).max(2.0);
            let bar_margin_bottom = (4.5 * scale).round();
            let text_rect = RECT {
                left: pad_x / 2,
                top: (1.0 * scale).round() as i32,
                right: w - pad_x / 2,
                bottom: h - (bar_margin_bottom + bar_h + 1.0) as i32,
            };
            draw_text_true_alpha(
                buf,
                w,
                h,
                &state.text,
                text_rect,
                (13.0 * scale).round() as i32,
                true,
                text_rgb,
            );

            // Progress bar track + fill
            let bar_w = (w - pad_x * 2).max(20) as f32;
            let bar_x = pad_x as f32;
            let bar_y = h as f32 - bar_margin_bottom - bar_h;
            let track_rgba = if light_theme {
                [15, 23, 42, 34]
            } else {
                [255, 255, 255, 38]
            };
            draw_rounded_rect_bgra(
                buf,
                w,
                h,
                bar_x,
                bar_y,
                bar_w,
                bar_h,
                bar_h * 0.5,
                track_rgba,
            );

            if let Some(progress) = state.progress {
                let fill_w = (bar_w * progress.clamp(0.0, 1.0) as f32).max(if progress > 0.0 {
                    bar_h
                } else {
                    0.0
                });
                if fill_w > 0.5 {
                    draw_rounded_rect_bgra(
                        buf,
                        w,
                        h,
                        bar_x,
                        bar_y,
                        fill_w,
                        bar_h,
                        bar_h * 0.5,
                        [accent[0], accent[1], accent[2], 245],
                    );
                }
            }
        }

        let dst_pt = POINT { x, y };
        let win_size = SIZE { cx: w, cy: h };
        let src_pt = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        let _ = UpdateLayeredWindow(
            hwnd,
            screen_dc,
            Some(&dst_pt),
            Some(&win_size),
            mem_dc,
            Some(&src_pt),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );

        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(dib);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TIMER => {
                if let Some(shared) = WIDGET_GLOBAL.get() {
                    let mut h = shared.hovered.lock().unwrap();
                    if *h {
                        let mut pt = POINT::default();
                        let mut rc = RECT::default();
                        if GetCursorPos(&mut pt).is_ok() && GetWindowRect(hwnd, &mut rc).is_ok() {
                            let inside = pt.x >= rc.left
                                && pt.x <= rc.right
                                && pt.y >= rc.top
                                && pt.y <= rc.bottom;
                            if !inside {
                                *h = false;
                            }
                        }
                    }
                }
                paint_and_position(hwnd);
                LRESULT(0)
            }
            WM_UPDATE_STATE | WM_SETTINGCHANGE => {
                paint_and_position(hwnd);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                if let Some(shared) = WIDGET_GLOBAL.get() {
                    let mut h = shared.hovered.lock().unwrap();
                    if !*h {
                        *h = true;
                        drop(h);
                        paint_and_position(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                if let Some(shared) = WIDGET_GLOBAL.get() {
                    let mut h = shared.hovered.lock().unwrap();
                    if *h {
                        *h = false;
                        drop(h);
                        paint_and_position(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                if let Some(shared) = WIDGET_GLOBAL.get() {
                    let mut rect = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut rect);
                    let anchor_x = (rect.left + rect.right) / 2;
                    let anchor_y = rect.top;
                    (shared.callback)(TaskbarWidgetEvent::LeftClick { anchor_x, anchor_y });
                }
                LRESULT(0)
            }
            WM_LBUTTONDBLCLK => {
                if let Some(shared) = WIDGET_GLOBAL.get() {
                    (shared.callback)(TaskbarWidgetEvent::DoubleClick);
                }
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                if let Some(shared) = WIDGET_GLOBAL.get() {
                    if let Ok(menu) = CreatePopupMenu() {
                        let add = |id: u32, label: &str| {
                            let w = to_wide(label);
                            let _ = AppendMenuW(menu, MF_STRING, id as usize, PCWSTR(w.as_ptr()));
                        };
                        add(CMD_REFRESH, "立即刷新流量");
                        add(CMD_LOGIN, "打开 SAM 登录 / 自助服务页");
                        add(CMD_DASHBOARD, "打开详情面板");
                        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                        add(CMD_HIDE, "隐藏任务栏内嵌条");
                        add(CMD_QUIT, "退出华大流量监控");

                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let _ = SetForegroundWindow(hwnd);
                        let cmd = TrackPopupMenu(
                            menu,
                            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                            pt.x,
                            pt.y,
                            0,
                            hwnd,
                            None,
                        )
                        .0 as u32;
                        let _ = DestroyMenu(menu);

                        let mut rect = RECT::default();
                        let _ = GetWindowRect(hwnd, &mut rect);
                        let anchor_x = (rect.left + rect.right) / 2;
                        let anchor_y = rect.top;

                        match cmd {
                            CMD_REFRESH => (shared.callback)(TaskbarWidgetEvent::MenuRefresh),
                            CMD_LOGIN => (shared.callback)(TaskbarWidgetEvent::MenuOpenLogin),
                            CMD_DASHBOARD => (shared.callback)(
                                TaskbarWidgetEvent::MenuOpenDashboard { anchor_x, anchor_y },
                            ),
                            CMD_HIDE => (shared.callback)(TaskbarWidgetEvent::MenuHideWidget),
                            CMD_QUIT => (shared.callback)(TaskbarWidgetEvent::MenuQuit),
                            _ => {}
                        }
                    }
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn spawn_widget<F>(initial: TaskbarWidgetState, callback: F)
    where
        F: Fn(TaskbarWidgetEvent) + Send + Sync + 'static,
    {
        let shared = Arc::new(SharedWidget {
            state: Mutex::new(initial),
            hovered: Mutex::new(false),
            hwnd: Mutex::new(0),
            callback: Box::new(callback),
        });
        let _ = WIDGET_GLOBAL.set(shared.clone());

        std::thread::spawn(move || unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let class_name = to_wide("HQUNetMonitorTaskbarWidget");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);

            let title = to_wide("HQU NetMonitor");
            let hwnd = match CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                0,
                0,
                120,
                36,
                None,
                None,
                hinst,
                None,
            ) {
                Ok(h) => h,
                Err(_) => return,
            };

            *shared.hwnd.lock().unwrap() = hwnd.0 as isize;
            paint_and_position(hwnd);
            // Refresh geometry, theme & fullscreen auto-hide every 600ms
            SetTimer(hwnd, TIMER_SYNC_ID, 600, None);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    }

    pub fn update_widget(next: TaskbarWidgetState) {
        if let Some(shared) = WIDGET_GLOBAL.get() {
            *shared.state.lock().unwrap() = next;
            let raw_hwnd = *shared.hwnd.lock().unwrap();
            if raw_hwnd != 0 {
                unsafe {
                    let hwnd = HWND(raw_hwnd as *mut std::ffi::c_void);
                    let _ = PostMessageW(hwnd, WM_UPDATE_STATE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_impl {
    use super::*;

    pub fn spawn_widget<F>(_initial: TaskbarWidgetState, _callback: F)
    where
        F: Fn(TaskbarWidgetEvent) + Send + Sync + 'static,
    {
    }

    pub fn update_widget(_next: TaskbarWidgetState) {}
}

pub use win_impl::{spawn_widget, update_widget};
