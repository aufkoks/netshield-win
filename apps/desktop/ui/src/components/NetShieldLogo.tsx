"use client";

import { useId } from "react";

interface NetShieldLogoProps {
  size?: number;
  className?: string;
}

/**
 * Gestochen scharfes Vektor-Logo für NetShieldWin (rotes Schild, dunkler Kern,
 * weißes „N“ optisch im breiteren oberen Schildbereich zentriert).
 */
export function NetShieldLogo({ size = 32, className }: NetShieldLogoProps) {
  const uid = useId().replace(/:/g, "");
  const borderGradId = `ns-shield-border-${uid}`;
  const innerGradId = `ns-shield-inner-${uid}`;

  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 128 128"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className={className}
      aria-label="NetShieldWin Logo"
      style={{
        display: "block",
        flexShrink: 0,
        width: size,
        height: size,
        minWidth: size,
        minHeight: size,
      }}
    >
      <defs>
        <linearGradient id={borderGradId} x1="64" y1="8" x2="64" y2="120" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#ff6b6b" />
          <stop offset="52%" stopColor="#fa5252" />
          <stop offset="100%" stopColor="#c92a2a" />
        </linearGradient>
        <linearGradient id={innerGradId} x1="64" y1="18" x2="64" y2="108" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#2c2c2c" />
          <stop offset="100%" stopColor="#1b1b1d" />
        </linearGradient>
      </defs>

      {/* Äußeres rotes Schild */}
      <path
        d="M64 8 L108 21 C111.5 22 114 25.2 114 28.9 V56.5 C114 86.2 94.1 108.4 66.8 119.1 C65 119.8 63 119.8 61.2 119.1 C33.9 108.4 14 86.2 14 56.5 V28.9 C14 25.2 16.5 22 20 21 Z"
        fill={`url(#${borderGradId})`}
      />

      {/* Innerer dunkler Kern */}
      <path
        d="M64 18.5 L100.5 29.2 C102.6 29.8 104 31.7 104 33.9 V56.2 C104 80.5 87.9 98.8 65.5 108.2 C64.5 108.6 63.5 108.6 62.5 108.2 C40.1 98.8 24 80.5 24 56.2 V33.9 C24 31.7 25.4 29.8 27.5 29.2 Z"
        fill={`url(#${innerGradId})`}
      />

      {/* Weißes „N“ — optisch ~8% weiter oben im breiteren Schildbereich zentriert */}
      <path
        d="M45 77 V38.5 H55.5 L72.5 62.8 V38.5 H83 V77 H72.5 L55.5 52.7 V77 Z"
        fill="#F8F9FA"
      />
    </svg>
  );
}
