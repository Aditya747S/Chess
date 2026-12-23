import {
  ActionIcon,
  Button,
  Group,
  ScrollArea,
  Stack,
  Table,
  Text,
  TextInput,
  Tooltip,
} from "@mantine/core";
import { notifications } from "@mantine/notifications";
import { IconExternalLink, IconFolder, IconRefresh, IconSearch } from "@tabler/icons-react";
import { resolve } from "@tauri-apps/api/path";
import { exists, readDir, readTextFile, stat } from "@tauri-apps/plugin-fs";
import { openPath } from "@tauri-apps/plugin-opener";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands } from "@/bindings";
import { useProgress } from "@/hooks/useProgress";
import { formatBytes, formatNumber } from "@/utils/format";
import {
  GM_LIST_FILE,
  GM_LIST_URL,
  GM_SUBDIR,
  type GmEntry,
  RESOURCE_DOWNLOADS_URL,
  TRAINING_RESOURCE_EXTENSIONS,
  getTrainingResourcesDir,
  gmArchiveUrl,
  gmXgmFileName,
  isGmInstalled,
  parseGmList,
} from "@/utils/trainingResources";
import { unwrap } from "@/utils/unwrap";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const LIST_PROGRESS_ID = "gm_list";

export default function TrainingResources() {
  const { t } = useTranslation();
  const [entries, setEntries] = useState<GmEntry[]>([]);
  const [installedSizes, setInstalledSizes] = useState<Record<string, number>>({});
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [activeId, setActiveId] = useState<string | null>(null);
  const { progress } = useProgress(activeId ?? "gm_idle");

  const refreshInstalled = useCallback(
    async (list: GmEntry[]) => {
      if (!IS_TAURI) return;
      try {
        const dir = await getTrainingResourcesDir(GM_SUBDIR);
        const files = new Map<string, string>();
        for (const entry of await readDir(dir)) {
          if (entry.isFile) files.set(entry.name.toLowerCase(), entry.name);
        }

        const sizes: Record<string, number> = {};
        for (const entry of list) {
          const file = gmXgmFileName(entry.gm);
          const actualName = files.get(file.toLowerCase());
          if (!actualName) continue;
          const info = await stat(await resolve(dir, actualName));
          sizes[entry.gm] = info.size;
        }
        setInstalledSizes(sizes);
      } catch (err) {
        notifications.show({ title: t("Common.Error"), message: String(err), color: "red" });
      }
    },
    [t],
  );

  const loadList = useCallback(async () => {
    setLoading(true);
    try {
      const dir = await getTrainingResourcesDir(GM_SUBDIR);
      const listPath = await resolve(dir, GM_LIST_FILE);
      let downloadError: unknown = null;
      try {
        unwrap(
          await commands.downloadFile(LIST_PROGRESS_ID, GM_LIST_URL, listPath, null, null, null),
        );
      } catch (err) {
        downloadError = err;
        if (!(await exists(listPath))) throw err;
      } finally {
        void commands.clearProgress(LIST_PROGRESS_ID).catch(() => {});
      }

      const list = parseGmList(await readTextFile(listPath));
      if (list.length === 0) throw new Error("The resource list is empty.");
      setEntries(list);
      await refreshInstalled(list);
      if (downloadError) {
        notifications.show({
          title: t("Common.Error"),
          message: String(downloadError),
          color: "yellow",
        });
      }
    } catch (err) {
      notifications.show({ title: t("Common.Error"), message: String(err), color: "red" });
    } finally {
      setLoading(false);
    }
  }, [refreshInstalled, t]);

  useEffect(() => {
    void loadList();
  }, [loadList]);

  const downloadGm = useCallback(
    async (entry: GmEntry) => {
      const id = `gm_${entry.gm}`;
      setActiveId(id);
      try {
        const dir = await getTrainingResourcesDir(GM_SUBDIR);
        unwrap(await commands.downloadFile(id, gmArchiveUrl(entry.gm), dir, null, null, null));
        setInstalledSizes((prev) => ({ ...prev, [entry.gm]: entry.fileSize }));
      } catch (err) {
        notifications.show({ title: t("Common.Error"), message: String(err), color: "red" });
      } finally {
        setActiveId(null);
        void commands.clearProgress(id).catch(() => {});
      }
    },
    [t],
  );

  const openFolder = useCallback(async () => {
    try {
      await openPath(await getTrainingResourcesDir(GM_SUBDIR));
    } catch (err) {
      notifications.show({ title: t("Common.Error"), message: String(err), color: "red" });
    }
  }, [t]);

  const filtered = useMemo(() => {
    const search = query.trim().toLowerCase();
    if (!search) return entries;
    return entries.filter(
      (entry) =>
        entry.name.toLowerCase().includes(search) || entry.gm.toLowerCase().includes(search),
    );
  }, [entries, query]);

  return (
    <Stack gap="sm" w={420} maw="100%">
      <Group justify="space-between" wrap="nowrap">
        <TextInput
          size="xs"
          placeholder={t("Common.Search")}
          leftSection={<IconSearch size="0.9rem" />}
          value={query}
          onChange={(event) => setQuery(event.currentTarget.value)}
        />
        <Group gap="xs" wrap="nowrap">
          <Tooltip label={t("Settings.TrainingResources.Refresh")}>
            <ActionIcon variant="default" loading={loading} onClick={() => void loadList()}>
              <IconRefresh size="1rem" />
            </ActionIcon>
          </Tooltip>
          <Tooltip label={t("Common.OpenFolder")}>
            <ActionIcon variant="default" onClick={() => void openFolder()}>
              <IconFolder size="1rem" />
            </ActionIcon>
          </Tooltip>
        </Group>
      </Group>

      <ScrollArea h={280}>
        <Table stickyHeader highlightOnHover>
          <Table.Thead>
            <Table.Tr>
              <Table.Th>{t("Common.Name")}</Table.Th>
              <Table.Th>{t("Common.Games")}</Table.Th>
              <Table.Th>{t("Common.Size")}</Table.Th>
              <Table.Th />
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {filtered.map((entry) => {
              const installed = isGmInstalled(entry.fileSize, installedSizes[entry.gm]);
              const downloading = activeId === `gm_${entry.gm}`;
              return (
                <Table.Tr key={entry.gm}>
                  <Table.Td>
                    <Text size="xs" fw={500}>
                      {entry.name}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    <Text size="xs">{formatNumber(entry.games)}</Text>
                  </Table.Td>
                  <Table.Td>
                    <Text size="xs">{formatBytes(entry.fileSize)}</Text>
                  </Table.Td>
                  <Table.Td>
                    <Button
                      size="compact-xs"
                      variant={installed ? "light" : "filled"}
                      disabled={installed || downloading || activeId !== null}
                      onClick={() => void downloadGm(entry)}
                    >
                      {downloading
                        ? `${t("Common.Downloading")} ${Math.round(progress)}%`
                        : installed
                          ? t("Common.Installed")
                          : t("Common.Download")}
                    </Button>
                  </Table.Td>
                </Table.Tr>
              );
            })}
          </Table.Tbody>
        </Table>
        {filtered.length === 0 && (
          <Text size="xs" c="dimmed" ta="center" py="md">
            {loading ? t("Common.Loading") : t("Common.NoResults")}
          </Text>
        )}
      </ScrollArea>

      <Group justify="space-between" wrap="nowrap">
        <Text size="xs" c="dimmed">
          {t("Settings.TrainingResources.OriginalFormat", {
            formats: TRAINING_RESOURCE_EXTENSIONS.map((extension) =>
              extension.slice(1).toUpperCase(),
            ).join(" · "),
          })}
        </Text>
        <Button
          component="a"
          href={RESOURCE_DOWNLOADS_URL}
          target="_blank"
          rel="noreferrer"
          size="compact-xs"
          variant="light"
          rightSection={<IconExternalLink size="0.9rem" />}
        >
          {t("Settings.TrainingResources.MoreResources")}
        </Button>
      </Group>
    </Stack>
  );
}
