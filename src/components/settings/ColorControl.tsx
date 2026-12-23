import {
  ActionIcon,
  Button,
  CheckIcon,
  ColorInput,
  ColorSwatch,
  Divider,
  Group,
  Input,
  isLightColor,
  SegmentedControl,
  Stack,
  Text,
  TextInput,
  useComputedColorScheme,
  useMantineColorScheme,
  useMantineTheme,
} from "@mantine/core";
import { IconCheck, IconDeviceFloppy, IconPencil, IconTrash, IconX } from "@tabler/icons-react";
import { useAtom } from "jotai";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  customAccentColorAtom,
  customSurfaceColorAtom,
  primaryColorAtom,
  themePresetsAtom,
} from "@/state/atoms";
import {
  addThemePreset,
  removeThemePreset,
  renameThemePreset,
  type ThemePreset,
} from "./themePresets";

const HEX_REGEX = /^#[0-9a-fA-F]{6}$/;

const ACCENT_SWATCHES = [
  "#2563a8",
  "#4f46e5",
  "#7c3aed",
  "#0d9488",
  "#16a34a",
  "#d97706",
  "#e11d48",
  "#dc2626",
  "#0284c7",
  "#475569",
];

const SURFACE_SWATCHES = [
  "#eaf1fa",
  "#e8eef7",
  "#eef1ec",
  "#f7f0e8",
  "#f3eef7",
  "#e9f4f2",
  "#1b2432",
  "#231f2e",
  "#1f2a24",
  "#2b2420",
  "#2a2333",
  "#182a2e",
];

export default function ColorControl() {
  const { t } = useTranslation();
  const [primaryColor, setPrimaryColor] = useAtom(primaryColorAtom);
  const [accent, setAccent] = useAtom(customAccentColorAtom);
  const [surface, setSurface] = useAtom(customSurfaceColorAtom);
  const [presets, setPresets] = useAtom(themePresetsAtom);
  const { colorScheme, setColorScheme } = useMantineColorScheme();
  const computedScheme = useComputedColorScheme("dark");
  const theme = useMantineTheme();

  const [name, setName] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState("");

  const accentValue = accent ?? (computedScheme === "dark" ? "#4c93e6" : "#2563a8");
  const surfaceValue = surface ?? (computedScheme === "dark" ? "#111111" : "#eef3fa");

  const savePreset = () => {
    const trimmed = name.trim();
    if (!trimmed) return;
    setPresets((prev) =>
      addThemePreset(prev, { name: trimmed, accent: accentValue, surface, scheme: colorScheme }),
    );
    setName("");
  };

  const applyPreset = (preset: ThemePreset) => {
    setAccent(preset.accent);
    setSurface(preset.surface ?? null);
    setColorScheme(preset.scheme);
  };

  const startRename = (preset: ThemePreset) => {
    setEditingId(preset.id);
    setEditingName(preset.name);
  };

  const commitRename = () => {
    const trimmed = editingName.trim();
    if (editingId && trimmed) {
      setPresets((prev) => renameThemePreset(prev, editingId, trimmed));
    }
    setEditingId(null);
  };

  const colors = Object.keys(theme.colors).map((color) => (
    <ColorSwatch
      color={computedScheme === "dark" ? theme.colors[color][7] : theme.colors[color][5]}
      component="button"
      key={color}
      onClick={() => setPrimaryColor(color)}
      radius="sm"
      style={{
        cursor: "pointer",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        color:
          computedScheme === "dark"
            ? theme.colors[color][2]
            : isLightColor(theme.colors[color][5])
              ? theme.black
              : theme.white,
        flex: "1 0 calc(15% - 4px)",
      }}
    >
      {primaryColor === color && <CheckIcon width={12} height={12} />}
    </ColorSwatch>
  ));

  return (
    <Stack gap="sm">
      <Input.Wrapper labelElement="div">
        <Group gap={2}>{colors}</Group>
      </Input.Wrapper>

      <Divider />

      <Group align="flex-end" gap="xs" wrap="nowrap">
        <ColorInput
          size="xs"
          format="hex"
          label={t("Settings.Appearance.AccentColor")}
          value={accentValue}
          onChange={(value) => {
            if (HEX_REGEX.test(value)) setAccent(value.toLowerCase());
          }}
          swatches={ACCENT_SWATCHES}
          style={{ flex: 1 }}
        />
        {accent && (
          <ActionIcon
            size="sm"
            variant="subtle"
            title={t("Common.Reset")}
            onClick={() => setAccent(null)}
          >
            <IconX size={14} />
          </ActionIcon>
        )}
      </Group>

      <Group align="flex-end" gap="xs" wrap="nowrap">
        <ColorInput
          size="xs"
          format="hex"
          label={t("Settings.Appearance.SurfaceColor")}
          value={surfaceValue}
          onChange={(value) => {
            if (HEX_REGEX.test(value)) setSurface(value.toLowerCase());
          }}
          swatches={SURFACE_SWATCHES}
          style={{ flex: 1 }}
        />
        {surface && (
          <ActionIcon
            size="sm"
            variant="subtle"
            title={t("Common.Reset")}
            onClick={() => setSurface(null)}
          >
            <IconX size={14} />
          </ActionIcon>
        )}
      </Group>

      <SegmentedControl
        size="xs"
        fullWidth
        value={colorScheme}
        onChange={(value) => setColorScheme(value as ThemePreset["scheme"])}
        data={[
          { value: "auto", label: t("Settings.Appearance.Theme.Auto") },
          { value: "light", label: t("Common.Light") },
          { value: "dark", label: t("Common.Dark") },
        ]}
      />

      <Group align="flex-end" gap="xs" wrap="nowrap">
        <TextInput
          size="xs"
          label={t("Settings.Appearance.PresetName")}
          placeholder={t("Settings.Appearance.PresetNamePlaceholder")}
          value={name}
          onChange={(e) => setName(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") savePreset();
          }}
          style={{ flex: 1 }}
        />
        <Button
          size="xs"
          onClick={savePreset}
          disabled={!name.trim()}
          leftSection={<IconDeviceFloppy size={14} />}
        >
          {t("Common.Save")}
        </Button>
      </Group>

      {presets.length === 0 ? (
        <Text size="xs" c="dimmed">
          {t("Settings.Appearance.NoPresets")}
        </Text>
      ) : (
        <Stack gap={4}>
          {presets.map((preset) => (
            <Group key={preset.id} gap="xs" wrap="nowrap">
              {editingId === preset.id ? (
                <>
                  <TextInput
                    size="xs"
                    autoFocus
                    value={editingName}
                    onChange={(e) => setEditingName(e.currentTarget.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") commitRename();
                      if (e.key === "Escape") setEditingId(null);
                    }}
                    style={{ flex: 1 }}
                  />
                  <ActionIcon size="sm" title={t("Common.Save")} onClick={commitRename}>
                    <IconCheck size={14} />
                  </ActionIcon>
                  <ActionIcon
                    size="sm"
                    title={t("Common.Cancel")}
                    onClick={() => setEditingId(null)}
                  >
                    <IconX size={14} />
                  </ActionIcon>
                </>
              ) : (
                <>
                  <ColorSwatch color={preset.accent} size={18} />
                  <Text size="xs" truncate style={{ flex: 1 }}>
                    {preset.name}
                  </Text>
                  <ActionIcon
                    size="sm"
                    title={t("Settings.Appearance.ApplyPreset")}
                    onClick={() => applyPreset(preset)}
                  >
                    <IconCheck size={14} />
                  </ActionIcon>
                  <ActionIcon
                    size="sm"
                    title={t("Settings.Appearance.RenamePreset")}
                    onClick={() => startRename(preset)}
                  >
                    <IconPencil size={14} />
                  </ActionIcon>
                  <ActionIcon
                    size="sm"
                    color="red"
                    title={t("Common.Delete")}
                    onClick={() => setPresets((prev) => removeThemePreset(prev, preset.id))}
                  >
                    <IconTrash size={14} />
                  </ActionIcon>
                </>
              )}
            </Group>
          ))}
        </Stack>
      )}
    </Stack>
  );
}
