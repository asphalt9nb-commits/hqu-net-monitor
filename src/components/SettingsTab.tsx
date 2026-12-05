import React, { useState } from "react";
import {
  Bell,
  KeyRound,
  LayoutPanelTop,
  Sparkles,
  Stethoscope,
  Trash2,
} from "lucide-react";
import {
  AppConfig,
  AppStatePayload,
  DiagnosticResult,
  DisplayFormat,
  TaskbarPosition,
} from "../types";
import { M3Switch } from "./M3Switch";

interface Props {
  state: AppStatePayload;
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onSaveCredentials: (username: string, password: string) => Promise<void>;
  onClearCredentials: () => Promise<void>;
  onDiagnose: () => Promise<DiagnosticResult>;
}

const FORMAT_OPTIONS: { id: DisplayFormat; label: string }[] = [
  { id: "remainingWithPercent", label: "余 42.3G · 42%" },
  { id: "usedOverTotal", label: "57.7 / 100G" },
  { id: "remainingWithSpeed", label: "余量 + 实时网速" },
  { id: "compactRemaining", label: "极简 42.3G" },
];

const POSITION_OPTIONS: { id: TaskbarPosition; label: string }[] = [
  { id: "taskbarRight", label: "托盘左邻" },
  { id: "taskbarLeft", label: "任务栏左" },
  { id: "floatingOverlay", label: "顶部悬浮" },
];

export const SettingsTab: React.FC<Props> = ({
  state,
  onSaveConfig,
  onSaveCredentials,
  onClearCredentials,
  onDiagnose,
}) => {
  const cfg = state.config;
  const [username, setUsername] = useState(state.savedUsername ?? "");
  const [password, setPassword] = useState("");
  const [credMsg, setCredMsg] = useState<string | null>(null);
  const [diagLoading, setDiagLoading] = useState(false);
  const [diagResult, setDiagResult] = useState<DiagnosticResult | null>(null);
  const [diagError, setDiagError] = useState<string | null>(null);
  const [showRegex, setShowRegex] = useState(false);

  const patch = (partial: Partial<AppConfig>) => {
    void onSaveConfig({ ...cfg, ...partial });
  };

  const handleSaveCreds = async () => {
    setCredMsg(null);
    try {
      await onSaveCredentials(username, password);
      setPassword("");
      setCredMsg("已通过 Windows DPAPI 本地加密保存。");
    } catch (e) {
      setCredMsg(String(e));
    }
  };

  const handleClearCreds = async () => {
    await onClearCredentials();
    setUsername("");
    setPassword("");
    setCredMsg("已清除本地加密凭证。");
  };

  const handleDiagnose = async () => {
    setDiagLoading(true);
    setDiagError(null);
    try {
      const res = await onDiagnose();
      setDiagResult(res);
    } catch (e) {
      setDiagError(String(e));
    } finally {
      setDiagLoading(false);
    }
  };

  return (
    <>
      {/* Taskbar Bento Card */}
      <div className="bento-card">
        <div className="card-head">
          <span className="card-title">
            <LayoutPanelTop size={13} /> 任务栏内嵌显示
          </span>
          <M3Switch
            checked={cfg.showTaskbarWidget}
            onChange={(v) => patch({ showTaskbarWidget: v })}
            ariaLabel="显示任务栏内嵌条"
          />
        </div>

        <div className="m3-field-sub" style={{ marginBottom: 7 }}>
          显示文案格式
        </div>
        <div className="pill-grid-2" style={{ marginBottom: 10 }}>
          {FORMAT_OPTIONS.map((opt) => (
            <button
              key={opt.id}
              type="button"
              className={`pill-item selectable ${
                cfg.displayFormat === opt.id ? "selected" : ""
              }`}
              onClick={() => patch({ displayFormat: opt.id })}
            >
              {opt.label}
            </button>
          ))}
        </div>

        <div className="m3-field-sub" style={{ marginBottom: 7 }}>
          停靠位置
        </div>
        <div className="pill-grid-3" style={{ marginBottom: 10 }}>
          {POSITION_OPTIONS.map((opt) => (
            <button
              key={opt.id}
              type="button"
              className={`pill-item selectable ${
                cfg.taskbarPosition === opt.id ? "selected" : ""
              }`}
              onClick={() => patch({ taskbarPosition: opt.id })}
            >
              {opt.label}
            </button>
          ))}
        </div>

        <div className="pill-item" style={{ flexDirection: "column", alignItems: "stretch", gap: 6 }}>
          <div style={{ display: "flex", justifyContent: "space-between" }}>
            <span className="pill-key">水平位置微调</span>
            <span className="pill-val">
              {cfg.taskbarOffsetX > 0
                ? `+${cfg.taskbarOffsetX}px`
                : `${cfg.taskbarOffsetX}px`}
            </span>
          </div>
          <input
            type="range"
            className="m3-range"
            min={-300}
            max={300}
            step={5}
            value={cfg.taskbarOffsetX}
            onChange={(e) => patch({ taskbarOffsetX: Number(e.target.value) })}
          />
        </div>
      </div>

      {/* Refresh, Alerts & Startup Bento Card */}
      <div className="bento-card">
        <div className="card-head">
          <span className="card-title">
            <Bell size={13} /> 刷新、预警与自启
          </span>
        </div>

        <div className="m3-field-row">
          <div>
            <div className="m3-field-label">后台刷新间隔</div>
            <div className="m3-field-sub">轻量 Cookie 保活轮询（分钟）</div>
          </div>
          <input
            type="number"
            min={1}
            max={120}
            className="m3-input compact"
            value={cfg.refreshIntervalMinutes}
            onChange={(e) =>
              patch({
                refreshIntervalMinutes: Math.max(
                  1,
                  Math.min(120, Number(e.target.value) || 5)
                ),
              })
            }
          />
        </div>

        <div className="m3-field-row">
          <div>
            <div className="m3-field-label">偏低 / 告急预警阈值（GB）</div>
            <div className="m3-field-sub">低于设定值时任务栏变黄 / 变红</div>
          </div>
          <div style={{ display: "flex", gap: 6 }}>
            <input
              type="number"
              min={0}
              step={1}
              title="偏低预警 GB"
              className="m3-input compact"
              style={{ width: 54 }}
              value={cfg.warningGb}
              onChange={(e) =>
                patch({ warningGb: Math.max(0, Number(e.target.value) || 0) })
              }
            />
            <input
              type="number"
              min={0}
              step={0.5}
              title="告急预警 GB"
              className="m3-input compact"
              style={{ width: 54 }}
              value={cfg.criticalGb}
              onChange={(e) =>
                patch({ criticalGb: Math.max(0, Number(e.target.value) || 0) })
              }
            />
          </div>
        </div>

        <div className="m3-field-row">
          <span className="m3-field-label">低流量 Windows 通知</span>
          <M3Switch
            checked={cfg.enableLowTrafficNotifications}
            onChange={(v) => patch({ enableLowTrafficNotifications: v })}
            ariaLabel="低流量通知"
          />
        </div>

        <div className="m3-field-row">
          <span className="m3-field-label">会话过期提醒</span>
          <M3Switch
            checked={cfg.enableSessionExpiredNotifications}
            onChange={(v) => patch({ enableSessionExpiredNotifications: v })}
            ariaLabel="会话过期提醒"
          />
        </div>

        <div className="m3-field-row">
          <div>
            <div className="m3-field-label">开机自动启动</div>
            <div className="m3-field-sub">写入当前用户注册表启动项</div>
          </div>
          <M3Switch
            checked={cfg.autoStart}
            onChange={(v) => patch({ autoStart: v })}
            ariaLabel="开机自动启动"
          />
        </div>
      </div>

      {/* DPAPI Credential Autofill Bento Card */}
      <div className="bento-card">
        <div className="card-head">
          <span className="card-title">
            <KeyRound size={13} /> 学号密码本地加密预填
          </span>
          {state.hasSavedCredentials && (
            <span className="card-badge">已加密</span>
          )}
        </div>
        <div className="m3-field-sub" style={{ marginBottom: 8 }}>
          通过 Windows DPAPI 仅在本机加密，打开登录窗时自动填入并聚焦验证码框（验证码由你手动输入）。
        </div>
        <div className="pill-stack">
          <input
            className="m3-input"
            placeholder="学号 / 校园网账号"
            value={username}
            onChange={(e) => setUsername(e.target.value)}
          />
          <input
            className="m3-input"
            type="password"
            placeholder={
              state.hasSavedCredentials
                ? "已加密保存（输入新密码可更新）"
                : "校园网自助服务密码"
            }
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
          <div className="m3-btn-row" style={{ marginTop: 2 }}>
            <button className="m3-btn primary" onClick={handleSaveCreds}>
              加密保存
            </button>
            {state.hasSavedCredentials && (
              <button className="m3-btn danger" onClick={handleClearCreds}>
                <Trash2 size={13} /> 清除
              </button>
            )}
          </div>
          {credMsg && <div className="m3-field-sub">{credMsg}</div>}
        </div>
      </div>

      {/* SAM Calibration & Diagnostics Bento Card */}
      <div className="bento-card">
        <div className="card-head">
          <span className="card-title">
            <Stethoscope size={13} /> SAM 页面校准与诊断
          </span>
        </div>

        <div className="pill-stack">
          <input
            className="m3-input"
            placeholder="入口地址，如 http://sam.hqu.edu.cn"
            value={cfg.portalUrl}
            onChange={(e) => patch({ portalUrl: e.target.value })}
          />
          <input
            className="m3-input"
            placeholder="目标流量页 URL（登录后自动记录）"
            value={cfg.flowPageUrl ?? ""}
            onChange={(e) =>
              patch({ flowPageUrl: e.target.value.trim() || null })
            }
          />
          <div className="m3-btn-row" style={{ marginTop: 2 }}>
            <button
              className="m3-btn soft"
              disabled={diagLoading}
              onClick={handleDiagnose}
            >
              <Stethoscope size={13} />
              {diagLoading ? "正在诊断..." : "诊断当前页面"}
            </button>
            <button
              className="m3-btn"
              onClick={() => patch({ demoMode: !cfg.demoMode })}
            >
              <Sparkles size={13} />
              {cfg.demoMode ? "关闭演示" : "演示模式"}
            </button>
          </div>
        </div>

        {diagError && (
          <div className="m3-diag-box" style={{ color: "var(--warn-text)" }}>
            {diagError}
          </div>
        )}

        {diagResult && (
          <div className="m3-diag-box">
            <div>
              <strong>页面：</strong>
              {diagResult.url}
            </div>
            {diagResult.parseNotes.map((n, i) => (
              <div key={i}>• {n}</div>
            ))}
            {diagResult.candidateLinks.length > 0 && (
              <div style={{ marginTop: 6 }}>
                <strong>点击候选子页设为流量页：</strong>
                <div style={{ display: "flex", flexWrap: "wrap", gap: 4, marginTop: 4 }}>
                  {diagResult.candidateLinks.slice(0, 8).map(([label, url]) => (
                    <button
                      key={url}
                      className="m3-btn sm soft"
                      onClick={() => patch({ flowPageUrl: url })}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>
            )}
            {diagResult.sanitizedExcerpt && (
              <div style={{ marginTop: 6 }}>{diagResult.sanitizedExcerpt}</div>
            )}
          </div>
        )}

        <div style={{ marginTop: 8 }}>
          <button
            className="m3-link-btn"
            onClick={() => setShowRegex((v) => !v)}
          >
            {showRegex ? "▲ 收起高级正则校准" : "▼ 展开高级正则校准"}
          </button>
          {showRegex && (
            <div className="pill-stack" style={{ marginTop: 6 }}>
              <input
                className="m3-input"
                placeholder="剩余流量正则，如 剩余流量[:：]?\\s*([\\d.]+)\\s*([GMK]B?)"
                value={cfg.customRules.remainingRegex ?? ""}
                onChange={(e) =>
                  patch({
                    customRules: {
                      ...cfg.customRules,
                      remainingRegex: e.target.value.trim() || null,
                    },
                  })
                }
              />
              <input
                className="m3-input"
                placeholder="已用流量正则（可选）"
                value={cfg.customRules.usedRegex ?? ""}
                onChange={(e) =>
                  patch({
                    customRules: {
                      ...cfg.customRules,
                      usedRegex: e.target.value.trim() || null,
                    },
                  })
                }
              />
              <input
                className="m3-input"
                placeholder="总流量正则（可选）"
                value={cfg.customRules.totalRegex ?? ""}
                onChange={(e) =>
                  patch({
                    customRules: {
                      ...cfg.customRules,
                      totalRegex: e.target.value.trim() || null,
                    },
                  })
                }
              />
              <input
                className="m3-input"
                placeholder="周期到期日正则（可选）"
                value={cfg.customRules.cycleEndRegex ?? ""}
                onChange={(e) =>
                  patch({
                    customRules: {
                      ...cfg.customRules,
                      cycleEndRegex: e.target.value.trim() || null,
                    },
                  })
                }
              />
            </div>
          )}
        </div>
      </div>
    </>
  );
};
