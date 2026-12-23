import {
  ActionIcon,
  Button,
  ColorSwatch,
  Group,
  Popover,
  Select,
  Stack,
  Text,
  TextInput,
  useComputedColorScheme,
  useMantineColorScheme,
} from "@mantine/core";
import { IconChevronDown, IconDeviceFloppy, IconTrash } from "@tabler/icons-react";
import { useAtom } from "jotai";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { addThemePreset, removeThemePreset } from "@/components/settings/themePresets";
import { customAccentColorAtom, customSurfaceColorAtom, themePresetsAtom } from "@/state/atoms";

export function ThemePresetPickerButton({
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
  const { t } = useTranslation();
  const [presets, setPresets] = useAtom(themePresetsAtom);
  const [accent, setAccent] = useAtom(customAccentColorAtom);
  const [surface, setSurface] = useAtom(customSurfaceColorAtom);
  const { colorScheme, setColorScheme } = useMantineColorScheme();
  const computedScheme = useComputedColorScheme("dark");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [name, setName] = useState("");

  const selected = presets.find((preset) => preset.id === selectedId) ?? null;
  const accentValue = accent ?? (computedScheme === "dark" ? "#4c93e6" : "#2563a8");

  const applyPreset = (id: string | null) => {
    setSelectedId(id);
    const preset = presets.find((p) => p.id === id);
    if (!preset) return;
    setAccent(preset.accent);
    setSurface(preset.surface ?? null);
    setColorScheme(preset.scheme);
    onSelect?.(`Theme preset: ${preset.name}`);
  };

  const savePreset = () => {
    const trimmed = name.trim();
    if (!trimmed) return;
    const id = crypto.randomUUID();
    setPresets((prev) =>
      addThemePreset(
        prev,
        { name: trimmed, accent: accentValue, surface, scheme: colorScheme },
        id,
      ),
    );
    setSelectedId(id);
    setName("");
    onSelect?.(`Saved theme preset: ${trimmed}`);
  };

  return (
    <Popover shadow="md" width={264} position="bottom-start" offset={2}>
      <Popover.Target>
        <button type="button" className={className} title={t("Workbench.Presets")}>
          <span
            className={iconClassName}
            style={{
              position: "relative",
              display: "inline-flex",
              alignItems: "center",
              justifyContent: "center",
              width: 36,
              height: 36,
            }}
            aria-hidden="true"
          >
            <span
              style={{
                position: "absolute",
                width: 20,
                height: 20,
                borderRadius: 4,
                transform: "rotate(-12deg) translate(-4px, 2px)",
                background: selected?.accent ?? "#7c3aed",
                border: "1px solid #ffffff",
                boxShadow: "0 1px 2px rgba(15, 23, 42, 0.3)",
              }}
            />
            <span
              style={{
                position: "absolute",
                width: 20,
                height: 20,
                borderRadius: 4,
                transform: "rotate(10deg) translate(4px, -2px)",
                background: selected?.accent ?? "#0d9488",
                border: "1px solid #ffffff",
                boxShadow: "0 1px 2px rgba(15, 23, 42, 0.3)",
              }}
            />
            <span
              style={{
                position: "relative",
                width: 18,
                height: 18,
                borderRadius: "50%",
                background: accentValue,
                border: "2px solid #ffffff",
                boxShadow: "0 1px 2px rgba(15, 23, 42, 0.35)",
              }}
            />
          </span>
          <span
            className={labelClassName}
            style={{ display: "inline-flex", alignItems: "center", gap: 2 }}
          >
            {t("Workbench.Presets")} <IconChevronDown size={10} />
          </span>
        </button>
      </Popover.Target>
      <Popover.Dropdown p="xs">
        <Stack gap={8}>
          <Group justify="space-between" align="center">
            <Text size="xs" fw={600} c="dimmed">
              {t("Workbench.Presets")}
            </Text>
            {selected && (
              <ActionIcon
                size="sm"
                color="red"
                variant="subtle"
                title={t("Workbench.DeletePreset")}
                onClick={() => {
                  setPresets((prev) => removeThemePreset(prev, selected.id));
                  setSelectedId(null);
                  onSelect?.(`Deleted theme preset: ${selected.name}`);
                }}
              >
                <IconTrash size={13} />
              </ActionIcon>
            )}
          </Group>
          <Select
            size="xs"
            placeholder={t("Workbench.SelectPreset")}
            data={presets.map((preset) => ({ value: preset.id, label: preset.name }))}
            value={selectedId}
            onChange={applyPreset}
            allowDeselect={false}
            nothingFoundMessage={t("Workbench.NoPresets")}
            leftSection={selected ? <ColorSwatch color={selected.accent} size={14} /> : undefined}
          />
          <Group gap={6} wrap="nowrap" align="flex-end">
            <TextInput
              size="xs"
              placeholder={t("Workbench.PresetName")}
              value={name}
              onChange={(e) => setName(e.currentTarget.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") savePreset();
              }}
              style={{ flex: 1 }}
            />
            <Button
              size="compact-xs"
              onClick={savePreset}
              disabled={!name.trim()}
              leftSection={<IconDeviceFloppy size={12} />}
            >
              {t("Common.Save")}
            </Button>
          </Group>
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
}
