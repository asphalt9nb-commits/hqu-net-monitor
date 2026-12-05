import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  BarChart3,
  LogIn,
  Minus,
  Moon,
  RefreshCw,
  Settings,
  Sun,
} from "lucide-react";
import { OverviewTab } from "./components/OverviewTab";
import { ScallopBadge } from "./components/ScallopBadge";
import { SettingsTab } from "./components/SettingsTab";
import { TrendsTab } from "./components/TrendsTab";
import { AppConfig, AppStatePayload, DiagnosticResult } from "./types";

type TabId = "overview" | "trends" | "settings";

export const App: React.FC = () => {
  const [tab, setTab] = useState<TabId>("overview");
  const [state, setState] = useState<AppStatePayload | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [systemDark, setSystemDark] = useState(() =>
    window.matchMedia("(prefers-color-scheme: dark)").matches
  );

  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    invoke<AppStatePayload>("get_app_state")
      .then(setState)
      .catch((err) => console.error("Failed to fetch initial state:", err));

    const unlistenPromise = listen<AppStatePayload>("state-updated", (event) => {
      setState(event.payload);
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void invoke("hide_main_window");
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
      unlistenPromise.then((fn) => fn());
    };
  }, []);

  const isDark =
    state?.config.theme === "dark"
      ? true
      : state?.config.theme === "light"
      ? false
      : systemDark;

  useEffect(() => {
    document.body.classList.toggle("theme-dark", isDark);
  }, [isDark]);

  const handleRefresh = async () => {
    setRefreshing(true);
    try {
      const next = await invoke<AppStatePayload>("refresh_now");
      setState(next);
    } finally {
      setTimeout(() => setRefreshing(false), 320);
    }
  };

  const handleOpenLogin = async (browseOnly: boolean) => {
    await invoke("open_login_window", { browseOnly });
  };

  const handleSaveConfig = async (next: AppConfig) => {
    const updated = await invoke<AppStatePayload>("update_config", {
      config: next,
    });
    setState(updated);
  };

  const handleToggleTheme = () => {
    if (!state) return;
    void handleSaveConfig({
      ...state.config,
      theme: isDark ? "light" : "dark",
    });
  };

  const handleSaveCredentials = async (username: string, password: string) => {
    const updated = await invoke<AppStatePayload>("save_credentials", {
      username,
      password,
    });
    setState(updated);
  };

  const handleClearCredentials = async () => {
    const updated = await invoke<AppStatePayload>("clear_credentials");
    setState(updated);
  };

  const handleDiagnose = async (): Promise<DiagnosticResult> => {
    return invoke<DiagnosticResult>("diagnose_current_page");
  };

  if (!state) {
    return (
      <div className="popover-surface">
        <div className="bento-card m3-empty" style={{ margin: "auto" }}>
          <ScallopBadge size={40} />
          <div className="m3-empty-desc">正在加载校园网流量数据...</div>
        </div>
      </div>
    );
  }

  const statusMeta = (() => {
    if (state.alertLevel === "critical") {
      return { label: "告急", cls: "crit" };
    }
    if (state.alertLevel === "warning") {
      return { label: "偏低", cls: "warn" };
    }
    switch (state.status) {
      case "online":
        return { label: "在线", cls: "online" };
      case "demo":
        return { label: "演示", cls: "demo" };
      case "sessionExpired":
        return { label: "需重登", cls: "warn" };
      case "offlineCached":
        return { label: "缓存", cls: "" };
      default:
        return { label: "未登录", cls: "" };
    }
  })();

  return (
    <div className="popover-surface">
      {/* Compact Expressive Header with 8-Petal Scallop Badge */}
      <div className="m3-header" data-tauri-drag-region>
        <div className="m3-brand" data-tauri-drag-region>
          <ScallopBadge size={28} />
          <span className="m3-brand-title" data-tauri-drag-region>
            华大流量
          </span>
          <span className={`m3-status-pill ${statusMeta.cls}`}>
            <span className="m3-status-dot" />
            {statusMeta.label}
          </span>
        </div>

        <div className="m3-header-actions">
          <button
            className="m3-icon-btn"
            title={isDark ? "切换浅色模式" : "切换深色模式"}
            onClick={handleToggleTheme}
          >
            {isDark ? <Sun size={13} /> : <Moon size={13} />}
          </button>
          <button
            className="m3-icon-btn"
            title="立即刷新流量"
            disabled={refreshing}
            onClick={handleRefresh}
          >
            <RefreshCw size={13} className={refreshing ? "spin" : ""} />
          </button>
          <button
            className="m3-icon-btn"
            title="打开 SAM 登录窗"
            onClick={() => handleOpenLogin(false)}
          >
            <LogIn size={13} />
          </button>
          <button
            className="m3-icon-btn"
            title="隐藏面板 (Esc)"
            onClick={() => void invoke("hide_main_window")}
          >
            <Minus size={14} />
          </button>
        </div>
      </div>

      {/* Full-Pill Segmented Navigation */}
      <div className="m3-tab-bar">
        <button
          className={`m3-tab-btn ${tab === "overview" ? "active" : ""}`}
          onClick={() => setTab("overview")}
        >
          <Activity size={13} /> 概览
        </button>
        <button
          className={`m3-tab-btn ${tab === "trends" ? "active" : ""}`}
          onClick={() => setTab("trends")}
        >
          <BarChart3 size={13} /> 趋势
        </button>
        <button
          className={`m3-tab-btn ${tab === "settings" ? "active" : ""}`}
          onClick={() => setTab("settings")}
        >
          <Settings size={13} /> 设置
        </button>
      </div>

      {/* Overflow-Safe Scrollable Bento Viewport */}
      <div className="m3-viewport">
        {tab === "overview" && (
          <OverviewTab
            state={state}
            onOpenLogin={handleOpenLogin}
            onToggleDemo={() =>
              void handleSaveConfig({
                ...state.config,
                demoMode: !state.config.demoMode,
              })
            }
          />
        )}

        {tab === "trends" && <TrendsTab state={state} />}

        {tab === "settings" && (
          <SettingsTab
            state={state}
            onSaveConfig={handleSaveConfig}
            onSaveCredentials={handleSaveCredentials}
            onClearCredentials={handleClearCredentials}
            onDiagnose={handleDiagnose}
          />
        )}
      </div>

      {/* Minimal Footer */}
      <div className="m3-footer">
        <span>sam.hqu.edu.cn · v0.1.4</span>
        <button
          className="m3-link-btn"
          onClick={() => void invoke("quit_app")}
        >
          退出程序
        </button>
      </div>
    </div>
  );
};
