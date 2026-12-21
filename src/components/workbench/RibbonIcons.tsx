import type { SVGProps } from "react";

type RibbonIconProps = SVGProps<SVGSVGElement> & { size?: number };

function Frame({ size, children, ...props }: RibbonIconProps & { children: React.ReactNode }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      {...props}
    >
      {children}
    </svg>
  );
}

/** Crisp flat multi-tone vector desktop icons: clean solid fills, hairline ink edges, zero gradients. */

export function FiSaveAero({ size = 18, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M6.5 4h15.8L27 8.7V26a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5.5A1.5 1.5 0 0 1 6.5 4Z"
        fill="#2b6cb0"
        stroke="#1b4370"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <rect
        x="9.5"
        y="4.5"
        width="11.5"
        height="7.5"
        rx="1"
        fill="#e6eef7"
        stroke="#486581"
        strokeWidth="1.1"
      />
      <rect x="13.2" y="6" width="3.8" height="4.2" rx="0.6" fill="#2b4c73" />
      <rect
        x="8.2"
        y="16.5"
        width="15.6"
        height="10.8"
        rx="1.2"
        fill="#fdfbf6"
        stroke="#627d98"
        strokeWidth="1.1"
      />
      <path
        d="M11 20h10M11 23h7"
        stroke="#3b82c4"
        strokeWidth="1.3"
        strokeLinecap="round"
      />
    </Frame>
  );
}

export function FiClipboard({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <rect
        x="6"
        y="5.5"
        width="20"
        height="23"
        rx="2.2"
        fill="#b7791f"
        stroke="#744210"
        strokeWidth="1.4"
      />
      <rect
        x="9"
        y="8.5"
        width="14"
        height="17"
        rx="1"
        fill="#f8fafc"
        stroke="#64748b"
        strokeWidth="1.1"
      />
      <path
        d="M12 13h8M12 16.5h8M12 20h5.5"
        stroke="#2b6cb0"
        strokeWidth="1.4"
        strokeLinecap="round"
      />
      <path d="M12 23h4.5" stroke="#c53030" strokeWidth="1.4" strokeLinecap="round" />
      <rect
        x="11"
        y="3"
        width="10"
        height="5"
        rx="1.5"
        fill="#cbd5e1"
        stroke="#475569"
        strokeWidth="1.25"
      />
      <rect x="13.8" y="4.7" width="4.4" height="1.6" rx="0.8" fill="#475569" />
    </Frame>
  );
}

export function FiNewGame({ size = 32, ...props }: RibbonIconProps) {
  const darkCells = [1, 3, 4, 6, 9, 11, 12, 14];
  return (
    <Frame size={size} {...props}>
      <rect
        x="4"
        y="4"
        width="22"
        height="22"
        rx="2.4"
        fill="#f8fafc"
        stroke="#334e68"
        strokeWidth="1.4"
      />
      {darkCells.map((cell) => {
        const col = cell % 4;
        const row = Math.floor(cell / 4);
        return (
          <rect
            key={cell}
            x={6 + col * 4.5}
            y={6 + row * 4.5}
            width="4.5"
            height="4.5"
            fill="#486b99"
          />
        );
      })}
      <rect x="6" y="6" width="18" height="18" stroke="#334e68" strokeWidth="0.9" opacity="0.65" />
      <circle cx="24" cy="24" r="5.8" fill="#2f855a" stroke="#1e563b" strokeWidth="1.4" />
      <path d="M24 21v6M21 24h6" stroke="#ffffff" strokeWidth="2" strokeLinecap="round" />
    </Frame>
  );
}

export function FiGameSetup({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <rect
        x="4"
        y="5.5"
        width="24"
        height="21"
        rx="2.5"
        fill="#f8fafc"
        stroke="#334e68"
        strokeWidth="1.4"
      />
      <rect x="4" y="5.5" width="24" height="5" rx="2.5" fill="#2b6cb0" />
      <path d="M4 10.5h24" stroke="#1e4e8c" strokeWidth="1.1" />
      <path d="M8.5 15.5h15M8.5 21h15" stroke="#94a3b8" strokeWidth="2" strokeLinecap="round" />
      <circle cx="13" cy="15.5" r="2.8" fill="#d97706" stroke="#92400e" strokeWidth="1.2" />
      <circle cx="19.5" cy="21" r="2.8" fill="#2f855a" stroke="#1e563b" strokeWidth="1.2" />
    </Frame>
  );
}

export function FiUndoMove({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M5 14 14 6.5v4.6c6.4 0 11 2.5 12.6 8.1.5 1.8.4 3.7-.2 5.7-1.6-3.7-5-5.6-12.4-5.6v4.7L5 14Z"
        fill="#dd6b20"
        stroke="#9c4221"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
    </Frame>
  );
}

export function FiFlipBoard({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M6.8 14A9.8 9.8 0 0 1 23 8"
        stroke="#2b6cb0"
        strokeWidth="2.6"
        strokeLinecap="round"
      />
      <path
        d="m23.4 4.2 4.4 4-4.8 2.9-.5-3.4.9-3.5Z"
        fill="#2b6cb0"
        stroke="#1e4e8c"
        strokeWidth="1"
        strokeLinejoin="round"
      />
      <path
        d="M25.2 18.4A9.8 9.8 0 0 1 9 24.4"
        stroke="#d69e2e"
        strokeWidth="2.6"
        strokeLinecap="round"
      />
      <path
        d="m8.6 28.2-4.4-4 4.8-2.9.5 3.4-.9 3.5Z"
        fill="#d69e2e"
        stroke="#975a16"
        strokeWidth="1"
        strokeLinejoin="round"
      />
      <rect
        x="10.4"
        y="10.4"
        width="11.2"
        height="11.2"
        rx="1.6"
        fill="#f8fafc"
        stroke="#334e68"
        strokeWidth="1.3"
      />
      <rect x="11.8" y="11.8" width="4.2" height="4.2" fill="#486b99" />
      <rect x="16" y="16" width="4.2" height="4.2" fill="#486b99" />
    </Frame>
  );
}

export function FiInfiniteAnalysis({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M16 16c-2.6-4.4-5-6.6-7.8-6.6a6.6 6.6 0 1 0 0 13.2c2.8 0 5.2-2.2 7.8-6.6Z"
        stroke="#2b6cb0"
        strokeWidth="3.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M16 16c2.6 4.4 5 6.6 7.8 6.6a6.6 6.6 0 1 0 0-13.2c-2.8 0-5.2 2.2-7.8 6.6Z"
        stroke="#2c7a7b"
        strokeWidth="3.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </Frame>
  );
}

function StopwatchFrame({ bezel, bezelStroke }: { bezel: string; bezelStroke: string }) {
  return (
    <>
      <rect
        x="13"
        y="3"
        width="6"
        height="2.4"
        rx="0.9"
        fill="#cbd5e1"
        stroke="#475569"
        strokeWidth="1.1"
      />
      <path d="M16 5.4v2.6" stroke="#475569" strokeWidth="2.1" strokeLinecap="round" />
      <path d="m23.1 8.5 2-2" stroke="#475569" strokeWidth="2.3" strokeLinecap="round" />
      <circle cx="16" cy="18.2" r="10.2" fill={bezel} stroke={bezelStroke} strokeWidth="1.4" />
      <circle cx="16" cy="18.2" r="7.7" fill="#f8fafc" stroke="#64748b" strokeWidth="1" />
      <path
        d="M16 11.7v1.2M16 23.5v1.2M9.5 18.2h1.2M21.3 18.2h1.2"
        stroke="#64748b"
        strokeWidth="1.1"
        strokeLinecap="round"
      />
    </>
  );
}

export function FiBlitzGame({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <StopwatchFrame bezel="#c53030" bezelStroke="#822727" />
      <path
        d="M17.8 11.4 13 18.6h3.6l-.9 5.9 4.8-7.6h-3.6l.9-5.5Z"
        fill="#ecc94b"
        stroke="#975a16"
        strokeWidth="1.1"
        strokeLinejoin="round"
      />
    </Frame>
  );
}

export function FiLongGame({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <StopwatchFrame bezel="#2b6cb0" bezelStroke="#1e4e8c" />
      <path
        d="M16 13.2v5l3.8 2"
        stroke="#1e4e8c"
        strokeWidth="2.1"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="16" cy="18.2" r="1.6" fill="#d69e2e" stroke="#975a16" strokeWidth="0.9" />
    </Frame>
  );
}

export function FiLevels({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <rect
        x="4.5"
        y="17"
        width="6.5"
        height="10.5"
        rx="1.2"
        fill="#3182ce"
        stroke="#1e4e8c"
        strokeWidth="1.3"
      />
      <rect
        x="12.75"
        y="11.5"
        width="6.5"
        height="16"
        rx="1.2"
        fill="#2f855a"
        stroke="#1e563b"
        strokeWidth="1.3"
      />
      <rect
        x="21"
        y="6"
        width="6.5"
        height="21.5"
        rx="1.2"
        fill="#d69e2e"
        stroke="#975a16"
        strokeWidth="1.3"
      />
    </Frame>
  );
}

export function FiHintBulb({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M5.5 8 7.1 9.5M26.5 8 24.9 9.5M3.8 14.5h2.2M26 14.5h2.2"
        stroke="#d69e2e"
        strokeWidth="1.5"
        strokeLinecap="round"
      />
      <path
        d="M16 4.2a8.2 8.2 0 0 0-5 14.7c.9.8 1.6 1.8 1.8 2.9h6.4c.2-1.1.9-2.1 1.8-2.9A8.2 8.2 0 0 0 16 4.2Z"
        fill="#f6e05e"
        stroke="#b7791f"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <path
        d="M16 12.8v4.8M13.8 14.6h4.4"
        stroke="#b7791f"
        strokeWidth="1.2"
        strokeLinecap="round"
      />
      <rect
        x="12"
        y="22"
        width="8"
        height="2.6"
        rx="0.9"
        fill="#cbd5e1"
        stroke="#475569"
        strokeWidth="1.15"
      />
      <rect
        x="13"
        y="24.8"
        width="6"
        height="2.4"
        rx="0.9"
        fill="#94a3b8"
        stroke="#475569"
        strokeWidth="1.15"
      />
    </Frame>
  );
}

export function FiDatabase({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M6 17v5.2c0 1.8 4.5 3.3 10 3.3s10-1.5 10-3.3V17"
        fill="#3b5bdb"
        stroke="#1e3a8a"
        strokeWidth="1.35"
      />
      <ellipse cx="16" cy="17" rx="10" ry="3.2" fill="#5c7cfa" stroke="#1e3a8a" strokeWidth="1.2" />
      <path
        d="M6 12.2V17c0 1.8 4.5 3.2 10 3.2s10-1.4 10-3.2v-4.8"
        fill="#2c7a7b"
        stroke="#1d4044"
        strokeWidth="1.35"
      />
      <ellipse
        cx="16"
        cy="12.2"
        rx="10"
        ry="3.2"
        fill="#4fd1c5"
        stroke="#1d4044"
        strokeWidth="1.2"
      />
      <path
        d="M6 7.5v4.7c0 1.8 4.5 3.2 10 3.2s10-1.4 10-3.2V7.5"
        fill="#2b6cb0"
        stroke="#1e4e8c"
        strokeWidth="1.35"
      />
      <ellipse cx="16" cy="7.5" rx="10" ry="3.2" fill="#63b3ed" stroke="#1e4e8c" strokeWidth="1.3" />
    </Frame>
  );
}

export function FiOpeningsBook({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M4 8c4-1.5 8-1.5 12 .4 4-1.9 8-1.9 12-.4v15.8c-4-1.4-8-1.4-12 .5-4-1.9-8-1.9-12-.5V8Z"
        fill="#2b6cb0"
        stroke="#1e4e8c"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <path
        d="M6.5 8.3c3.1-.9 6.2-.5 9.5 1v13c-3.1-1.3-6.2-1.6-9.5-.7V8.3Z"
        fill="#fdfbf6"
        stroke="#486581"
        strokeWidth="1.1"
        strokeLinejoin="round"
      />
      <path
        d="M25.5 8.3c-3.1-.9-6.2-.5-9.5 1v13c3.1-1.3 6.2-1.6 9.5-.7V8.3Z"
        fill="#f1f5f9"
        stroke="#486581"
        strokeWidth="1.1"
        strokeLinejoin="round"
      />
      <path
        d="M9.4 12.6c1.6-.3 3-.2 4.4.3M9.4 15.6c1.6-.3 3-.2 4.4.3M18.2 12.9c1.4-.5 2.8-.6 4.4-.3M18.2 15.9c1.4-.5 2.8-.6 4.4-.3"
        stroke="#486b99"
        strokeWidth="1.15"
        strokeLinecap="round"
      />
      <path
        d="M20.3 5.2h2.6v8l-1.3-1.2-1.3 1.2v-8Z"
        fill="#c53030"
        stroke="#822727"
        strokeWidth="1"
        strokeLinejoin="round"
      />
    </Frame>
  );
}

export function FiOpenFolder({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M4 8.2A2.2 2.2 0 0 1 6.2 6h6l2.2 2.6h11.4A2.2 2.2 0 0 1 28 10.8v11.5a2.2 2.2 0 0 1-2.2 2.2H6.2A2.2 2.2 0 0 1 4 22.3V8.2Z"
        fill="#d69e2e"
        stroke="#975a16"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <rect
        x="10"
        y="5"
        width="12"
        height="10"
        rx="1"
        fill="#f8fafc"
        stroke="#64748b"
        strokeWidth="1.1"
      />
      <path d="M12.5 8h7M12.5 10.5h4.5" stroke="#486b99" strokeWidth="1.15" strokeLinecap="round" />
      <path
        d="M5 12.6a1.5 1.5 0 0 1 1.5-1.4h19a1.5 1.5 0 0 1 1.4 1.9l-2 6.8a2.3 2.3 0 0 1-2.2 1.6H8a2.3 2.3 0 0 1-2.2-1.7L5 12.6Z"
        fill="#ecc94b"
        stroke="#975a16"
        strokeWidth="1.35"
        strokeLinejoin="round"
      />
    </Frame>
  );
}

export function FiCube3D({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M16 4.2 26.8 10 16 15.8 5.2 10 16 4.2Z"
        fill="#90cdf4"
        stroke="#1e4e8c"
        strokeWidth="1.35"
        strokeLinejoin="round"
      />
      <path
        d="M5.2 10v10.5L16 26.2V15.8L5.2 10Z"
        fill="#3182ce"
        stroke="#1e4e8c"
        strokeWidth="1.35"
        strokeLinejoin="round"
      />
      <path
        d="M26.8 10v10.5L16 26.2V15.8L26.8 10Z"
        fill="#2b558c"
        stroke="#1e4e8c"
        strokeWidth="1.35"
        strokeLinejoin="round"
      />
    </Frame>
  );
}

export function FiEngineChip({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M9.5 3.5v3.5M16 3.5v3.5M22.5 3.5v3.5M9.5 25v3.5M16 25v3.5M22.5 25v3.5M3.5 9.5H7M3.5 16H7M3.5 22.5H7M25 9.5h3.5M25 16h3.5M25 22.5h3.5"
        stroke="#b7791f"
        strokeWidth="2.1"
        strokeLinecap="round"
      />
      <rect
        x="6.5"
        y="6.5"
        width="19"
        height="19"
        rx="2.4"
        fill="#2b4c73"
        stroke="#162d47"
        strokeWidth="1.4"
      />
      <rect
        x="10.2"
        y="10.2"
        width="11.6"
        height="11.6"
        rx="1.4"
        fill="#3b82c4"
        stroke="#90cdf4"
        strokeWidth="1.1"
      />
      <path
        d="M16 12.6v1.9M16 17.5v1.9M12.6 16h1.9M17.5 16h1.9"
        stroke="#e6f2ff"
        strokeWidth="1.3"
        strokeLinecap="round"
      />
      <circle cx="16" cy="16" r="1.8" fill="#ecc94b" stroke="#975a16" strokeWidth="1" />
    </Frame>
  );
}

export function FiTrophy({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <path
        d="M9 8.8H6.5a3.4 3.4 0 0 0 0 6.8H9M23 8.8h2.5a3.4 3.4 0 0 1 0 6.8H23"
        stroke="#b7791f"
        strokeWidth="2"
        strokeLinecap="round"
      />
      <path
        d="M8.2 5.6h15.6v5.8c0 4.3-3.1 7.6-7.8 7.6s-7.8-3.3-7.8-7.6V5.6Z"
        fill="#ecc94b"
        stroke="#975a16"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <rect
        x="7"
        y="4.4"
        width="18"
        height="2.8"
        rx="1.3"
        fill="#f6e05e"
        stroke="#975a16"
        strokeWidth="1.25"
      />
      <rect
        x="14.5"
        y="19"
        width="3"
        height="4.4"
        fill="#d69e2e"
        stroke="#975a16"
        strokeWidth="1.15"
      />
      <rect
        x="10"
        y="23.4"
        width="12"
        height="3.4"
        rx="1.2"
        fill="#2b558c"
        stroke="#162d47"
        strokeWidth="1.3"
      />
    </Frame>
  );
}

export function FiPlayCircle({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <circle cx="16" cy="16" r="11.2" fill="#2b6cb0" stroke="#1e4e8c" strokeWidth="1.5" />
      <path
        d="M13 10.6 22.4 16 13 21.4V10.6Z"
        fill="#ffffff"
        stroke="#1e4e8c"
        strokeWidth="0.9"
        strokeLinejoin="round"
      />
    </Frame>
  );
}

export function FiKibitzer({ size = 32, ...props }: RibbonIconProps) {
  return (
    <Frame size={size} {...props}>
      <rect
        x="6.2"
        y="5.6"
        width="6.2"
        height="3.8"
        rx="1.5"
        fill="#90cdf4"
        stroke="#1e4e8c"
        strokeWidth="1.15"
      />
      <rect
        x="19.6"
        y="5.6"
        width="6.2"
        height="3.8"
        rx="1.5"
        fill="#90cdf4"
        stroke="#1e4e8c"
        strokeWidth="1.15"
      />
      <rect
        x="4.6"
        y="8.8"
        width="9"
        height="14"
        rx="4.2"
        fill="#2b6cb0"
        stroke="#1e4e8c"
        strokeWidth="1.35"
      />
      <rect
        x="18.4"
        y="8.8"
        width="9"
        height="14"
        rx="4.2"
        fill="#2b6cb0"
        stroke="#1e4e8c"
        strokeWidth="1.35"
      />
      <rect
        x="13.2"
        y="11.2"
        width="5.6"
        height="6"
        rx="1.6"
        fill="#2b4c73"
        stroke="#162d47"
        strokeWidth="1.1"
      />
      <circle cx="9.1" cy="21.4" r="3.5" fill="#4fd1c5" stroke="#1d4044" strokeWidth="1.2" />
      <circle cx="22.9" cy="21.4" r="3.5" fill="#4fd1c5" stroke="#1d4044" strokeWidth="1.2" />
      <circle cx="8" cy="20.3" r="1.1" fill="#f8fafc" opacity="0.9" />
      <circle cx="21.8" cy="20.3" r="1.1" fill="#f8fafc" opacity="0.9" />
      <path
        d="M16 1 16.8 2.9 18.7 3.7 16.8 4.5 16 6.4 15.2 4.5 13.3 3.7 15.2 2.9 16 1Z"
        fill="#ecc94b"
        stroke="#975a16"
        strokeWidth="0.9"
        strokeLinejoin="round"
      />
    </Frame>
  );
}
