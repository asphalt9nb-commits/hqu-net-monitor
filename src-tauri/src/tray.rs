use hqu_core::{AlertLevel, AppStatePayload, ConnectionStatus, tray_icon::render_tray_icon_rgba};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, PhysicalPosition};

pub const TRAY_ID: &str = "hqu-net-tray";
pub const MENU_REFRESH: &str = "tray-refresh";
pub const MENU_LOGIN: &str = "tray-login";
pub const MENU_PORTAL: &str = "tray-portal";
pub const MENU_TOGGLE_WIDGET: &str = "tray-toggle-widget";
pub const MENU_AUTOSTART: &str = "tray-autostart";
pub const MENU_DASHBOARD: &str = "tray-dashboard";
pub const MENU_QUIT: &str = "tray-quit";

pub fn build_tooltip(state: &AppStatePayload) -> String {
    let status_label = match state.status {
        ConnectionStatus::Online => "在线",
        ConnectionStatus::OfflineCached => "离线缓存",
        ConnectionStatus::SessionExpired => "会话已过期",
        ConnectionStatus::NotConfigured => "未登录",
        ConnectionStatus::Demo => "演示模式",
    };

    if let Some(ref snap) = state.snapshot {
        let local_time = snap
            .fetched_at
            .with_timezone(&chrono::Local)
            .format("%H:%M");
        let mut lines = vec![
            format!("华大校园网流量监控（{}）", status_label),
            format!(
                "剩余流量：{:.2} GB / {:.2} GB ({:.1}%)",
                snap.remaining_gb(),
                snap.total_gb(),
                snap.remaining_percent
            ),
        ];
        if let (Some(daily_mb), Some(days)) = (snap.daily_budget_mb, snap.days_remaining) {
            lines.push(format!(
                "日均可用：{:.2} GB/天（周期剩 {} 天）",
                daily_mb / 1024.0,
                days
            ));
        }
        if let Some(bal) = snap.balance_yuan {
            lines.push(format!("账户余额：¥{:.2}", bal));
        }
        lines.push(format!("上次同步：{}", local_time));
        lines.join("\n")
    } else {
        format!(
            "华大校园网流量监控（{}）\n点击打开面板或登录 sam.hqu.edu.cn",
            status_label
        )
    }
}

pub fn setup_tray<F>(
    app: &AppHandle,
    show_widget: bool,
    autostart: bool,
    on_menu_action: F,
) -> Result<(), String>
where
    F: Fn(&AppHandle, &str) + Send + Sync + 'static,
{
    let refresh_i = MenuItem::with_id(app, MENU_REFRESH, "立即刷新流量", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let login_i = MenuItem::with_id(app, MENU_LOGIN, "登录 SAM（输入验证码）", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let portal_i = MenuItem::with_id(app, MENU_PORTAL, "打开校园网自助服务页", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let sep1 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let toggle_widget_i = CheckMenuItem::with_id(
        app,
        MENU_TOGGLE_WIDGET,
        "显示任务栏内嵌条",
        true,
        show_widget,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let autostart_i = CheckMenuItem::with_id(
        app,
        MENU_AUTOSTART,
        "开机自动启动",
        true,
        autostart,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let sep2 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let dash_i = MenuItem::with_id(app, MENU_DASHBOARD, "打开详情面板", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let quit_i = MenuItem::with_id(app, MENU_QUIT, "退出", true, None::<&str>)
        .map_err(|e| e.to_string())?;

    let menu = Menu::with_items(
        app,
        &[
            &refresh_i,
            &login_i,
            &portal_i,
            &sep1,
            &toggle_widget_i,
            &autostart_i,
            &sep2,
            &dash_i,
            &quit_i,
        ],
    )
    .map_err(|e| e.to_string())?;

    let (rgba, w, h) = render_tray_icon_rgba(None, AlertLevel::Inactive);
    let icon = Image::new_owned(rgba, w, h);

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("华大校园网流量监控")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| {
            on_menu_action(app, event.id().as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                position,
                ..
            } = event
            {
                toggle_popup_near(tray.app_handle(), Some((position.x as i32, position.y as i32)));
            }
        })
        .build(app)
        .map_err(|e| format!("创建系统托盘失败: {}", e))?;

    Ok(())
}

pub fn update_tray_visuals(app: &AppHandle, state: &AppStatePayload) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let (rgba, w, h) = render_tray_icon_rgba(state.taskbar_progress, state.alert_level);
        let icon = Image::new_owned(rgba, w, h);
        let _ = tray.set_icon(Some(icon));
        let _ = tray.set_tooltip(Some(build_tooltip(state)));
    }
}

/// Toggle the main Fluent popup card positioned cleanly right above the taskbar or tray icon.
pub fn toggle_popup_near(app: &AppHandle, anchor: Option<(i32, i32)>) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };

    if win.is_visible().unwrap_or(false) {
        let _ = win.hide();
        return;
    }

    position_popup_near(&win, anchor);
    let _ = win.show();
    let _ = win.set_focus();
}

pub fn show_popup_near(app: &AppHandle, anchor: Option<(i32, i32)>) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    position_popup_near(&win, anchor);
    let _ = win.show();
    let _ = win.set_focus();
}

fn position_popup_near(win: &tauri::WebviewWindow, anchor: Option<(i32, i32)>) {
    let Ok(win_size) = win.outer_size() else {
        return;
    };
    let w = win_size.width as i32;
    let h = win_size.height as i32;

    if let Ok(Some(monitor)) = win.primary_monitor() {
        let m_pos = monitor.position();
        let m_size = monitor.size();
        let scale = monitor.scale_factor();
        let margin = (12.0 * scale).round() as i32;
        let taskbar_est = (52.0 * scale).round() as i32;

        let (x, y) = match anchor {
            Some((ax, ay)) => {
                let px = (ax - w / 2)
                    .max(m_pos.x + margin)
                    .min(m_pos.x + m_size.width as i32 - w - margin);
                let py = (ay - h - margin)
                    .max(m_pos.y + margin)
                    .min(m_pos.y + m_size.height as i32 - h - taskbar_est);
                (px, py)
            }
            None => {
                let px = m_pos.x + m_size.width as i32 - w - margin;
                let py = m_pos.y + m_size.height as i32 - h - taskbar_est;
                (px, py)
            }
        };

        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}
