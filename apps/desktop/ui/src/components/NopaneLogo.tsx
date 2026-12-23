import { useId } from "react";

/** Quelle: assets/brand/nopane-icon.svg */
export function NopaneLogo({ size = 32 }: { size?: number }) {
  const id = useId();
  return (
    <svg width={size} height={size} viewBox="0 0 512 512" aria-hidden style={{ flexShrink: 0 }}>
      <defs>
        <linearGradient id={`${id}bg`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#8A5A9E" />
          <stop offset=".5" stopColor="#3A3468" />
          <stop offset="1" stopColor="#2F68B4" />
        </linearGradient>
        <linearGradient id={`${id}gl`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#FFFFFF" />
          <stop offset="1" stopColor="#CFC9FF" />
        </linearGradient>
      </defs>
      <rect width="512" height="512" rx="112" fill={`url(#${id}bg)`} />
      <rect x="4" y="4" width="504" height="504" rx="108" fill="none" stroke="#fff" strokeOpacity=".22" strokeWidth="8" />
      <path
        fill={`url(#${id}gl)`}
        d="M112 196a84 84 0 0 1 84-84H316a84 84 0 0 1 84 84V380a20 20 0 0 1-20 20H328a20 20 0 0 1-20-20V248a44 44 0 0 0-44-44H248a44 44 0 0 0-44 44V380a20 20 0 0 1-20 20H132a20 20 0 0 1-20-20z"
      />
      <rect x="224" y="282" width="64" height="118" rx="20" fill={`url(#${id}gl)`} opacity=".42" />
    </svg>
  );
}
