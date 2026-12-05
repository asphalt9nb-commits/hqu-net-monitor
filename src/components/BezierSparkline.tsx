import React, { useEffect, useRef, useState } from "react";
import { DailyUsageEntry } from "../types";

interface Props {
  days: DailyUsageEntry[];
  onHoverChange?: (entry: DailyUsageEntry | null) => void;
  height?: number;
}

function hexToRgba(color: string, alpha: number): string {
  const c = color.trim();
  if (c.startsWith("#")) {
    let hex = c.slice(1);
    if (hex.length === 3) {
      hex = hex
        .split("")
        .map((ch) => ch + ch)
        .join("");
    }
    const r = parseInt(hex.slice(0, 2), 16) || 22;
    const g = parseInt(hex.slice(2, 4), 16) || 119;
    const b = parseInt(hex.slice(4, 6), 16) || 255;
    return `rgba(${r}, ${g}, ${b}, ${alpha})`;
  }
  return `rgba(22, 119, 255, ${alpha})`;
}

export const BezierSparkline: React.FC<Props> = ({
  days,
  onHoverChange,
  height = 88,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [hoveredIdx, setHoveredIdx] = useState<number | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    const render = () => {
      const dpr = window.devicePixelRatio || 1;
      const rect = canvas.getBoundingClientRect();
      const w = Math.max(40, rect.width);
      const h = height;

      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);

      const ctx = canvas.getContext("2d");
      if (!ctx) return;

      ctx.save();
      ctx.scale(dpr, dpr);
      ctx.clearRect(0, 0, w, h);

      const styles = getComputedStyle(document.body);
      const blue = styles.getPropertyValue("--blue").trim() || "#1677ff";

      const values = days.map((d) => d.usedMb / 1024);
      const maxVal = Math.max(0.5, ...values);
      const padX = 8;
      const padTop = 10;
      const padBottom = 8;
      const plotW = Math.max(1, w - padX * 2);
      const plotH = Math.max(1, h - padTop - padBottom);

      const pts = values.map((v, idx) => {
        const t = values.length > 1 ? idx / (values.length - 1) : 0.5;
        return {
          x: padX + t * plotW,
          y: padTop + plotH * (1 - v / maxVal),
        };
      });

      if (pts.length === 0) {
        ctx.restore();
        return;
      }

      const traceCurve = () => {
        ctx.beginPath();
        ctx.moveTo(pts[0].x, pts[0].y);
        if (pts.length === 1) {
          ctx.lineTo(pts[0].x + 1, pts[0].y);
          return;
        }
        for (let i = 0; i < pts.length - 1; i++) {
          const midX = (pts[i].x + pts[i + 1].x) / 2;
          const midY = (pts[i].y + pts[i + 1].y) / 2;
          ctx.quadraticCurveTo(pts[i].x, pts[i].y, midX, midY);
        }
        const last = pts[pts.length - 1];
        ctx.lineTo(last.x, last.y);
      };

      // Soft vertical gradient fill beneath curve (axis-free, zero gridlines)
      traceCurve();
      ctx.lineTo(pts[pts.length - 1].x, h);
      ctx.lineTo(pts[0].x, h);
      ctx.closePath();

      const grad = ctx.createLinearGradient(0, padTop, 0, h);
      grad.addColorStop(0, hexToRgba(blue, 0.22));
      grad.addColorStop(1, hexToRgba(blue, 0.0));
      ctx.fillStyle = grad;
      ctx.fill();

      // Smooth curve stroke
      traceCurve();
      ctx.strokeStyle = blue;
      ctx.lineWidth = 2;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.stroke();

      // Hover focus dot
      if (hoveredIdx !== null && pts[hoveredIdx]) {
        const p = pts[hoveredIdx];
        ctx.beginPath();
        ctx.arc(p.x, p.y, 6, 0, Math.PI * 2);
        ctx.fillStyle = hexToRgba(blue, 0.2);
        ctx.fill();

        ctx.beginPath();
        ctx.arc(p.x, p.y, 3.3, 0, Math.PI * 2);
        ctx.fillStyle = blue;
        ctx.fill();
      }

      ctx.restore();
    };

    render();
    const obs = new MutationObserver(render);
    obs.observe(document.body, { attributes: true, attributeFilter: ["class"] });
    window.addEventListener("resize", render);
    return () => {
      obs.disconnect();
      window.removeEventListener("resize", render);
    };
  }, [days, hoveredIdx, height]);

  const handleMove = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (days.length === 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const relX = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const idx = Math.round((relX / Math.max(1, rect.width)) * (days.length - 1));
    if (idx !== hoveredIdx) {
      setHoveredIdx(idx);
      onHoverChange?.(days[idx] ?? null);
    }
  };

  const handleLeave = () => {
    setHoveredIdx(null);
    onHoverChange?.(null);
  };

  return (
    <canvas
      ref={canvasRef}
      onMouseMove={handleMove}
      onMouseLeave={handleLeave}
      style={{
        width: "100%",
        height: `${height}px`,
        display: "block",
        cursor: "crosshair",
      }}
    />
  );
};
