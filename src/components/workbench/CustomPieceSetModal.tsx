import {
  Alert,
  Button,
  FileInput,
  Group,
  Modal,
  SimpleGrid,
  Stack,
  Text,
  TextInput,
} from "@mantine/core";
import { IconAlertTriangle } from "@tabler/icons-react";
import { useSetAtom } from "jotai";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { customPieceSetsAtom } from "@/state/atoms";
import {
  CUSTOM_PIECE_COLORS,
  CUSTOM_PIECE_ROLES,
  type CustomPieceImages,
  type CustomPieceKey,
  type CustomPieceSet,
  newCustomPieceSetId,
  matchCustomPieceFile,
  missingCustomPieces,
} from "@/utils/customPieceSets";
import PieceComponent from "../common/Piece";

// localStorage is shared with the rest of the app settings, so keep a margin.
const MAX_STORED_CHARS = 3_500_000;

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

export function CustomPieceSetModal({
  opened,
  onClose,
  onSaved,
}: {
  opened: boolean;
  onClose: () => void;
  onSaved?: (id: string) => void;
}) {
  const { t } = useTranslation();
  const setCustomSets = useSetAtom(customPieceSetsAtom);
  const [name, setName] = useState("");
  const [images, setImages] = useState<CustomPieceImages>({});
  const [unmatched, setUnmatched] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!opened) return;
    setName("");
    setImages({});
    setUnmatched([]);
    setError(null);
  }, [opened]);

  const handleFiles = async (files: File[]) => {
    if (files.length === 0) return;
    const entries = await Promise.all(
      files.map(
        async (file) => [matchCustomPieceFile(file.name), await readAsDataUrl(file)] as const,
      ),
    );
    setImages((prev) => {
      const next: CustomPieceImages = { ...prev };
      for (const [key, url] of entries) {
        if (key) next[key] = url;
      }
      return next;
    });
    setUnmatched(entries.flatMap(([key], index) => (key ? [] : [files[index].name])));
  };

  const missing = missingCustomPieces(images);
  const matched = 12 - missing.length;

  const save = () => {
    if (!name.trim() || missing.length > 0) return;
    const set: CustomPieceSet = {
      id: newCustomPieceSetId(),
      name: name.trim(),
      images: images as Record<CustomPieceKey, string>,
      createdAt: Date.now(),
    };
    try {
      setCustomSets((prev) => {
        const next = [...prev, set];
        if (JSON.stringify(next).length > MAX_STORED_CHARS) {
          throw new Error("too-large");
        }
        return next;
      });
    } catch {
      setError(
        t("Workbench.CustomPieceTooLarge", {
          size: `${(JSON.stringify(set).length / 1024 / 1024).toFixed(1)} MB`,
        }),
      );
      return;
    }
    onSaved?.(set.id);
    onClose();
  };

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={t("Workbench.AddPieceDesign")}
      size="lg"
      centered
    >
      <Stack gap="sm">
        <TextInput
          label={t("Workbench.CustomPieceName")}
          placeholder={t("Workbench.CustomPieceNamePlaceholder")}
          value={name}
          onChange={(event) => setName(event.currentTarget.value)}
          maxLength={40}
        />
        <FileInput
          label={t("Workbench.CustomPieceFiles")}
          description={t("Workbench.CustomPieceFilesHint")}
          accept="image/*"
          multiple
          leftSection={<span aria-hidden="true">📂</span>}
          onChange={(files) => void handleFiles(files ?? [])}
        />

        {unmatched.length > 0 && (
          <Alert color="yellow" variant="light" icon={<IconAlertTriangle size="1rem" />}>
            {t("Workbench.CustomPieceUnmatched", { files: unmatched.join(", ") })}
          </Alert>
        )}
        {error && (
          <Alert color="red" variant="light" icon={<IconAlertTriangle size="1rem" />}>
            {error}
          </Alert>
        )}

        <Text size="xs" c="dimmed">
          {t("Workbench.CustomPieceMatched", { count: matched })}
          {missing.length > 0
            ? ` · ${t("Workbench.CustomPieceMissing", { pieces: missing.join(", ") })}`
            : ""}
        </Text>

        <Stack gap={6}>
          {CUSTOM_PIECE_COLORS.map((color) => (
            <SimpleGrid key={color} cols={6} spacing={6}>
              {CUSTOM_PIECE_ROLES.map((role) => {
                const url = images[`${color}-${role}`];
                return (
                  <div
                    key={role}
                    title={`${color} ${role}`}
                    style={{
                      aspectRatio: "1",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "center",
                      borderRadius: 6,
                      border: "1px solid var(--ui-border)",
                      background: "var(--ui-surface-subtle)",
                    }}
                  >
                    {url ? (
                      <div
                        className={`${color} ${role}`}
                        style={{
                          width: "80%",
                          height: "80%",
                          backgroundImage: `url('${url}')`,
                          backgroundSize: "contain",
                          backgroundPosition: "center",
                          backgroundRepeat: "no-repeat",
                        }}
                      />
                    ) : (
                      <PieceComponent piece={{ color, role }} />
                    )}
                  </div>
                );
              })}
            </SimpleGrid>
          ))}
        </Stack>

        <Group justify="flex-end">
          <Button variant="default" onClick={onClose}>
            {t("Common.Cancel")}
          </Button>
          <Button onClick={save} disabled={!name.trim() || missing.length > 0}>
            {t("Common.Save")}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
