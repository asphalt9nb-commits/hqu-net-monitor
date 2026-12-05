import React, { useState } from "react";
import { TrendSummary } from "../types";

interface Props {
  trend: TrendSummary;
  dailyBudgetGb: number | null;
}

export const TrendChart: React.FC<Props> = ({ trend, dailyBudgetGb }) => {
  const [hoveredIdx, setHoveredIdx] = useState<number | null>(null);
  const days = trend.days;
  const maxVal = Math.max(
    1.0,
    dailyBudgetGb ?? 0,
    ...days.map((d) => d.usedMb / 1024)
  );

  const chartW = 318;
  const chartH = 128;
  const padTop = 14;
  const padBottom = 24;
  const plotH = chartH - padTop - padBottom;
  const barSlot = chartW / Math.max(1, days.length);
  const barW = Math.min(26, barSlot * 0.56);

  const budgetY =
    dailyBudgetGb && dailyBudgetGb > 0
      ? padTop + plotH * (1 - Math.min(1, dailyBudgetGb / maxVal))
      : null;

  const activeDay = hoveredIdx !== null ? days[hoveredIdx] : null;

  return (
    <div className="chart-wrap">
      <div className="chart-tooltip">
        <span>
          {activeDay
            ? `${activeDay.date} 当日消耗`
            : "近 7 天每日消耗（悬停柱条查看详情）"}
        </span>
        <strong>
          {activeDay
            ? `${(activeDay.usedMb / 1024).toFixed(2)} GB`
            : `日均 ${trend.sevenDayAvgGb.toFixed(2)} GB`}
        </strong>
      </div>

      <svg
        viewBox={`0 0 ${chartW} ${chartH}`}
        width="100%"
        height={chartH}
        style={{ display: "block", overflow: "visible" }}
      >
        <defs>
          <linearGradient id="barGrad" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#38bdf8" />
            <stop offset="100%" stopColor="#22c55e" stopOpacity="0.82" />
          </linearGradient>
          <linearGradient id="barGradWarn" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#f59e0b" />
            <stop offset="100%" stopColor="#ef4444" stopOpacity="0.85" />
          </linearGradient>
        </defs>

        {/* Horizontal gridlines */}
        {[0, 0.5, 1].map((ratio) => {
          const y = padTop + plotH * ratio;
          return (
            <line
              key={ratio}
              x1={0}
              y1={y}
              x2={chartW}
              y2={y}
              stroke="currentColor"
              strokeOpacity={0.08}
              strokeDasharray="3 3"
            />
          );
        })}

        {/* Daily Budget Reference Line */}
        {budgetY !== null && (
          <g>
            <line
              x1={0}
              y1={budgetY}
              x2={chartW}
              y2={budgetY}
              stroke="#38bdf8"
              strokeOpacity={0.55}
              strokeWidth={1.2}
              strokeDasharray="4 3"
            />
            <text
              x={chartW - 2}
              y={Math.max(10, budgetY - 4)}
              textAnchor="end"
              fontSize={9.5}
              fill="#38bdf8"
              opacity={0.9}
            >
              日均预算 {dailyBudgetGb?.toFixed(1)}G
            </text>
          </g>
        )}

        {/* Bars */}
        {days.map((d, idx) => {
          const gb = d.usedMb / 1024;
          const barH = gb > 0 ? Math.max(4, (gb / maxVal) * plotH) : 2;
          const x = idx * barSlot + (barSlot - barW) / 2;
          const y = padTop + plotH - barH;
          const isOverBudget = dailyBudgetGb !== null && dailyBudgetGb > 0 && gb > dailyBudgetGb * 1.15;
          const isHovered = hoveredIdx === idx;
          const shortLabel = d.date.slice(5); // MM-DD

          return (
            <g
              key={d.date}
              onMouseEnter={() => setHoveredIdx(idx)}
              onMouseLeave={() => setHoveredIdx(null)}
              style={{ cursor: "pointer" }}
            >
              {/* Invisible wider hit target */}
              <rect
                x={idx * barSlot}
                y={padTop}
                width={barSlot}
                height={plotH + padBottom}
                fill="transparent"
              />
              <rect
                x={x}
                y={y}
                width={barW}
                height={barH}
                rx={5}
                fill={
                  gb <= 0.001
                    ? "rgba(148,163,184,0.22)"
                    : isOverBudget
                    ? "url(#barGradWarn)"
                    : "url(#barGrad)"
                }
                opacity={hoveredIdx === null || isHovered ? 1 : 0.48}
                style={{ transition: "opacity 0.15s ease" }}
              />
              <text
                x={x + barW / 2}
                y={chartH - 5}
                textAnchor="middle"
                fontSize={10}
                fill="currentColor"
                opacity={isHovered ? 0.95 : 0.55}
              >
                {shortLabel}
              </text>
            </g>
          );
        })}
      </svg>
    </div>
  );
};
