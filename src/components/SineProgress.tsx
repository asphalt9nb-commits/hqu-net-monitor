import React, { useEffect, useRef } from "react";
import { AlertLevel } from "../types";

interface Props {
  /** Progress fraction between 0.0 and 1.0 */
  progress: number;
  /** Whether the sine wave actively flows (flattens smoothly to straight line when false) */
  active: boolean;
  alertLevel: AlertLevel;
  height?: number;
}

export const SineProgress: React.FC<Props> = ({
  progress,
  active,
  alertLevel,
  height = 16,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const stateRef = useRef({
    progress: Math.max(0, Math.min(1, progress)),
    targetProgress: Math.max(0, Math.min(1, progress)),
    amp: active ? 3.1 : 0,
    targetAmp: active ? 3.1 : 0,
    phase: 0,
    alertLevel,
  });

  useEffect(() => {
    stateRef.current.targetProgress = Math.max(0, Math.min(1, progress));
    stateRef.current.targetAmp = active ? 3.1 : 0.0;
    stateRef.current.alertLevel = alertLevel;
  }, [progress, active, alertLevel]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    let rafId = 0;
    let lastTime = performance.now();

    const draw = (now: number) => {
      const dt = Math.min(0.05, (now - lastTime) / 1000);
      lastTime = now;

      const s = stateRef.current;
      // Smoothly lerp amplitude and progress
      s.amp += (s.targetAmp - s.amp) * Math.min(1, dt * 8);
      s.progress += (s.targetProgress - s.progress) * Math.min(1, dt * 7);
      if (s.amp > 0.02) {
        s.phase -= dt * 3.8;
      }

      const dpr = window.devicePixelRatio || 1;
      const rect = canvas.getBoundingClientRect();
      const w = Math.max(10, rect.width);
      const h = height;

      if (
        canvas.width !== Math.round(w * dpr) ||
        canvas.height !== Math.round(h * dpr)
      ) {
        canvas.width = Math.round(w * dpr);
        canvas.height = Math.round(h * dpr);
      }

      const ctx = canvas.getContext("2d");
      if (ctx) {
        ctx.save();
        ctx.scale(dpr, dpr);
        ctx.clearRect(0, 0, w, h);

        const styles = getComputedStyle(document.body);
        const blueColor = styles.getPropertyValue("--blue").trim() || "#1677ff";
        const trackColor =
          styles.getPropertyValue("--track").trim() || "#dae3ee";

        const activeColor =
          s.alertLevel === "warning"
            ? "#f59e0b"
            : s.alertLevel === "critical"
            ? "#ef4444"
            : s.alertLevel === "inactive"
            ? "#94a3b8"
            : blueColor;

        const padX = 4;
        const usableW = Math.max(0, w - padX * 2);
        const midY = h / 2;
        const fillEndX = padX + usableW * s.progress;
        const gap = s.progress > 0.02 && s.progress < 0.98 ? 5 : 0;

        // 1. Inactive right straight track
        const trackStart = Math.min(w - padX, fillEndX + gap);
        if (trackStart < w - padX - 1) {
          ctx.beginPath();
          ctx.moveTo(trackStart, midY);
          ctx.lineTo(w - padX, midY);
          ctx.strokeStyle = trackColor;
          ctx.lineWidth = 3;
          ctx.lineCap = "round";
          ctx.stroke();
        }

        // 2. Small stop dot at far right end
        ctx.beginPath();
        ctx.arc(w - padX, midY, 2.2, 0, Math.PI * 2);
        ctx.fillStyle = activeColor;
        ctx.fill();

        // 3. Active left flowing sine wave
        if (fillEndX > padX + 1) {
          const wavelength = 18;
          ctx.beginPath();
          const step = 1.5;
          for (let x = padX; x <= fillEndX; x += step) {
            const distFromEnd = Math.min(x - padX, fillEndX - x);
            const edgeTaper = Math.min(1, distFromEnd / 6);
            const y =
              midY +
              Math.sin(((x - padX) / wavelength) * Math.PI * 2 + s.phase) *
                s.amp *
                edgeTaper;
            if (x === padX) {
              ctx.moveTo(x, y);
            } else {
              ctx.lineTo(x, y);
            }
          }
          ctx.lineTo(fillEndX, midY);
          ctx.strokeStyle = activeColor;
          ctx.lineWidth = 3.1;
          ctx.lineCap = "round";
          ctx.lineJoin = "round";
          ctx.stroke();
        }

        ctx.restore();
      }

      rafId = requestAnimationFrame(draw);
    };

    rafId = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(rafId);
  }, [height]);

  return (
    <canvas
      ref={canvasRef}
      style={{
        width: "100%",
        height: `${height}px`,
        display: "block",
      }}
    />
  );
};
