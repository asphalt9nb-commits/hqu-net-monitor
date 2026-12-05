import React, { useState } from "react";
import { Flame, TrendingUp } from "lucide-react";
import { AppStatePayload, DailyUsageEntry } from "../types";
import { BezierSparkline } from "./BezierSparkline";

interface Props {
  state: AppStatePayload;
}

function heatLevel(gb: number, maxGb: number): number {
  if (gb <= 0.01) return 0;
  const ratio = gb / Math.max(0.5, maxGb);
  if (ratio < 0.25) return 1;
  if (ratio < 0.55) return 2;
  if (ratio < 0.82) return 3;
  return 4;
}

export const TrendsTab: React.FC<Props> = ({ state }) => {
  const { trend, snapshot } = state;
  const [hovered, setHovered] = useState<DailyUsageEntry | null>(null);

  const maxGb = Math.max(
    1.0,
    ...trend.days.map((d) => d.usedMb / 1024)
  );
  const dailyBudgetGb =
    snapshot?.dailyBudgetMb != null ? snapshot.dailyBudgetMb / 1024 : null;

  return (
    <>
      {/* Smooth Axis-Free Quadratic Bezier Sparkline + Expressive Blue Heatmap */}
      <div className="bento-card">
        <div className="card-head">
          <span className="card-title">
            <TrendingUp size={13} /> 近 7 天用量曲线
          </span>
          <span className="card-badge">
            {hovered
              ? `${hovered.date.slice(5)} · ${(hovered.usedMb / 1024).toFixed(2)}G`
              : `日均 ${trend.sevenDayAvgGb.toFixed(2)}G`}
          </span>
        </div>

        <BezierSparkline
          days={trend.days}
          onHoverChange={setHovered}
          height={92}
        />

        <div className="hm-strip">
          {trend.days.map((d) => {
            const gb = d.usedMb / 1024;
            const lvl = heatLevel(gb, maxGb);
            return (
              <div
                key={d.date}
                className="hm-cell"
                title={`${d.date}: ${gb.toFixed(2)} GB`}
                onMouseEnter={() => setHovered(d)}
                onMouseLeave={() => setHovered(null)}
              >
                <div className={`hm-block hm-lvl-${lvl}`} />
                <span className="hm-day">{d.date.slice(8)}日</span>
              </div>
            );
          })}
        </div>
      </div>

      {/* 3-Tile Bento Usage Forecast */}
      <div className="bento-trio">
        <div className="bento-tile">
          <span className="tile-label">今日已用</span>
          <span className="tile-val">{trend.todayUsedGb.toFixed(2)}G</span>
          <span className="tile-hint">本地快照累计</span>
        </div>

        <div className="bento-tile">
          <span className="tile-label">近 7 天日均</span>
          <span className="tile-val">{trend.sevenDayAvgGb.toFixed(2)}G</span>
          <span className="tile-hint">
            {dailyBudgetGb !== null
              ? `预算 ${dailyBudgetGb.toFixed(1)}G/天`
              : "按活跃天计算"}
          </span>
        </div>

        <div className="bento-tile">
          <span className="tile-label">
            <Flame size={11} /> 预计可用
          </span>
          <span
            className="tile-val"
            style={{
              color:
                trend.projectedDaysLeft === null
                  ? "var(--text)"
                  : trend.willExceedCycle
                  ? "#d97706"
                  : "var(--blue)",
            }}
          >
            {trend.projectedDaysLeft !== null
              ? `${Math.min(99, trend.projectedDaysLeft).toFixed(0)} 天`
              : "--"}
          </span>
          <span className="tile-hint">
            {trend.projectedDaysLeft !== null
              ? trend.willExceedCycle
                ? "可能提前用尽"
                : "足以撑到期末"
              : "等待更多样本"}
          </span>
        </div>
      </div>

      {/* Cycle Summary Pills */}
      <div className="bento-card">
        <div className="pill-stack">
          <div className="pill-item">
            <span className="pill-key">本周期累计已用</span>
            <span className="pill-val">
              {trend.cycleTotalUsedGb.toFixed(2)} GB
            </span>
          </div>
          <div className="pill-item">
            <span className="pill-key">周期重置策略</span>
            <span className="pill-val">换周期自动清零重计</span>
          </div>
        </div>
      </div>
    </>
  );
};
