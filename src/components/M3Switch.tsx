import React from "react";

interface Props {
  checked: boolean;
  onChange: (next: boolean) => void;
  ariaLabel?: string;
}

export const M3Switch: React.FC<Props> = ({
  checked,
  onChange,
  ariaLabel,
}) => {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      className="m3-switch"
      data-on={checked ? "true" : "false"}
      onClick={() => onChange(!checked)}
    >
      <span className="m3-switch-knob" />
    </button>
  );
};
