import React, { useMemo } from "react";

interface Props {
  size?: number;
}

function makeScallopPath(
  cx = 50,
  cy = 50,
  rBase = 43,
  amp = 4.2,
  lobes = 8
): string {
  const steps = 100;
  let d = "";
  for (let i = 0; i <= steps; i++) {
    const theta = (i / steps) * Math.PI * 2;
    const r = rBase + amp * Math.cos(lobes * theta);
    const x = cx + r * Math.cos(theta);
    const y = cy + r * Math.sin(theta);
    d += (i === 0 ? "M" : "L") + x.toFixed(2) + "," + y.toFixed(2) + " ";
  }
  return d + "Z";
}

export const ScallopBadge: React.FC<Props> = ({ size = 28 }) => {
  const scallopPath = useMemo(() => makeScallopPath(50, 50, 43, 4.2, 8), []);

  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 100 100"
      style={{ flexShrink: 0, display: "block" }}
      aria-hidden="true"
    >
      <path d={scallopPath} fill="var(--blue)" />
      {/* Crisp centered white Wi-Fi / campus flow icon */}
      <g
        fill="none"
        stroke="#ffffff"
        strokeWidth="6.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        <path d="M 30 47 A 28 28 0 0 1 70 47" />
        <path d="M 38 56 A 17 17 0 0 1 62 56" />
        <circle cx="50" cy="65" r="3.6" fill="#ffffff" stroke="none" />
      </g>
    </svg>
  );
};
