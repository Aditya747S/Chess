import { Menu, Stack, Text, UnstyledButton } from "@mantine/core";
import { IconChevronDown, IconClock } from "@tabler/icons-react";
import { useAtom } from "jotai";
import { useTranslation } from "react-i18next";
import { CLOCK_STYLES, clockStyleAtom, type ClockStyle } from "@/state/workbench";
import { ClockFace } from "./ClockFace";

function getPreviewProps(style: ClockStyle) {
  switch (style) {
    case "vertical":
      return {
        whiteTime: 4 * 60 + 54,
        blackTime: 4 * 60 + 39,
        turn: "white" as const,
      };
    case "dual-digital":
      return {
        whiteTime: 3 * 60 + 34,
        blackTime: 2 * 60 + 47,
        whiteMoveTime: 69,
        blackMoveTime: 112,
        turn: "white" as const,
      };
    case "minimal":
      return {
        whiteTime: 5 * 60,
        blackTime: 4 * 60 + 42,
        turn: "white" as const,
      };
    case "digital":
    default:
      return {
        whiteTime: 4 * 60 + 54,
        blackTime: 4 * 60 + 39,
        turn: "white" as const,
      };
  }
}

export function ClockStyleGalleryButton({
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
  const [clockStyle, setClockStyle] = useAtom(clockStyleAtom);
  const { t } = useTranslation();

  return (
    <Menu shadow="md" width={236} position="bottom-start" offset={2}>
      <Menu.Target>
        <button type="button" className={className} title={t("Workbench.SelectClockStyle")}>
          <span className={iconClassName}>
            <IconClock size={26} stroke={1.75} />
          </span>
          <span
            className={labelClassName}
            style={{ display: "inline-flex", alignItems: "center", gap: 2 }}
          >
            {t("Workbench.ClockStyle")} <IconChevronDown size={10} />
          </span>
        </button>
      </Menu.Target>
      <Menu.Dropdown p={6}>
        <Text size="xs" fw={600} c="dimmed" px={4} mb={6}>
          {t("Workbench.SelectClockStyle")}
        </Text>
        <Stack gap={6}>
          {CLOCK_STYLES.map((item) => {
            const selected = clockStyle === item.value;
            const sample = getPreviewProps(item.value);
            return (
              <UnstyledButton
                key={item.value}
                onClick={() => {
                  setClockStyle(item.value);
                  onSelect?.(`Clock style: ${item.label}`);
                }}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  alignItems: "center",
                  gap: 4,
                  width: "100%",
                  padding: "6px 6px 5px",
                  borderRadius: 5,
                  border: selected
                    ? "1px solid var(--ui-accent-border)"
                    : "1px solid var(--ui-border)",
                  background: selected
                    ? "var(--ui-accent-soft)"
                    : "var(--ui-surface-subtle)",
                  color: selected ? "var(--ui-accent-ink)" : "var(--ui-ink)",
                }}
              >
                <div style={{ width: "100%" }}>
                  <ClockFace
                    style={item.value}
                    whiteTime={sample.whiteTime}
                    blackTime={sample.blackTime}
                    whiteMoveTime={sample.whiteMoveTime}
                    blackMoveTime={sample.blackMoveTime}
                    turn={sample.turn}
                    preview
                  />
                </div>
                <Text size="11px" fw={selected ? 700 : 500} lh={1.1}>
                  {item.label}
                </Text>
              </UnstyledButton>
            );
          })}
        </Stack>
      </Menu.Dropdown>
    </Menu>
  );
}
