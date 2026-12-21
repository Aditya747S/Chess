import { Menu, Stack, Text, UnstyledButton } from "@mantine/core";
import { IconChevronDown } from "@tabler/icons-react";
import { useAtom } from "jotai";
import { useTranslation } from "react-i18next";
import { showCoordinatesAtom } from "@/state/atoms";

type CoordMode = "no" | "edge" | "all";

function CoordMiniBoard({ mode, size = 32 }: { mode: CoordMode; size?: number }) {
  const half = size / 2;
  const light = "#eef1f5";
  const dark = "#6b82ad";
  const fontSize = Math.max(7, Math.round(size * 0.24));

  return (
    <svg
      width={size}
      height={size}
      viewBox={`0 0 ${size} ${size}`}
      aria-hidden="true"
      style={{
        display: "block",
        borderRadius: 3,
        border: "1px solid rgba(53, 71, 92, 0.55)",
        flex: "none",
      }}
    >
      {/* Top-left a2 (light) */}
      <rect x={0} y={0} width={half} height={half} fill={light} />
      {/* Top-right b2 (dark) */}
      <rect x={half} y={0} width={half} height={half} fill={dark} />
      {/* Bottom-left a1 (dark) */}
      <rect x={0} y={half} width={half} height={half} fill={dark} />
      {/* Bottom-right b1 (light) */}
      <rect x={half} y={half} width={half} height={half} fill={light} />

      {mode === "edge" && (
        <>
          <text
            x={2}
            y={fontSize + 0.5}
            fontSize={fontSize}
            fontWeight={700}
            fill="#4b6290"
            fontFamily="system-ui, sans-serif"
          >
            2
          </text>
          <text
            x={2}
            y={half + fontSize + 0.5}
            fontSize={fontSize}
            fontWeight={700}
            fill="#f1f5fb"
            fontFamily="system-ui, sans-serif"
          >
            1
          </text>
          <text
            x={half - 2}
            y={size - 2}
            fontSize={fontSize}
            fontWeight={700}
            fill="#f1f5fb"
            textAnchor="end"
            fontFamily="system-ui, sans-serif"
          >
            a
          </text>
          <text
            x={size - 2}
            y={size - 2}
            fontSize={fontSize}
            fontWeight={700}
            fill="#4b6290"
            textAnchor="end"
            fontFamily="system-ui, sans-serif"
          >
            b
          </text>
        </>
      )}

      {mode === "all" && (
        <>
          <text
            x={1.8}
            y={fontSize + 0.2}
            fontSize={fontSize * 0.85}
            fontWeight={700}
            fill="#4b6290"
            fontFamily="system-ui, sans-serif"
          >
            a2
          </text>
          <text
            x={half + 1.8}
            y={fontSize + 0.2}
            fontSize={fontSize * 0.85}
            fontWeight={700}
            fill="#f1f5fb"
            fontFamily="system-ui, sans-serif"
          >
            b2
          </text>
          <text
            x={1.8}
            y={half + fontSize + 0.2}
            fontSize={fontSize * 0.85}
            fontWeight={700}
            fill="#f1f5fb"
            fontFamily="system-ui, sans-serif"
          >
            a1
          </text>
          <text
            x={half + 1.8}
            y={half + fontSize + 0.2}
            fontSize={fontSize * 0.85}
            fontWeight={700}
            fill="#4b6290"
            fontFamily="system-ui, sans-serif"
          >
            b1
          </text>
        </>
      )}
    </svg>
  );
}

export function CoordinatesMenuButton({
  className,
  iconClassName,
  labelClassName,
  onSelect,
}: {
  className: string;
  iconClassName: string;
  labelClassName: string;
  onSelect?: (message: string) => void;
}) {
  const [showCoords, setShowCoords] = useAtom(showCoordinatesAtom);
  const { t } = useTranslation();

  const coordOptions: { value: CoordMode; label: string; description: string }[] = [
    {
      value: "no",
      label: t("Workbench.Coordinates.Off"),
      description: t("Workbench.Coordinates.Off.Desc"),
    },
    {
      value: "edge",
      label: t("Workbench.Coordinates.Edge"),
      description: t("Workbench.Coordinates.Edge.Desc"),
    },
    {
      value: "all",
      label: t("Workbench.Coordinates.AllSquares"),
      description: t("Workbench.Coordinates.AllSquares.Desc"),
    },
  ];

  return (
    <Menu shadow="md" width={230} position="bottom-start" offset={2}>
      <Menu.Target>
        <button type="button" className={className} title={t("Workbench.BoardCoordinates")}>
          <span
            className={iconClassName}
            style={{
              display: "inline-flex",
              alignItems: "center",
              justifyContent: "center",
              width: 36,
              height: 36,
            }}
            aria-hidden="true"
          >
            <CoordMiniBoard mode={showCoords} size={32} />
          </span>
          <span
            className={labelClassName}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 2,
              whiteSpace: "nowrap",
            }}
          >
            {t("Workbench.Coordinates")} <IconChevronDown size={10} style={{ flexShrink: 0 }} />
          </span>
        </button>
      </Menu.Target>
      <Menu.Dropdown p={6}>
        <Text size="xs" fw={600} c="dimmed" px={4} mb={6}>
          {t("Workbench.BoardCoordinates")}
        </Text>
        <Stack gap={4}>
          {coordOptions.map((opt) => {
            const selected = showCoords === opt.value;
            return (
              <UnstyledButton
                key={opt.value}
                onClick={() => {
                  setShowCoords(opt.value);
                  onSelect?.(`Coordinates: ${opt.label}`);
                }}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 10,
                  width: "100%",
                  padding: "6px 8px",
                  borderRadius: 6,
                  border: selected
                    ? "1px solid var(--ui-accent-border)"
                    : "1px solid var(--ui-border)",
                  background: selected
                    ? "var(--ui-accent-soft)"
                    : "var(--ui-surface-subtle)",
                  color: selected ? "var(--ui-accent-ink)" : "var(--ui-ink)",
                }}
              >
                <CoordMiniBoard mode={opt.value} size={34} />
                <div style={{ minWidth: 0, textAlign: "left" }}>
                  <Text size="xs" fw={selected ? 700 : 600} lh={1.2}>
                    {opt.label}
                  </Text>
                  <Text size="11px" c="dimmed" lh={1.2}>
                    {opt.description}
                  </Text>
                </div>
              </UnstyledButton>
            );
          })}
        </Stack>
      </Menu.Dropdown>
    </Menu>
  );
}
