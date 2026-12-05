import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  BarChart3,
  LogIn,
  RefreshCw,
  Settings,
  TrendingUp,
  X,
} from "lucide-react";
import { OverviewTab } from "./components/OverviewTab";
import { SettingsTab } from "./components/SettingsTab";
import { TrendChart } from "./components/TrendChart";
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

  const effectiveTheme =
    state?.config.theme === "light"
      ? "light"
      : state?.config.theme === "dark"
      ? "dark"
      : systemDark
      ? "dark"
      : "light";

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", effectiveTheme);
  }, [effectiveTheme]);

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
      <div className="app-shell">
        <div className="empty-state" style={{ margin: "auto" }}>
          <div className="empty-desc">正在加载校园网流量数据...</div>
        </div>
      </div>
    );
  }

  const dailyBudgetGb =
    state.snapshot?.dailyBudgetMb != null
      ? state.snapshot.dailyBudgetMb / 1024
      : null;

  return (
    <div className="app-shell">
      {/* Draggable Fluent Header */}
      <div className="header" data-tauri-drag-region>
        <div className="brand" data-tauri-drag-region>
          <span className={`status-dot ${state.alertLevel}`} />
          <span className="brand-title" data-tauri-drag-region>
            华大校园网流量监控
          </span>
        </div>

        <div className="header-actions">
          <button
            className="icon-btn"
            title="立即刷新"
            disabled={refreshing}
            onClick={handleRefresh}
          >
            <RefreshCw size={14} className={refreshing ? "spin" : ""} />
          </button>
          <button
            className="icon-btn"
            title="打开 SAM 登录窗"
            onClick={() => handleOpenLogin(false)}
          >
            <LogIn size={14} />
          </button>
          <button
            className="icon-btn"
            title="隐藏面板 (Esc)"
            onClick={() => void invoke("hide_main_window")}
          >
            <X size={15} />
          </button>
        </div>
      </div>

      {/* Segmented Navigation */}
      <div className="tabs">
        <button
          className={`tab-btn ${tab === "overview" ? "active" : ""}`}
          onClick={() => setTab("overview")}
        >
          <Activity size={13} /> 概览
        </button>
        <button
          className={`tab-btn ${tab === "trends" ? "active" : ""}`}
          onClick={() => setTab("trends")}
        >
          <BarChart3 size={13} /> 趋势
        </button>
        <button
          className={`tab-btn ${tab === "settings" ? "active" : ""}`}
          onClick={() => setTab("settings")}
        >
          <Settings size={13} /> 设置
        </button>
      </div>

      {/* Tab Content */}
      <div className="content">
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

        {tab === "trends" && (
          <>
            <div className="card">
              <div className="section-title">
                <TrendingUp size={13} /> 本周期近 7 天用量趋势
              </div>
              <TrendChart
                trend={state.trend}
                dailyBudgetGb={dailyBudgetGb}
              />
            </div>

            <div className="bento-grid">
              <div className="metric-box">
                <div className="metric-label">今日已用</div>
                <div className="metric-val">
                  {state.trend.todayUsedGb.toFixed(2)}G
                </div>
                <div className="metric-hint">本地快照累计</div>
              </div>

              <div className="metric-box">
                <div className="metric-label">近 7 天日均</div>
                <div className="metric-val">
                  {state.trend.sevenDayAvgGb.toFixed(2)}G
                </div>
                <div className="metric-hint">按活跃天数计</div>
              </div>

              <div className="metric-box">
                <div className="metric-label">按当前速率</div>
                <div
                  className="metric-val"
                  style={{
                    color: state.trend.willExceedCycle
                      ? "var(--warn)"
                      : "var(--ok)",
                  }}
                >
                  {state.trend.projectedDaysLeft !== null
                    ? `${Math.min(99, state.trend.projectedDaysLeft).toFixed(0)} 天`
                    : "--"}
                </div>
                <div className="metric-hint">
                  {state.trend.projectedDaysLeft !== null
                    ? state.trend.willExceedCycle
                      ? "可能提前用尽"
                      : "足以撑到期末"
                    : "需更多记录"}
                </div>
              </div>
            </div>

            <div className="card">
              <div className="meta-list">
                <div className="meta-row">
                  <span className="meta-key">本周期累计已用</span>
                  <span className="meta-val">
                    {state.trend.cycleTotalUsedGb.toFixed(2)} GB
                  </span>
                </div>
                <div className="meta-row">
                  <span className="meta-key">记录机制</span>
                  <span className="meta-val">本地离线存储 · 换周期自动重置</span>
                </div>
              </div>
            </div>
          </>
        )}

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

      {/* Compact Footer */}
      <div className="footer">
        <span>sam.hqu.edu.cn · v0.1.1</span>
        <button
          className="footer-link"
          onClick={() => void invoke("quit_app")}
        >
          退出程序
        </button>
      </div>
    </div>
  );
};
