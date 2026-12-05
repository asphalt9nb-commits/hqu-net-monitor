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
  ThemePreference,
} from "../types";

interface Props {
  state: AppStatePayload;
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onSaveCredentials: (username: string, password: string) => Promise<void>;
  onClearCredentials: () => Promise<void>;
  onDiagnose: () => Promise<DiagnosticResult>;
}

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
  const [showAdvancedRegex, setShowAdvancedRegex] = useState(false);

  const patchConfig = (partial: Partial<AppConfig>) => {
    void onSaveConfig({ ...cfg, ...partial });
  };

  const handleSaveCreds = async () => {
    setCredMsg(null);
    try {
      await onSaveCredentials(username, password);
      setPassword("");
      setCredMsg("已通过 Windows DPAPI 加密保存，下次登录自动预填。");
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
      {/* Taskbar Display Settings */}
      <div className="card">
        <div className="section-title">
          <LayoutPanelTop size={13} /> 任务栏内嵌显示
        </div>

        <div className="form-row">
          <div>
            <div className="form-label">显示任务栏内嵌条</div>
            <div className="form-sub">关闭后仅保留右下角系统托盘图标</div>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              checked={cfg.showTaskbarWidget}
              onChange={(e) =>
                patchConfig({ showTaskbarWidget: e.target.checked })
              }
            />
            <span className="slider" />
          </label>
        </div>

        <div className="form-row">
          <span className="form-label">任务栏文字格式</span>
          <select
            className="select compact"
            value={cfg.displayFormat}
            onChange={(e) =>
              patchConfig({ displayFormat: e.target.value as DisplayFormat })
            }
          >
            <option value="remainingWithPercent">余 42.3G · 42%</option>
            <option value="usedOverTotal">57.7 / 100G</option>
            <option value="remainingWithSpeed">余 42.3G + 实时网速</option>
            <option value="compactRemaining">极简 42.3G</option>
          </select>
        </div>

        <div className="form-row">
          <span className="form-label">停靠位置</span>
          <select
            className="select compact"
            value={cfg.taskbarPosition}
            onChange={(e) =>
              patchConfig({
                taskbarPosition: e.target.value as TaskbarPosition,
              })
            }
          >
            <option value="taskbarRight">任务栏右侧（托盘左邻）</option>
            <option value="taskbarLeft">任务栏左侧</option>
            <option value="floatingOverlay">任务栏上方悬浮条</option>
          </select>
        </div>

        <div className="form-col">
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              fontSize: 12,
            }}
          >
            <span>水平位置微调</span>
            <span style={{ color: "var(--text-secondary)" }}>
              {cfg.taskbarOffsetX > 0
                ? `+${cfg.taskbarOffsetX}px`
                : `${cfg.taskbarOffsetX}px`}
            </span>
          </div>
          <input
            type="range"
            min={-300}
            max={300}
            step={5}
            value={cfg.taskbarOffsetX}
            onChange={(e) =>
              patchConfig({ taskbarOffsetX: Number(e.target.value) })
            }
          />
        </div>

        <div className="form-row">
          <span className="form-label">面板主题</span>
          <select
            className="select compact"
            value={cfg.theme}
            onChange={(e) =>
              patchConfig({ theme: e.target.value as ThemePreference })
            }
          >
            <option value="system">跟随系统</option>
            <option value="dark">深色</option>
            <option value="light">浅色</option>
          </select>
        </div>
      </div>

      {/* Refresh, Alerts & System */}
      <div className="card">
        <div className="section-title">
          <Bell size={13} /> 刷新、预警与启动
        </div>

        <div className="form-row">
          <span className="form-label">后台刷新间隔（分钟）</span>
          <input
            type="number"
            min={1}
            max={120}
            className="input compact"
            value={cfg.refreshIntervalMinutes}
            onChange={(e) =>
              patchConfig({
                refreshIntervalMinutes: Math.max(
                  1,
                  Math.min(120, Number(e.target.value) || 5)
                ),
              })
            }
          />
        </div>

        <div className="form-row">
          <div>
            <div className="form-label">流量偏低预警（变黄）</div>
            <div className="form-sub">低于设定 GB 或百分比触发提醒</div>
          </div>
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <input
              type="number"
              min={0}
              step={1}
              className="input compact"
              style={{ width: 56 }}
              value={cfg.warningGb}
              onChange={(e) =>
                patchConfig({ warningGb: Math.max(0, Number(e.target.value) || 0) })
              }
            />
            <span className="form-sub">GB</span>
          </div>
        </div>

        <div className="form-row">
          <div>
            <div className="form-label">流量告急预警（变红）</div>
            <div className="form-sub">低于设定 GB 时强提醒</div>
          </div>
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <input
              type="number"
              min={0}
              step={0.5}
              className="input compact"
              style={{ width: 56 }}
              value={cfg.criticalGb}
              onChange={(e) =>
                patchConfig({
                  criticalGb: Math.max(0, Number(e.target.value) || 0),
                })
              }
            />
            <span className="form-sub">GB</span>
          </div>
        </div>

        <div className="form-row">
          <span className="form-label">低流量 Windows 系统通知</span>
          <label className="switch">
            <input
              type="checkbox"
              checked={cfg.enableLowTrafficNotifications}
              onChange={(e) =>
                patchConfig({
                  enableLowTrafficNotifications: e.target.checked,
                })
              }
            />
            <span className="slider" />
          </label>
        </div>

        <div className="form-row">
          <span className="form-label">会话过期系统通知</span>
          <label className="switch">
            <input
              type="checkbox"
              checked={cfg.enableSessionExpiredNotifications}
              onChange={(e) =>
                patchConfig({
                  enableSessionExpiredNotifications: e.target.checked,
                })
              }
            />
            <span className="slider" />
          </label>
        </div>

        <div className="form-row">
          <div>
            <div className="form-label">开机自动启动</div>
            <div className="form-sub">写入当前用户注册表启动项</div>
          </div>
          <label className="switch">
            <input
              type="checkbox"
              checked={cfg.autoStart}
              onChange={(e) => patchConfig({ autoStart: e.target.checked })}
            />
            <span className="slider" />
          </label>
        </div>
      </div>

      {/* DPAPI Credential Autofill */}
      <div className="card">
        <div className="section-title">
          <KeyRound size={13} /> 学号密码加密预填（可选）
        </div>
        <div className="form-sub" style={{ marginBottom: 8 }}>
          使用 Windows DPAPI 本地加密保存，仅在打开登录窗时自动填入账号密码并聚焦到验证码框（验证码由你手动输入）。
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
          <input
            className="input"
            placeholder="学号 / 校园网账号"
            value={username}
            onChange={(e) => setUsername(e.target.value)}
          />
          <input
            className="input"
            type="password"
            placeholder={
              state.hasSavedCredentials
                ? "已加密保存（留空不变，输入新密码可更新）"
                : "校园网自助服务密码"
            }
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
          <div className="btn-row">
            <button className="btn primary" onClick={handleSaveCreds}>
              加密保存
            </button>
            {state.hasSavedCredentials && (
              <button className="btn danger" onClick={handleClearCreds}>
                <Trash2 size={13} /> 清除
              </button>
            )}
          </div>
          {credMsg && <div className="form-sub">{credMsg}</div>}
        </div>
      </div>

      {/* SAM Portal Calibration & Diagnostics */}
      <div className="card">
        <div className="section-title">
          <Stethoscope size={13} /> SAM 页面校准与诊断
        </div>

        <div className="form-col">
          <span className="form-label">自助服务入口地址</span>
          <input
            className="input"
            value={cfg.portalUrl}
            onChange={(e) => patchConfig({ portalUrl: e.target.value })}
          />
        </div>

        <div className="form-col">
          <span className="form-label">流量查询页地址（登录后自动记录）</span>
          <input
            className="input"
            placeholder="留空则自动探测框架与流量子页"
            value={cfg.flowPageUrl ?? ""}
            onChange={(e) =>
              patchConfig({
                flowPageUrl: e.target.value.trim() || null,
              })
            }
          />
        </div>

        <div className="btn-row" style={{ marginTop: 8 }}>
          <button
            className="btn"
            disabled={diagLoading}
            onClick={handleDiagnose}
          >
            <Stethoscope size={13} />
            {diagLoading ? "正在诊断..." : "诊断当前页面"}
          </button>
          <button
            className="btn"
            onClick={() => patchConfig({ demoMode: !cfg.demoMode })}
          >
            <Sparkles size={13} />
            {cfg.demoMode ? "关闭演示" : "演示模式"}
          </button>
        </div>

        {diagError && (
          <div className="diag-box" style={{ color: "var(--warn)" }}>
            {diagError}
          </div>
        )}

        {diagResult && (
          <div className="diag-box">
            <div>
              <strong>页面：</strong>
              {diagResult.url}
            </div>
            {diagResult.parseNotes.map((n, i) => (
              <div key={i}>• {n}</div>
            ))}
            {diagResult.candidateLinks.length > 0 && (
              <div style={{ marginTop: 6 }}>
                <strong>点击下方候选子页设为流量页：</strong>
                <div
                  style={{
                    display: "flex",
                    flexWrap: "wrap",
                    gap: 4,
                    marginTop: 4,
                  }}
                >
                  {diagResult.candidateLinks.slice(0, 8).map(([label, url]) => (
                    <button
                      key={url}
                      className="btn sm"
                      onClick={() => patchConfig({ flowPageUrl: url })}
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

        <div style={{ marginTop: 10 }}>
          <button
            className="footer-link"
            onClick={() => setShowAdvancedRegex((v) => !v)}
          >
            {showAdvancedRegex
              ? "▲ 收起自定义正则规则"
              : "▼ 展开自定义正则校准（高级）"}
          </button>
          {showAdvancedRegex && (
            <div style={{ marginTop: 6, display: "flex", flexDirection: "column", gap: 6 }}>
              <input
                className="input"
                placeholder="剩余流量正则，如 剩余流量[:：]?\\s*([\\d.]+)\\s*([GMK]B?)"
                value={cfg.customRules.remainingRegex ?? ""}
                onChange={(e) =>
                  patchConfig({
                    customRules: {
                      ...cfg.customRules,
                      remainingRegex: e.target.value.trim() || null,
                    },
                  })
                }
              />
              <input
                className="input"
                placeholder="已用流量正则（可选）"
                value={cfg.customRules.usedRegex ?? ""}
                onChange={(e) =>
                  patchConfig({
                    customRules: {
                      ...cfg.customRules,
                      usedRegex: e.target.value.trim() || null,
                    },
                  })
                }
              />
              <input
                className="input"
                placeholder="总流量正则（可选）"
                value={cfg.customRules.totalRegex ?? ""}
                onChange={(e) =>
                  patchConfig({
                    customRules: {
                      ...cfg.customRules,
                      totalRegex: e.target.value.trim() || null,
                    },
                  })
                }
              />
              <input
                className="input"
                placeholder="周期到期日正则（可选）"
                value={cfg.customRules.cycleEndRegex ?? ""}
                onChange={(e) =>
                  patchConfig({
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
