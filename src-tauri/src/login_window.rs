use crate::dpapi::SavedCredentials;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri::webview::PageLoadEvent;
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
/// When `auto_close_on_success` is true, the window closes automatically once login succeeds
/// and cookies are handed off to the lightweight Rust HTTP client.
pub fn open_sam_login_window<F>(
    app: &AppHandle,
    portal_url: &str,
    creds: Option<&SavedCredentials>,
    auto_close_on_success: bool,
    on_page_loaded: F,
) -> Result<(), String>
where
    F: Fn(AppHandle, String, String, bool) + Send + Sync + 'static,
{
    if let Some(existing) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
        let _ = existing.show();
        let _ = existing.unminimize();
        let _ = existing.set_focus();
        return Ok(());
    }

    let parsed_url = Url::parse(portal_url)
        .map_err(|e| format!("自助服务网址格式无效 ({}): {}", portal_url, e))?;

    let init_script = build_autofill_script(creds);
    let app_handle = app.clone();
    let title = if auto_close_on_success {
        "登录华大校园网自助服务 — 请输入验证码"
    } else {
        "华大校园网自助服务 (sam.hqu.edu.cn)"
    };

    WebviewWindowBuilder::new(app, LOGIN_WINDOW_LABEL, WebviewUrl::External(parsed_url))
        .title(title)
        .inner_size(860.0, 640.0)
        .center()
        .resizable(true)
        .initialization_script(&init_script)
        .on_page_load(move |window, payload| {
            if matches!(payload.event(), PageLoadEvent::Finished) {
                let loaded_url = payload.url().clone();
                let cookie_header = window
                    .cookies_for_url(loaded_url.clone())
                    .map(|list| format_cookies_header(&list))
                    .unwrap_or_default();
                on_page_loaded(
                    app_handle.clone(),
                    loaded_url.to_string(),
                    cookie_header,
                    auto_close_on_success,
                );
            }
        })
        .build()
        .map_err(|e| format!("打开登录窗口失败: {}", e))?;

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
