import React from "react";
import {
  AlertTriangle,
  Calendar,
  ExternalLink,
  Gauge,
  LogIn,
  Sparkles,
  Wallet,
  WifiOff,
} from "lucide-react";
import { AppStatePayload } from "../types";

interface Props {
  state: AppStatePayload;
  onOpenLogin: (browseOnly: boolean) => void;
  onToggleDemo: () => void;
}

function fmtGb(mb: number): string {
  return (mb / 1024).toFixed(2);
}

function fmtTime(iso: string): string {
  try {
    const d = new Date(iso);
    return d.toLocaleTimeString("zh-CN", {
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    });
  } catch {
    return "--:--";
  }
}

export const OverviewTab: React.FC<Props> = ({
  state,
  onOpenLogin,
  onToggleDemo,
}) => {
  const { snapshot, status, alertLevel, lastError } = state;

  const statusMeta = (() => {
    switch (status) {
      case "online":
        return { label: "已连接校园网", cls: "online" };
      case "demo":
        return { label: "演示预览", cls: "demo" };
      case "sessionExpired":
        return { label: "会话已过期", cls: "warn" };
      case "offlineCached":
        return { label: "离线缓存", cls: "" };
      default:
        return { label: "未登录", cls: "" };
    }
  })();

  if (!snapshot) {
    return (
      <div className="card empty-state">
        <div className="empty-icon">
          <LogIn size={22} />
        </div>
        <div className="empty-title">登录华大校园网自助服务</div>
        <div className="empty-desc">
          点击下方按钮打开 <code>sam.hqu.edu.cn</code>，输入验证码完成登录后，
          窗口将自动关闭并在后台轻量保活，任务栏实时显示剩余流量。
        </div>
        {lastError && (
          <div className="banner warn" style={{ width: "100%", textAlign: "left" }}>
            <span className="banner-text">
              <AlertTriangle size={14} style={{ flexShrink: 0 }} />
              {lastError}
            </span>
          </div>
        )}
        <div className="btn-row" style={{ width: "100%", marginTop: 4 }}>
          <button className="btn primary" onClick={() => onOpenLogin(false)}>
            <LogIn size={14} /> 打开 SAM 登录
          </button>
          <button className="btn" onClick={onToggleDemo}>
            <Sparkles size={14} /> 演示效果
          </button>
        </div>
      </div>
    );
  }

  const dailyBudgetGb =
    snapshot.dailyBudgetMb !== null ? snapshot.dailyBudgetMb / 1024 : null;

  return (
    <>
      {status === "sessionExpired" && (
        <div className="banner warn">
          <div className="banner-text">
            <AlertTriangle size={14} style={{ flexShrink: 0 }} />
            <span>会话已过期，当前显示上次缓存数据</span>
          </div>
          <button className="btn sm primary" onClick={() => onOpenLogin(false)}>
            重新登录
          </button>
        </div>
      )}

      {status === "offlineCached" && (
        <div className="banner info">
          <div className="banner-text">
            <WifiOff size={14} style={{ flexShrink: 0 }} />
            <span>未连接校园网，重连后将自动同步</span>
          </div>
        </div>
      )}

      {status === "demo" && (
        <div className="banner info">
          <div className="banner-text">
            <Sparkles size={14} style={{ flexShrink: 0 }} />
            <span>当前为演示数据（任务栏已同步预览）</span>
          </div>
          <button className="btn sm" onClick={onToggleDemo}>
            退出演示
          </button>
        </div>
      )}

      {lastError && status === "online" && (
        <div className="banner warn">
          <div className="banner-text">
            <AlertTriangle size={14} style={{ flexShrink: 0 }} />
            <span>{lastError}</span>
          </div>
        </div>
      )}

      {/* Hero Remaining Traffic Card */}
      <div className="card hero-card">
        <div className="hero-top">
          <span className="hero-label">当前剩余流量</span>
          <span className={`status-pill ${statusMeta.cls}`}>
            {statusMeta.label}
          </span>
        </div>

        <div className="hero-value-row">
          <div>
            <span className="hero-number">{fmtGb(snapshot.remainingMb)}</span>
            <span className="hero-unit">GB</span>
          </div>
          <span className={`hero-pct ${alertLevel}`}>
            {snapshot.totalMb > 0
              ? `${snapshot.remainingPercent.toFixed(1)}%`
              : "--"}
          </span>
        </div>

        <div className="progress-track">
          <div
            className={`progress-fill ${alertLevel}`}
            style={{
              width: `${
                snapshot.totalMb > 0
                  ? Math.max(2, Math.min(100, snapshot.remainingPercent))
                  : 0
              }%`,
            }}
          />
        </div>

        <div className="hero-sub">
          <span>已用 {fmtGb(snapshot.usedMb)} GB</span>
          <span>
            {snapshot.totalMb > 0
              ? `套餐总量 ${fmtGb(snapshot.totalMb)} GB`
              : "总量未识别"}
          </span>
        </div>
      </div>

      {/* 3-Metric Bento Strip */}
      <div className="bento-grid">
        <div className="metric-box">
          <div className="metric-label">
            <Gauge size={12} /> 日均可用
          </div>
          <div className="metric-val">
            {dailyBudgetGb !== null ? `${dailyBudgetGb.toFixed(2)}G` : "--"}
          </div>
          <div className="metric-hint">按剩余天数均分</div>
        </div>

        <div className="metric-box">
          <div className="metric-label">
            <Calendar size={12} /> 周期剩余
          </div>
          <div className="metric-val">
            {snapshot.daysRemaining !== null
              ? `${snapshot.daysRemaining} 天`
              : "--"}
          </div>
          <div className="metric-hint">
            {snapshot.cycleEndDate ? `至 ${snapshot.cycleEndDate}` : "未识别到期日"}
          </div>
        </div>

        <div className="metric-box">
          <div className="metric-label">
            <Wallet size={12} /> 账户余额
          </div>
          <div className="metric-val">
            {snapshot.balanceYuan !== null
              ? `¥${snapshot.balanceYuan.toFixed(2)}`
              : "--"}
          </div>
          <div className="metric-hint">校园网余额</div>
        </div>
      </div>

      {/* Package & Sync Details */}
      <div className="card">
        <div className="meta-list">
          <div className="meta-row">
            <span className="meta-key">当前套餐</span>
            <span className="meta-val">{snapshot.packageName || "未识别"}</span>
          </div>
          <div className="meta-row">
            <span className="meta-key">任务栏实时文案</span>
            <span className="meta-val">
              {state.taskbarText}
              {state.taskbarSubtext ? ` (${state.taskbarSubtext})` : ""}
            </span>
          </div>
          <div className="meta-row">
            <span className="meta-key">上次同步时间</span>
            <span className="meta-val">{fmtTime(snapshot.fetchedAt)}</span>
          </div>
        </div>
      </div>

      <div className="btn-row">
        <button className="btn" onClick={() => onOpenLogin(true)}>
          <ExternalLink size={13} /> 打开 SAM 自助服务
        </button>
        <button className="btn" onClick={() => onOpenLogin(false)}>
          <LogIn size={13} /> 切换 / 重新登录
        </button>
      </div>
    </>
  );
};
