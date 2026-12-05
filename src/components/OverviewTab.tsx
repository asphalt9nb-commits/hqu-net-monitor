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
import { ScallopBadge } from "./ScallopBadge";
import { SineProgress } from "./SineProgress";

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
    return new Date(iso).toLocaleTimeString("zh-CN", {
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

  if (!snapshot) {
    return (
      <div className="bento-card m3-empty">
        <ScallopBadge size={52} />
        <div className="m3-empty-title">连接华大校园网自助服务</div>
        <div className="m3-empty-desc">
          打开 <code>sam.hqu.edu.cn</code> 并手动输入验证码登录后，窗口会自动关闭并在后台轻量保活，任务栏实时显示剩余流量。
        </div>
        {lastError && (
          <div className="m3-banner warn" style={{ width: "100%", textAlign: "left" }}>
            <span className="m3-banner-text">
              <AlertTriangle size={14} style={{ flexShrink: 0 }} />
              {lastError}
            </span>
          </div>
        )}
        <div className="m3-btn-row" style={{ width: "100%", marginTop: 4 }}>
          <button className="m3-btn primary" onClick={() => onOpenLogin(false)}>
            <LogIn size={14} /> 打开 SAM 登录
          </button>
          <button className="m3-btn soft" onClick={onToggleDemo}>
            <Sparkles size={14} /> 演示效果
          </button>
        </div>
      </div>
    );
  }

  const dailyBudgetGb =
    snapshot.dailyBudgetMb !== null ? snapshot.dailyBudgetMb / 1024 : null;
  const progress =
    snapshot.totalMb > 0
      ? Math.max(0, Math.min(1, snapshot.remainingPercent / 100))
      : 0;
  const waveActive = status === "online" || status === "demo";

  return (
    <>
      {status === "sessionExpired" && (
        <div className="m3-banner warn">
          <span className="m3-banner-text">
            <AlertTriangle size={14} style={{ flexShrink: 0 }} />
            会话已过期，显示上次缓存数据
          </span>
          <button className="m3-btn sm primary" onClick={() => onOpenLogin(false)}>
            重新登录
          </button>
        </div>
      )}

      {status === "offlineCached" && (
        <div className="m3-banner info">
          <span className="m3-banner-text">
            <WifiOff size={14} style={{ flexShrink: 0 }} />
            未连接校园网，重连后自动恢复同步
          </span>
        </div>
      )}

      {status === "demo" && (
        <div className="m3-banner info">
          <span className="m3-banner-text">
            <Sparkles size={14} style={{ flexShrink: 0 }} />
            演示模式 · 任务栏已同步预览
          </span>
          <button className="m3-btn sm" onClick={onToggleDemo}>
            退出演示
          </button>
        </div>
      )}

      {lastError && status === "online" && (
        <div className="m3-banner warn">
          <span className="m3-banner-text">
            <AlertTriangle size={14} style={{ flexShrink: 0 }} />
            {lastError}
          </span>
        </div>
      )}

      {/* Hero Remaining Traffic Bento Card with 60fps Flowing Sine-Wave Progress */}
      <div className="bento-card">
        <div className="card-head">
          <span className="card-title">当前剩余流量</span>
          <span
            className={`card-badge ${
              alertLevel === "warning"
                ? "warn"
                : alertLevel === "critical"
                ? "crit"
                : ""
            }`}
          >
            {snapshot.packageName || "校园网套餐"}
          </span>
        </div>

        <div className="hero-row">
          <div>
            <span className="hero-metric">{fmtGb(snapshot.remainingMb)}</span>
            <span className="hero-unit">GB</span>
          </div>
          <span className={`hero-pct ${alertLevel}`}>
            {snapshot.totalMb > 0
              ? `${snapshot.remainingPercent.toFixed(1)}%`
              : "--"}
          </span>
        </div>

        <SineProgress
          progress={progress}
          active={waveActive}
          alertLevel={alertLevel}
          height={16}
        />

        <div className="hero-sub">
          <span>已用 {fmtGb(snapshot.usedMb)} GB</span>
          <span>
            {snapshot.totalMb > 0
              ? `总额 ${fmtGb(snapshot.totalMb)} GB`
              : "总量未识别"}
          </span>
        </div>
      </div>

      {/* 3-Tile Soft Bento Metric Row */}
      <div className="bento-trio">
        <div className="bento-tile">
          <span className="tile-label">
            <Gauge size={12} /> 日均可用
          </span>
          <span className="tile-val">
            {dailyBudgetGb !== null ? `${dailyBudgetGb.toFixed(2)}G` : "--"}
          </span>
          <span className="tile-hint">按剩余天数</span>
        </div>

        <div className="bento-tile">
          <span className="tile-label">
            <Calendar size={12} /> 周期剩余
          </span>
          <span className="tile-val">
            {snapshot.daysRemaining !== null
              ? `${snapshot.daysRemaining} 天`
              : "--"}
          </span>
          <span className="tile-hint">
            {snapshot.cycleEndDate ? snapshot.cycleEndDate : "未识别到期日"}
          </span>
        </div>

        <div className="bento-tile">
          <span className="tile-label">
            <Wallet size={12} /> 账户余额
          </span>
          <span className="tile-val">
            {snapshot.balanceYuan !== null
              ? `¥${snapshot.balanceYuan.toFixed(2)}`
              : "--"}
          </span>
          <span className="tile-hint">校园网余额</span>
        </div>
      </div>

      {/* Nested Soft Pill Details */}
      <div className="bento-card">
        <div className="pill-stack">
          <div className="pill-item">
            <span className="pill-key">任务栏显示</span>
            <span className="pill-val">
              {state.taskbarText}
              {state.taskbarSubtext ? ` · ${state.taskbarSubtext}` : ""}
            </span>
          </div>
          <div className="pill-item">
            <span className="pill-key">上次同步</span>
            <span className="pill-val">{fmtTime(snapshot.fetchedAt)}</span>
          </div>
        </div>
      </div>

      {/* Action Pills */}
      <div className="m3-btn-row">
        <button className="m3-btn" onClick={() => onOpenLogin(true)}>
          <ExternalLink size={13} /> 自助服务页
        </button>
        <button className="m3-btn primary" onClick={() => onOpenLogin(false)}>
          <LogIn size={13} /> 切换 / 重登
        </button>
      </div>
    </>
  );
};
