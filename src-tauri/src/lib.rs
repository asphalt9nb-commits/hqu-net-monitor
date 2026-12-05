mod autostart;
mod dpapi;
mod login_window;
mod net_speed;
mod taskbar_widget;
mod tray;

use chrono::{Local, Utc};
use dpapi::SavedCredentials;
use hqu_core::alerts::{AlertTracker, PendingNotification, evaluate_alert_level};
use hqu_core::sam_client::{SamFetchError, SamHttpClient};
use hqu_core::sam_parser::{diagnose_sam_page, is_login_or_expired_page, parse_sam_response};
use hqu_core::storage::Storage;
use hqu_core::{
    AppConfig, AppStatePayload, ConnectionStatus, CustomParserRules, DiagnosticResult,
    DisplayFormat, NetSpeed, TrafficSnapshot, UsageHistory, format_taskbar_display,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use taskbar_widget::{TaskbarWidgetEvent, TaskbarWidgetState};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

struct RuntimeState {
    config: AppConfig,
    status: ConnectionStatus,
    snapshot: Option<TrafficSnapshot>,
    history: UsageHistory,
    cookie_header: String,
    net_speed: NetSpeed,
    alert_tracker: AlertTracker,
    last_error: Option<String>,
    last_raw_html: Option<String>,
    last_raw_url: Option<String>,
    last_poll_at: Option<Instant>,
}

pub struct AppController {
    storage: Storage,
    http_client: SamHttpClient,
    inner: Mutex<RuntimeState>,
}

impl AppController {
    fn new(app_data_dir: std::path::PathBuf) -> Self {
        let storage = Storage::new(app_data_dir);
        let mut config = storage.load_config();
        config.auto_start = autostart::is_autostart_enabled();
        if config
            .flow_page_url
            .as_deref()
            .map(|u| u.contains("entry.jsp"))
            .unwrap_or(false)
        {
            config.flow_page_url = None;
            let _ = storage.save_config(&config);
        }

        let cached_snap = storage.load_cached_snapshot();
        let history = storage.load_history();
        let initial_status = if config.demo_mode {
            ConnectionStatus::Demo
        } else if cached_snap.is_some() {
            ConnectionStatus::OfflineCached
        } else {
            ConnectionStatus::NotConfigured
        };

        let http_client = SamHttpClient::new().expect("failed to initialize HTTP client");

        Self {
            storage,
            http_client,
            inner: Mutex::new(RuntimeState {
                config,
                status: initial_status,
                snapshot: cached_snap,
                history,
                cookie_header: String::new(),
                net_speed: NetSpeed::default(),
                alert_tracker: AlertTracker::default(),
                last_error: None,
                last_raw_html: None,
                last_raw_url: None,
                last_poll_at: None,
            }),
        }
    }

    fn build_payload(&self) -> AppStatePayload {
        let st = self.inner.lock().unwrap();
        let today = Local::now().date_naive();

        let (status, snapshot, history_ref_owned) = if st.config.demo_mode {
            let demo_snap = TrafficSnapshot::demo_snapshot();
            let demo_hist = UsageHistory::demo_history();
            (ConnectionStatus::Demo, Some(demo_snap), Some(demo_hist))
        } else {
            (st.status, st.snapshot.clone(), None)
        };

        let mut snapshot = snapshot;
        if let Some(ref mut snap) = snapshot {
            snap.recompute_derived(today);
        }

        let trend = match history_ref_owned {
            Some(ref dh) => dh.build_trend_summary(snapshot.as_ref(), today),
            None => st.history.build_trend_summary(snapshot.as_ref(), today),
        };

        let alert_level = evaluate_alert_level(status, snapshot.as_ref(), &st.config);
        let (taskbar_text, taskbar_subtext, taskbar_progress) = format_taskbar_display(
            status,
            snapshot.as_ref(),
            st.config.display_format,
            &st.net_speed,
        );

        let saved_creds = dpapi::load_credentials(&self.storage.credentials_path());
        let has_saved_credentials = saved_creds.is_some();
        let saved_username = saved_creds.map(|c| c.username);

        AppStatePayload {
            status,
            alert_level,
            snapshot,
            trend,
            net_speed: st.net_speed.clone(),
            config: st.config.clone(),
            has_saved_credentials,
            saved_username,
            last_error: st.last_error.clone(),
            taskbar_text,
            taskbar_subtext,
            taskbar_progress,
        }
    }

    fn sync_ui(&self, app: &AppHandle) -> AppStatePayload {
        let payload = self.build_payload();

        taskbar_widget::update_widget(TaskbarWidgetState {
            visible: payload.config.show_taskbar_widget,
            text: payload.taskbar_text.clone(),
            subtext: payload.taskbar_subtext.clone(),
            progress: payload.taskbar_progress,
            alert_level: payload.alert_level,
            position: payload.config.taskbar_position,
            offset_x: payload.config.taskbar_offset_x,
        });

        tray::update_tray_visuals(app, &payload);
        let _ = app.emit("state-updated", &payload);
        payload
    }

    fn dispatch_notification(app: &AppHandle, note: PendingNotification) {
        let (title, body) = match note {
            PendingNotification::LowTrafficWarning {
                remaining_gb,
                percent,
            } => (
                "校园网流量偏低提醒",
                format!(
                    "当前仅剩余 {} GB（{}%），请注意合理分配本周期流量。",
                    remaining_gb, percent
                ),
            ),
            PendingNotification::LowTrafficCritical {
                remaining_gb,
                percent,
            } => (
                "校园网流量告急！",
                format!(
                    "当前仅剩余 {} GB（{}%），即将用尽，请及时关注或变更套餐。",
                    remaining_gb, percent
                ),
            ),
            PendingNotification::SessionExpired => (
                "校园网登录会话已过期",
                "点击任务栏流量条或托盘图标，重新输入验证码即可恢复实时监控。".to_string(),
            ),
        };

        let _ = app.notification().builder().title(title).body(body).show();
    }

    fn apply_fresh_snapshot(
        &self,
        app: &AppHandle,
        mut snap: TrafficSnapshot,
        resolved_url: String,
    ) -> AppStatePayload {
        let today = Local::now().date_naive();
        snap.recompute_derived(today);

        let pending_note = {
            let mut st = self.inner.lock().unwrap();
            st.status = ConnectionStatus::Online;
            st.last_error = None;
            st.last_poll_at = Some(Instant::now());
            st.history.record_snapshot(&snap, today);

            if st.config.flow_page_url.as_deref() != Some(resolved_url.as_str()) {
                st.config.flow_page_url = Some(resolved_url);
                let _ = self.storage.save_config(&st.config);
            }

            let _ = self.storage.save_cached_snapshot(&snap);
            let _ = self.storage.save_history(&st.history);

            st.snapshot = Some(snap);
            let cfg_clone = st.config.clone();
            let snap_clone = st.snapshot.clone();
            st.alert_tracker.check_traffic(
                ConnectionStatus::Online,
                snap_clone.as_ref(),
                &cfg_clone,
                Utc::now(),
            )
        };

        if let Some(note) = pending_note {
            Self::dispatch_notification(app, note);
        }

        self.sync_ui(app)
    }

    async fn poll_once(&self, app: &AppHandle) -> Result<AppStatePayload, String> {
        let (demo_mode, target_url, portal_url, cookie_header, custom_rules) = {
            let st = self.inner.lock().unwrap();
            (
                st.config.demo_mode,
                st.config
                    .flow_page_url
                    .clone()
                    .unwrap_or_else(|| st.config.portal_url.clone()),
                st.config.portal_url.clone(),
                st.cookie_header.clone(),
                st.config.custom_rules.clone(),
            )
        };

        if demo_mode {
            return Ok(self.sync_ui(app));
        }

        if cookie_header.trim().is_empty() {
            let mut st = self.inner.lock().unwrap();
            st.last_poll_at = Some(Instant::now());
            if st.snapshot.is_some() {
                st.status = ConnectionStatus::SessionExpired;
            } else {
                st.status = ConnectionStatus::NotConfigured;
            }
            drop(st);
            return Ok(self.sync_ui(app));
        }

        match self
            .http_client
            .fetch_traffic(&target_url, &portal_url, &cookie_header, &custom_rules)
            .await
        {
            Ok((snap, resolved_url)) => Ok(self.apply_fresh_snapshot(app, snap, resolved_url)),
            Err(SamFetchError::SessionExpired) => {
                let pending_note = {
                    let mut st = self.inner.lock().unwrap();
                    st.status = ConnectionStatus::SessionExpired;
                    st.last_error = Some("会话已过期，请点击登录重新输入验证码".to_string());
                    st.last_poll_at = Some(Instant::now());
                    let cfg_clone = st.config.clone();
                    let snap_clone = st.snapshot.clone();
                    st.alert_tracker.check_traffic(
                        ConnectionStatus::SessionExpired,
                        snap_clone.as_ref(),
                        &cfg_clone,
                        Utc::now(),
                    )
                };
                if let Some(note) = pending_note {
                    Self::dispatch_notification(app, note);
                }
                Ok(self.sync_ui(app))
            }
            Err(SamFetchError::NetworkOffline(err_msg)) => {
                {
                    let mut st = self.inner.lock().unwrap();
                    st.status = ConnectionStatus::OfflineCached;
                    st.last_error = Some(format!("当前未连接校园网或无法访问 SAM：{}", err_msg));
                    st.last_poll_at = Some(Instant::now());
                }
                Ok(self.sync_ui(app))
            }
            Err(SamFetchError::ParseFailed { url, html }) => {
                {
                    let mut st = self.inner.lock().unwrap();
                    st.last_raw_url = Some(url);
                    st.last_raw_html = Some(html);
                    st.last_error =
                        Some("已连接 SAM 但未匹配到流量字段，可在「设置 → 页面校准」一键诊断".to_string());
                    st.last_poll_at = Some(Instant::now());
                }
                Ok(self.sync_ui(app))
            }
            Err(SamFetchError::NoCookies) => {
                {
                    let mut st = self.inner.lock().unwrap();
                    st.status = ConnectionStatus::NotConfigured;
                }
                Ok(self.sync_ui(app))
            }
        }
    }

    fn open_login(&self, app: &AppHandle, browse_only: bool) -> Result<(), String> {
        let portal_url = {
            let st = self.inner.lock().unwrap();
            st.config.portal_url.clone()
        };
        let creds = dpapi::load_credentials(&self.storage.credentials_path());

        login_window::open_sam_login_window(
            app,
            &portal_url,
            creds,
            !browse_only,
            |app_handle, loaded_url, cookie_header, auto_close| {
                if cookie_header.trim().is_empty() {
                    return;
                }
                tauri::async_runtime::spawn(async move {
                    let controller = app_handle.state::<Arc<AppController>>();
                    let (portal_url, custom_rules) = {
                        let mut st = controller.inner.lock().unwrap();
                        st.cookie_header = cookie_header.clone();
                        (st.config.portal_url.clone(), st.config.custom_rules.clone())
                    };

                    if let Ok((snap, resolved_url)) = controller
                        .http_client
                        .fetch_traffic(&loaded_url, &portal_url, &cookie_header, &custom_rules)
                        .await
                    {
                        controller.apply_fresh_snapshot(&app_handle, snap, resolved_url);
                        if auto_close {
                            login_window::close_sam_login_window(&app_handle);
                            tray::show_popup_near(&app_handle, None);
                        }
                    }
                });
            },
            |app_handle, cap, cookie_header, auto_close| {
                tauri::async_runtime::spawn(async move {
                    let controller = app_handle.state::<Arc<AppController>>();
                    let custom_rules = {
                        let mut st = controller.inner.lock().unwrap();
                        if !cookie_header.trim().is_empty() {
                            st.cookie_header = cookie_header.clone();
                        }
                        st.last_raw_url = Some(cap.url.clone());
                        st.last_raw_html = Some(cap.body.clone());
                        st.config.custom_rules.clone()
                    };

                    if is_login_or_expired_page(&cap.body, &cap.url) {
                        return;
                    }

                    if let Some(snap) = parse_sam_response(&cap.body, &cap.url, &custom_rules) {
                        controller.apply_fresh_snapshot(&app_handle, snap, cap.url);
                        if auto_close {
                            login_window::close_sam_login_window(&app_handle);
                            tray::show_popup_near(&app_handle, None);
                        }
                    }
                });
            },
        )
    }
}

#[tauri::command]
fn get_app_state(controller: State<'_, Arc<AppController>>) -> AppStatePayload {
    controller.build_payload()
}

#[tauri::command]
async fn refresh_now(
    app: AppHandle,
    controller: State<'_, Arc<AppController>>,
) -> Result<AppStatePayload, String> {
    controller.poll_once(&app).await
}

#[tauri::command]
async fn open_login_window(
    app: AppHandle,
    controller: State<'_, Arc<AppController>>,
    browse_only: bool,
) -> Result<(), String> {
    controller.open_login(&app, browse_only)
}

#[tauri::command]
fn update_config(
    app: AppHandle,
    controller: State<'_, Arc<AppController>>,
    mut config: AppConfig,
) -> Result<AppStatePayload, String> {
    config.refresh_interval_minutes = config.refresh_interval_minutes.clamp(1, 120);
    if config.portal_url.trim().is_empty() {
        config.portal_url = "http://sam.hqu.edu.cn".to_string();
    }

    let autostart_changed = {
        let st = controller.inner.lock().unwrap();
        st.config.auto_start != config.auto_start
    };
    if autostart_changed {
        autostart::set_autostart(config.auto_start)?;
    }

    {
        let mut st = controller.inner.lock().unwrap();
        st.config = config.clone();
        if config.demo_mode {
            st.status = ConnectionStatus::Demo;
        } else if st.status == ConnectionStatus::Demo {
            st.status = if st.snapshot.is_some() {
                ConnectionStatus::OfflineCached
            } else {
                ConnectionStatus::NotConfigured
            };
        }
        controller
            .storage
            .save_config(&st.config)
            .map_err(|e| format!("保存配置失败: {}", e))?;
    }

    Ok(controller.sync_ui(&app))
}

#[tauri::command]
fn save_credentials(
    app: AppHandle,
    controller: State<'_, Arc<AppController>>,
    username: String,
    password: String,
) -> Result<AppStatePayload, String> {
    if username.trim().is_empty() || password.is_empty() {
        return Err("学号和密码不能为空".to_string());
    }
    let creds = SavedCredentials {
        username: username.trim().to_string(),
        password,
    };
    dpapi::save_credentials(&controller.storage.credentials_path(), &creds)?;
    Ok(controller.sync_ui(&app))
}

#[tauri::command]
fn clear_credentials(
    app: AppHandle,
    controller: State<'_, Arc<AppController>>,
) -> Result<AppStatePayload, String> {
    dpapi::clear_credentials(&controller.storage.credentials_path())?;
    Ok(controller.sync_ui(&app))
}

#[tauri::command]
async fn diagnose_current_page(
    app: AppHandle,
    controller: State<'_, Arc<AppController>>,
) -> Result<DiagnosticResult, String> {
    // If the login window is open, ask our same-origin iframe walker to emit a fresh snapshot first
    if login_window::trigger_force_capture(&app) {
        tokio::time::sleep(Duration::from_millis(450)).await;
    }

    let (target_url, cookie_header, portal_url, custom_rules, captured) = {
        let st = controller.inner.lock().unwrap();
        let open_info = login_window::read_open_login_window_cookies(&app);
        let cookies = match &open_info {
            Some((_, c)) if !c.is_empty() => c.clone(),
            _ => st.cookie_header.clone(),
        };
        // Prefer user-selected flow_page_url over the outer /selfservice/ shell
        let target = st
            .config
            .flow_page_url
            .clone()
            .or_else(|| st.last_raw_url.clone())
            .or_else(|| open_info.map(|(u, _)| u))
            .unwrap_or_else(|| st.config.portal_url.clone());

        (
            target,
            cookies,
            st.config.portal_url.clone(),
            st.config.custom_rules.clone(),
            st.last_raw_url.clone().zip(st.last_raw_html.clone()),
        )
    };

    // If we have a captured inner-iframe or XHR body, diagnose it directly first!
    if let Some((ref cap_url, ref cap_body)) = captured {
        let is_outer_shell = cap_body.contains("shandiantu") && !cap_body.contains("剩余");
        if !is_outer_shell && !cap_body.trim().is_empty() {
            let diag = diagnose_sam_page(cap_body, cap_url, &custom_rules);
            if let Some(ref snap) = diag.parsed {
                controller.apply_fresh_snapshot(&app, snap.clone(), cap_url.clone());
            }
            return Ok(diag);
        }
    }

    if cookie_header.trim().is_empty() {
        if let Some((u, h)) = captured {
            return Ok(diagnose_sam_page(&h, &u, &custom_rules));
        }
        return Err("当前尚无有效会话 Cookie，请先点击「打开 SAM 登录窗」完成登录再诊断。".to_string());
    }

    match controller
        .http_client
        .fetch_traffic(&target_url, &portal_url, &cookie_header, &custom_rules)
        .await
    {
        Ok((snap, resolved_url)) => {
            controller.apply_fresh_snapshot(&app, snap.clone(), resolved_url.clone());
            Ok(DiagnosticResult {
                url: resolved_url,
                is_login_page: false,
                parsed: Some(snap),
                candidate_links: vec![],
                sanitized_excerpt: "当前页面已成功解析流量数据，无需额外校准。".to_string(),
                parse_notes: vec!["解析成功！已自动同步最新流量并保存目标页面地址。".to_string()],
            })
        }
        Err(SamFetchError::ParseFailed { url, html }) => {
            Ok(diagnose_sam_page(&html, &url, &custom_rules))
        }
        Err(SamFetchError::SessionExpired) => Ok(DiagnosticResult {
            url: target_url,
            is_login_page: true,
            parsed: None,
            candidate_links: vec![],
            sanitized_excerpt: String::new(),
            parse_notes: vec!["页面处于未登录或会话过期状态，请先在登录窗中输入验证码登录。".to_string()],
        }),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
fn test_parse_html(html: String, url: String, rules: CustomParserRules) -> DiagnosticResult {
    let _ = (is_login_or_expired_page(&html, &url), parse_sam_response(&html, &url, &rules));
    diagnose_sam_page(&html, &url, &rules)
}

#[tauri::command]
fn hide_main_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("hqu-net-monitor"));

            let controller = Arc::new(AppController::new(data_dir));
            app.manage(controller.clone());

            let initial_payload = controller.build_payload();

            // 1. Setup System Tray Icon & Menu
            let ctrl_tray = controller.clone();
            tray::setup_tray(
                app.handle(),
                initial_payload.config.show_taskbar_widget,
                initial_payload.config.auto_start,
                move |app_handle, menu_id| match menu_id {
                    tray::MENU_REFRESH => {
                        let c = ctrl_tray.clone();
                        let ah = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = c.poll_once(&ah).await;
                        });
                    }
                    tray::MENU_LOGIN => {
                        let _ = ctrl_tray.open_login(app_handle, false);
                    }
                    tray::MENU_PORTAL => {
                        let _ = ctrl_tray.open_login(app_handle, true);
                    }
                    tray::MENU_TOGGLE_WIDGET => {
                        {
                            let mut st = ctrl_tray.inner.lock().unwrap();
                            st.config.show_taskbar_widget = !st.config.show_taskbar_widget;
                            let _ = ctrl_tray.storage.save_config(&st.config);
                        }
                        ctrl_tray.sync_ui(app_handle);
                    }
                    tray::MENU_AUTOSTART => {
                        let target = {
                            let st = ctrl_tray.inner.lock().unwrap();
                            !st.config.auto_start
                        };
                        if autostart::set_autostart(target).is_ok() {
                            {
                                let mut st = ctrl_tray.inner.lock().unwrap();
                                st.config.auto_start = target;
                                let _ = ctrl_tray.storage.save_config(&st.config);
                            }
                            ctrl_tray.sync_ui(app_handle);
                        }
                    }
                    tray::MENU_DASHBOARD => {
                        tray::show_popup_near(app_handle, None);
                    }
                    tray::MENU_QUIT => {
                        app_handle.exit(0);
                    }
                    _ => {}
                },
            )
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

            // 2. Spawn Native Win32 Taskbar Embedded Widget
            let app_for_widget = app.handle().clone();
            let ctrl_for_widget = controller.clone();
            taskbar_widget::spawn_widget(
                TaskbarWidgetState {
                    visible: initial_payload.config.show_taskbar_widget,
                    text: initial_payload.taskbar_text.clone(),
                    subtext: initial_payload.taskbar_subtext.clone(),
                    progress: initial_payload.taskbar_progress,
                    alert_level: initial_payload.alert_level,
                    position: initial_payload.config.taskbar_position,
                    offset_x: initial_payload.config.taskbar_offset_x,
                },
                move |evt| match evt {
                    TaskbarWidgetEvent::LeftClick { anchor_x, anchor_y } => {
                        tray::toggle_popup_near(&app_for_widget, Some((anchor_x, anchor_y)));
                    }
                    TaskbarWidgetEvent::DoubleClick | TaskbarWidgetEvent::MenuRefresh => {
                        let c = ctrl_for_widget.clone();
                        let ah = app_for_widget.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = c.poll_once(&ah).await;
                        });
                    }
                    TaskbarWidgetEvent::MenuOpenLogin => {
                        let _ = ctrl_for_widget.open_login(&app_for_widget, false);
                    }
                    TaskbarWidgetEvent::MenuOpenDashboard { anchor_x, anchor_y } => {
                        tray::show_popup_near(&app_for_widget, Some((anchor_x, anchor_y)));
                    }
                    TaskbarWidgetEvent::MenuHideWidget => {
                        {
                            let mut st = ctrl_for_widget.inner.lock().unwrap();
                            st.config.show_taskbar_widget = false;
                            let _ = ctrl_for_widget.storage.save_config(&st.config);
                        }
                        ctrl_for_widget.sync_ui(&app_for_widget);
                    }
                    TaskbarWidgetEvent::MenuQuit => {
                        app_for_widget.exit(0);
                    }
                },
            );

            controller.sync_ui(app.handle());

            // 3. Background Polling & Campus Network Reconnect Loop
            let app_poll = app.handle().clone();
            let ctrl_poll = controller.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(15)).await;

                    let (should_poll, is_offline, portal_url, has_cookie) = {
                        let st = ctrl_poll.inner.lock().unwrap();
                        if st.config.demo_mode {
                            (false, false, st.config.portal_url.clone(), false)
                        } else {
                            let interval =
                                Duration::from_secs(st.config.refresh_interval_minutes.max(1) as u64 * 60);
                            let due = st
                                .last_poll_at
                                .map(|t| t.elapsed() >= interval)
                                .unwrap_or(true);
                            (
                                due,
                                st.status == ConnectionStatus::OfflineCached,
                                st.config.portal_url.clone(),
                                !st.cookie_header.trim().is_empty(),
                            )
                        }
                    };

                    if !has_cookie {
                        continue;
                    }

                    if should_poll {
                        let _ = ctrl_poll.poll_once(&app_poll).await;
                    } else if is_offline {
                        // Fast reconnect detection when returning to campus network
                        if ctrl_poll.http_client.is_portal_reachable(&portal_url).await {
                            let _ = ctrl_poll.poll_once(&app_poll).await;
                        }
                    }
                }
            });

            // 4. On-Demand Lightweight Net Speed Sampler (only active when speed mode is selected)
            let app_speed = app.handle().clone();
            let ctrl_speed = controller.clone();
            tauri::async_runtime::spawn(async move {
                let mut sampler = net_speed::NetSpeedSampler::new();
                loop {
                    let needs_speed = {
                        let st = ctrl_speed.inner.lock().unwrap();
                        st.config.display_format == DisplayFormat::RemainingWithSpeed
                    };
                    if needs_speed {
                        let spd = sampler.sample();
                        {
                            let mut st = ctrl_speed.inner.lock().unwrap();
                            st.net_speed = spd;
                        }
                        ctrl_speed.sync_ui(&app_speed);
                        tokio::time::sleep(Duration::from_millis(1500)).await;
                    } else {
                        tokio::time::sleep(Duration::from_secs(3)).await;
                    }
                }
            });

            // On very first run (no cached snapshot), show the compact dashboard so the user immediately sees how to log in
            if initial_payload.snapshot.is_none() && !initial_payload.config.demo_mode {
                tray::show_popup_near(app.handle(), None);
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            refresh_now,
            open_login_window,
            update_config,
            save_credentials,
            clear_credentials,
            diagnose_current_page,
            test_parse_html,
            hide_main_window,
            quit_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running HQU NetMonitor");
}
