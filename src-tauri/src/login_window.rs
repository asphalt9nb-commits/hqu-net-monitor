use crate::dpapi::SavedCredentials;
use serde::Deserialize;
use std::time::Duration;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;

pub const LOGIN_WINDOW_LABEL: &str = "sam-login";
const CAPTURE_PREFIX: &str = "__HQU_CAPTURE__:";

#[derive(Debug, Clone, Deserialize)]
pub struct CapturedFramePayload {
    pub kind: String, // "dom" | "xhr"
    pub url: String,
    pub body: String,
}

/// Build an initialization script for the SAM portal window that:
/// 1. Pre-fills DPAPI-saved username/password inside top or same-origin iframe login forms
///    and focuses the CAPTCHA box for manual human entry (never reads/solves CAPTCHAs).
/// 2. After login succeeds and lands on HQU SAM+'s icon home screen, automatically clicks
///    "我的套餐" once so the user does not need an extra click.
/// 3. Passively captures the real inner iframe URL, rendered text, and traffic XHR/fetch
///    responses (same-origin) and delivers them cleanly to Rust via `on_document_title_changed`.
fn build_sam_helper_script(creds: Option<&SavedCredentials>, auto_click_pkg: bool) -> String {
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
  if (window !== window.top) return;
  const savedUser = {user_json};
  const savedPass = {pass_json};
  const autoClickMyPkg = {auto_click};
  const CAPTURE_PREFIX = "{capture_prefix}";

  let clickedMyPkg = false;
  let lastSentSig = "";
  let emitSeq = 0;

  function setInputValue(el, val) {{
    if (!el || !val) return;
    const win = el.ownerDocument && el.ownerDocument.defaultView || window;
    const proto = Object.getOwnPropertyDescriptor(win.HTMLInputElement.prototype, 'value');
    if (proto && proto.set) {{
      proto.set.call(el, val);
    }} else {{
      el.value = val;
    }}
    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
  }}

  function collectSameOriginDocs(rootWin, out) {{
    try {{
      const doc = rootWin.document;
      if (doc) out.push(doc);
      const frames = doc ? doc.querySelectorAll('iframe, frame') : [];
      for (const fr of frames) {{
        try {{
          if (fr.contentWindow && fr.contentDocument) {{
            collectSameOriginDocs(fr.contentWindow, out);
          }}
        }} catch (_e) {{}}
      }}
    }} catch (_e) {{}}
    return out;
  }}

  function emitCapture(kind, url, body) {{
    if (!url || !body) return;
    const trimmed = String(body).slice(0, 14000);
    const sig = kind + "|" + url + "|" + trimmed.length + "|" + trimmed.slice(0, 120);
    if (sig === lastSentSig) return;
    lastSentSig = sig;
    emitSeq++;
    try {{
      const payload = JSON.stringify({{ kind, url, body: trimmed, seq: emitSeq }});
      document.title = CAPTURE_PREFIX + payload;
    }} catch (_e) {{}}
  }}

  function hookNetwork(win) {{
    try {{
      if (!win || win.__hquNetHooked) return;
      win.__hquNetHooked = true;

      const isInteresting = (text, url) => {{
        if (!text || text.length < 15 || text.length > 200000) return false;
        const lower = (url || "").toLowerCase();
        if (/\.(css|js|png|jpg|jpeg|gif|ico|woff|svg)(\?|$)/.test(lower)) return false;
        return /剩余流量|已用流量|套餐流量|可用流量|计费周期|当前套餐|remainFlow|usedFlow|totalFlow|surplusFlow|packageName|flow/i.test(text);
      }};

      // Hook XMLHttpRequest
      const origOpen = win.XMLHttpRequest.prototype.open;
      const origSend = win.XMLHttpRequest.prototype.send;
      win.XMLHttpRequest.prototype.open = function(method, url) {{
        this.__hquUrl = url;
        return origOpen.apply(this, arguments);
      }};
      win.XMLHttpRequest.prototype.send = function() {{
        this.addEventListener('load', function() {{
          try {{
            const respUrl = this.responseURL || (new URL(this.__hquUrl || "", win.location.href)).href;
            const txt = typeof this.responseText === 'string' ? this.responseText : '';
            if (isInteresting(txt, respUrl)) {{
              emitCapture('xhr', respUrl, txt);
            }}
          }} catch (_e) {{}}
        }});
        return origSend.apply(this, arguments);
      }};

      // Hook fetch
      if (typeof win.fetch === 'function') {{
        const origFetch = win.fetch.bind(win);
        win.fetch = function(input, init) {{
          return origFetch(input, init).then((resp) => {{
            try {{
              const clone = resp.clone();
              const respUrl = resp.url || (typeof input === 'string' ? new URL(input, win.location.href).href : win.location.href);
              clone.text().then((txt) => {{
                if (isInteresting(txt, respUrl)) {{
                  emitCapture('xhr', respUrl, txt);
                }}
              }}).catch(() => {{}});
            }} catch (_e) {{}}
            return resp;
          }});
        }};
      }}
    }} catch (_e) {{}}
  }}

  function tryAutofillDoc(doc) {{
    const pwd = doc.querySelector('input[type="password"]');
    if (!pwd) return false;

    if (!doc.__hquAutofilled) {{
      doc.__hquAutofilled = true;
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
          const el = doc.querySelector(sel);
          if (el && el !== pwd && !/code|captcha|verify/i.test((el.name || '') + (el.id || ''))) {{
            if (!el.value) setInputValue(el, savedUser);
            break;
          }}
        }}
      }}
      if (savedPass && !pwd.value) {{
        setInputValue(pwd, savedPass);
      }}
      const captchaInput = doc.querySelector(
        'input[name*="code" i], input[id*="code" i], input[name*="captcha" i], input[id*="captcha" i], input[placeholder*="验证码"]'
      );
      if (captchaInput && savedUser && savedPass) {{
        setTimeout(() => {{ try {{ captchaInput.focus(); }} catch (_e) {{}} }}, 180);
      }}
    }}
    return true;
  }}

  let clickAttempts = 0;
  let lastClickAt = 0;

  function hasPackageData(docs) {{
    for (const doc of docs) {{
      try {{
        const t = doc.body ? (doc.body.innerText || '') : '';
        if (t.includes('周期时间范围') || t.includes('总免费量') || t.includes('国际下行流量') || t.includes('套餐剩余天数') || t.includes('剩余流量')) {{
          return true;
        }}
      }} catch (_e) {{}}
    }}
    return false;
  }}

  function tryClickMyPackage(docs) {{
    if (!autoClickMyPkg || clickAttempts >= 5) return;
    if (hasPackageData(docs)) return;
    const now = Date.now();
    if (now - lastClickAt < 1200) return;

    for (const doc of docs) {{
      const all = doc.querySelectorAll('a, button, li, div, span, p, td');
      for (const el of all) {{
        const txt = (el.textContent || '').trim();
        if (txt === '我的套餐') {{
          clickAttempts++;
          lastClickAt = now;
          const candidates = new Set();
          const closest = el.closest('a, button, li, [onclick], td');
          if (closest) candidates.add(closest);
          candidates.add(el);
          if (el.parentElement) {{
            candidates.add(el.parentElement);
            // Also click sibling icon/img/a/div inside the same menu tile (e.g. blue circle above label)
            const siblings = el.parentElement.querySelectorAll('a, img, button, [onclick], div, span, i');
            for (const sib of siblings) {{
              if (sib !== el) candidates.add(sib);
            }}
          }}
          for (const target of candidates) {{
            try {{ target.click(); }} catch (_e) {{}}
          }}
          return;
        }}
      }}
    }}
  }}

  function scanFrames(force) {{
    const docs = collectSameOriginDocs(window, []);
    let hasLoginForm = false;

    for (const doc of docs) {{
      if (doc.defaultView) hookNetwork(doc.defaultView);
      if (tryAutofillDoc(doc)) hasLoginForm = true;
    }}

    if (hasLoginForm) return;

    // Auto-click "我的套餐" once we land on index_self.jsf home menu
    tryClickMyPackage(docs);

    // CRITICAL: Inspect DEEPEST iframes FIRST (e.g. "我的套餐" modal iframe sits inside index_self.jsf!)
    const ordered = docs.slice().reverse();
    for (const doc of ordered) {{
      try {{
        const href = doc.defaultView ? doc.defaultView.location.href : '';
        if (!href || href === 'about:blank') continue;
        const bodyText = doc.body ? (doc.body.innerText || '').trim() : '';
        if (!bodyText || bodyText.length < 10) continue;

        const isOuterShell = bodyText.includes('shandiantu') && !bodyText.includes('套餐流量');
        const isHomeMenu =
          (href.includes('index_self') || (bodyText.includes('流量加油包') && bodyText.includes('修改密码'))) &&
          !bodyText.includes('周期时间范围') &&
          !bodyText.includes('总免费量') &&
          !bodyText.includes('国际下行流量') &&
          !bodyText.includes('剩余流量');

        if (!force && (isOuterShell || isHomeMenu)) continue;

        const hasStrongPackageSignals =
          bodyText.includes('周期时间范围') ||
          bodyText.includes('总免费量') ||
          bodyText.includes('国际下行流量') ||
          bodyText.includes('套餐剩余天数') ||
          bodyText.includes('剩余流量') ||
          bodyText.includes('已用流量');

        if (force || hasStrongPackageSignals) {{
          if (force) lastSentSig = "";
          // Prefer clean table HTML when present so Rust parses exact table cells (e.g. HQU My Package)
          const tables = doc.querySelectorAll('table');
          let payloadBody = bodyText;
          if (tables.length > 0) {{
            let tableHtml = '';
            for (const tb of tables) {{
              tableHtml += tb.outerHTML + '\n';
            }}
            if (tableHtml.length > 20 && tableHtml.length <= 13000) {{
              payloadBody = tableHtml;
            }}
          }}
          emitCapture('dom', href, payloadBody);
          return;
        }}
      }} catch (_e) {{}}
    }}
  }}

  window.__hquForceCapture = function() {{
    scanFrames(true);
  }};

  setInterval(() => scanFrames(false), 900);
  window.addEventListener('load', () => setTimeout(() => scanFrames(false), 300));
}})();
"#,
        user_json = user_json,
        pass_json = pass_json,
        auto_click = if auto_click_pkg { "true" } else { "false" },
        capture_prefix = CAPTURE_PREFIX,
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
/// Uses a background thread to create the WebView2 controller safely on Windows without STA deadlock,
/// a dedicated `data_directory` with `--proxy-bypass-list`, and `on_document_title_changed` to receive
/// same-origin inner-iframe URLs, rendered DOM text, and XHR traffic payloads cleanly.
pub fn open_sam_login_window<FPage, FCap>(
    app: &AppHandle,
    portal_url: &str,
    creds: Option<SavedCredentials>,
    auto_close_on_success: bool,
    on_page_loaded: FPage,
    on_captured: FCap,
) -> Result<(), String>
where
    FPage: Fn(AppHandle, String, String, bool) + Send + Sync + 'static,
    FCap: Fn(AppHandle, CapturedFramePayload, String, bool) + Send + Sync + 'static,
{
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

    let init_script = build_sam_helper_script(creds.as_ref(), auto_close_on_success);
    let app_for_thread = app.clone();
    let on_page_loaded = std::sync::Arc::new(on_page_loaded);
    let on_captured = std::sync::Arc::new(on_captured);
    let webview_data_dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("hqu-net-monitor"))
        .join("sam-webview");
    let _ = std::fs::create_dir_all(&webview_data_dir);

    std::thread::spawn(move || {
        let app_for_load = app_for_thread.clone();
        let app_for_title = app_for_thread.clone();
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
        .inner_size(940.0, 680.0)
        .center()
        .resizable(true)
        .data_directory(webview_data_dir)
        .initialization_script(&init_script);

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

                    let ah = app_for_load.clone();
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
            .on_document_title_changed(move |_window, title| {
                let Some(json_str) = title.strip_prefix(CAPTURE_PREFIX) else {
                    return;
                };
                let Ok(cap) = serde_json::from_str::<CapturedFramePayload>(json_str) else {
                    return;
                };
                let ah = app_for_title.clone();
                let cb = on_captured.clone();
                tauri::async_runtime::spawn(async move {
                    let Some(win) = ah.get_webview_window(LOGIN_WINDOW_LABEL) else {
                        return;
                    };
                    let cookie_url = Url::parse(&cap.url)
                        .ok()
                        .or_else(|| win.url().ok());
                    let cookie_header = cookie_url
                        .and_then(|u| win.cookies_for_url(u).ok())
                        .map(|list| format_cookies_header(&list))
                        .unwrap_or_default();
                    cb(ah, cap, cookie_header, auto_close_on_success);
                });
            })
            .build();

        if let Ok(win) = build_res {
            let _ = win.set_focus();
        }
    });

    Ok(())
}

/// Ask an already-open SAM login window to immediately emit its current inner-iframe DOM snapshot.
pub fn trigger_force_capture(app: &AppHandle) -> bool {
    if let Some(win) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
        let _ = win.eval("window.__hquForceCapture && window.__hquForceCapture()");
        true
    } else {
        false
    }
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
