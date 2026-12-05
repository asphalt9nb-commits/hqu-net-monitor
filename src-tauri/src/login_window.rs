use crate::dpapi::SavedCredentials;
use std::time::Duration;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;

pub const LOGIN_WINDOW_LABEL: &str = "sam-login";

/// Build a safe initialization script that ONLY pre-fills saved username/password on login forms
/// and focuses the CAPTCHA input box for manual human entry. It never reads or solves CAPTCHAs.
fn build_autofill_script(creds: Option<&SavedCredentials>) -> String {
    let (user_json, pass_json) = match creds {
        Some(c) => (
            serde_json::to_string(&c.username).unwrap_or_else(|_| "\"\"".to_string()),
            serde_json::to_string(&c.password).unwrap_or_else(|_| "\"\"".to_string()),
        ),
        None => ("\"\"".to_string(), "\"\"".to_string()),
    };

    format!(
        r#"
(function() {{
  const savedUser = {user_json};
  const savedPass = {pass_json};

  function setInputValue(el, val) {{
    if (!el || !val) return;
    const proto = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value');
    if (proto && proto.set) {{
      proto.set.call(el, val);
    }} else {{
      el.value = val;
    }}
    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
  }}

  function tryAutofill() {{
    const pwd = document.querySelector('input[type="password"]');
    if (!pwd) return;

    if (savedUser) {{
      const userCandidates = [
        'input[name*="user" i]',
        'input[name*="account" i]',
        'input[name*="name" i]',
        'input[id*="user" i]',
        'input[id*="account" i]',
        'input[type="text"]'
      ];
      for (const sel of userCandidates) {{
        const el = document.querySelector(sel);
        if (el && el !== pwd && !/code|captcha|verify/i.test((el.name || '') + (el.id || ''))) {{
          if (!el.value) setInputValue(el, savedUser);
          break;
        }}
      }}
    }}

    if (savedPass && !pwd.value) {{
      setInputValue(pwd, savedPass);
    }}

    // Move focus directly to CAPTCHA input so the user can type it manually and hit Enter
    const captchaInput = document.querySelector(
      'input[name*="code" i], input[id*="code" i], input[name*="captcha" i], input[id*="captcha" i], input[placeholder*="验证码"]'
    );
    if (captchaInput && savedUser && savedPass) {{
      setTimeout(() => captchaInput.focus(), 180);
    }}
  }}

  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', tryAutofill);
  }} else {{
    tryAutofill();
  }}
  window.addEventListener('load', tryAutofill);
}})();
"#,
        user_json = user_json,
        pass_json = pass_json
    )
}

pub fn format_cookies_header(cookies: &[tauri::webview::Cookie<'_>]) -> String {
    cookies
        .iter()
        .map(|c| format!("{}={}", c.name(), c.value()))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Open (or focus) the embedded WebView2 manual login window for `sam.hqu.edu.cn`.
///
/// IMPORTANT on Windows:
/// 1. `WebviewWindowBuilder::build()` MUST run off the main UI thread (not inside a sync command),
///    otherwise WebView2 COM initialization deadlocks and leaves the window blank white.
/// 2. Using a dedicated `data_directory` allows passing `--proxy-bypass-list` safely without
///    conflicting with the `main` window's WebView2 environment (avoids `ERROR_INVALID_STATE`).
pub fn open_sam_login_window<F>(
    app: &AppHandle,
    portal_url: &str,
    creds: Option<SavedCredentials>,
    auto_close_on_success: bool,
    on_page_loaded: F,
) -> Result<(), String>
where
    F: Fn(AppHandle, String, String, bool) + Send + Sync + 'static,
{
    // Hide the always-on-top dashboard popup so it does not cover the login window
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.hide();
    }

    if let Some(existing) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
        let _ = existing.show();
        let _ = existing.unminimize();
        let _ = existing.set_focus();
        return Ok(());
    }

    let parsed_url = Url::parse(portal_url)
        .map_err(|e| format!("自助服务网址格式无效 ({}): {}", portal_url, e))?;

    let init_script = build_autofill_script(creds.as_ref());
    let app_for_thread = app.clone();
    let on_page_loaded = std::sync::Arc::new(on_page_loaded);
    let webview_data_dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("hqu-net-monitor"))
        .join("sam-webview");
    let _ = std::fs::create_dir_all(&webview_data_dir);

    std::thread::spawn(move || {
        let app_for_cb = app_for_thread.clone();
        let initial_title = format!("正在加载 {} ...", parsed_url);
        let ready_title = if auto_close_on_success {
            "登录华大校园网自助服务 — 请手动输入验证码"
        } else {
            "华大校园网自助服务 (sam.hqu.edu.cn)"
        };

        let mut builder = WebviewWindowBuilder::new(
            &app_for_thread,
            LOGIN_WINDOW_LABEL,
            WebviewUrl::External(parsed_url),
        )
        .title(&initial_title)
        .inner_size(920.0, 660.0)
        .center()
        .resizable(true)
        .data_directory(webview_data_dir)
        .initialization_script(&init_script);

        // Bypass local HTTP proxy tools (e.g. Clash/v2rayN) for HQU campus intranet hosts
        #[cfg(target_os = "windows")]
        {
            builder = builder.additional_browser_args(
                "--proxy-bypass-list=sam.hqu.edu.cn;*.hqu.edu.cn;<local>",
            );
        }

        let ready_title_owned = ready_title.to_string();
        let build_res = builder
            .on_page_load(move |window, payload| match payload.event() {
                PageLoadEvent::Started => {
                    let _ = window.set_title(&format!("正在加载 {} ...", payload.url()));
                }
                PageLoadEvent::Finished => {
                    let loaded_url = payload.url().clone();
                    let _ = window.set_title(&ready_title_owned);

                    // Extract cookies asynchronously after a brief settle delay so we never block WebView2 STA
                    let ah = app_for_cb.clone();
                    let cb = on_page_loaded.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(350)).await;
                        let Some(win) = ah.get_webview_window(LOGIN_WINDOW_LABEL) else {
                            return;
                        };
                        let cookie_header = win
                            .cookies_for_url(loaded_url.clone())
                            .map(|list| format_cookies_header(&list))
                            .unwrap_or_default();
                        cb(
                            ah,
                            loaded_url.to_string(),
                            cookie_header,
                            auto_close_on_success,
                        );
                    });
                }
            })
            .build();

        if let Ok(win) = build_res {
            let _ = win.set_focus();
        }
    });

    Ok(())
}

/// Extract current URL and Cookie header from an already-open SAM login window (for calibration/diagnostics).
pub fn read_open_login_window_cookies(app: &AppHandle) -> Option<(String, String)> {
    let win = app.get_webview_window(LOGIN_WINDOW_LABEL)?;
    let url = win.url().ok()?;
    let cookies = win.cookies_for_url(url.clone()).ok()?;
    Some((url.to_string(), format_cookies_header(&cookies)))
}

pub fn close_sam_login_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
        let _ = win.close();
    }
}
