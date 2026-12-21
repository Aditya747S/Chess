import { Button, Checkbox, Group, Modal, MultiSelect, Stack, Text } from "@mantine/core";
import { DateInput } from "@mantine/dates";
import dayjs from "dayjs";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  DOWNLOAD_SPEEDS,
  type DownloadOptions,
  type DownloadSpeed,
  isDownloadOptionsValid,
} from "@/utils/downloadOptions";
import { VARIANTS, type VariantKey } from "@/utils/variants";

const ALL_VARIANTS = VARIANTS.map((variant) => variant.key);

function speedLabel(speed: DownloadSpeed): string {
  return `TimeControl.${speed[0].toUpperCase()}${speed.slice(1)}`;
}

export function DownloadGamesModal({
  opened,
  onClose,
  onDownload,
  initialSince,
}: {
  opened: boolean;
  onClose: () => void;
  onDownload: (options: DownloadOptions) => void;
  initialSince: number | null;
}) {
  const { t } = useTranslation();
  const [variants, setVariants] = useState<VariantKey[]>(ALL_VARIANTS);
  const [speeds, setSpeeds] = useState<DownloadSpeed[]>(DOWNLOAD_SPEEDS);
  const [rated, setRated] = useState(true);
  const [casual, setCasual] = useState(true);
  const [since, setSince] = useState<string | null>(null);
  const [until, setUntil] = useState<string | null>(null);

  // Default the start date to the newest game in the database, but let the
  // user clear or change it.
  useEffect(() => {
    if (!opened) return;
    setSince(initialSince === null ? null : dayjs(initialSince).format("YYYY-MM-DD"));
    // A previous upper bound must not hide the games downloaded now.
    setUntil(null);
  }, [opened, initialSince]);

  const options = useMemo<DownloadOptions>(
    () => ({
      variants,
      speeds,
      rated,
      casual,
      since: since === null ? null : dayjs(since).valueOf(),
      until: until === null ? null : dayjs(until).valueOf(),
    }),
    [variants, speeds, rated, casual, since, until],
  );
  const valid = isDownloadOptionsValid(options);

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      title={t("Home.Accounts.DownloadGames")}
      size="md"
      centered
    >
      <Stack gap="sm">
        <MultiSelect
          label={t("Board.Variant")}
          data={VARIANTS.map((variant) => ({
            value: variant.key,
            label: variant.label,
          }))}
          value={variants}
          onChange={(values) => setVariants(values as VariantKey[])}
          hidePickedOptions
        />
        <MultiSelect
          label={t("Board.Database.TimeControl")}
          data={DOWNLOAD_SPEEDS.map((speed) => ({
            value: speed,
            label: t(speedLabel(speed)),
          }))}
          value={speeds}
          onChange={(values) => setSpeeds(values as DownloadSpeed[])}
          hidePickedOptions
        />
        <Text size="xs" c="dimmed">
          {t("Home.Accounts.TimeControlHint")}
        </Text>
        <Group gap="lg">
          <Checkbox
            label={t("Home.Accounts.Rated")}
            checked={rated}
            onChange={(event) => setRated(event.currentTarget.checked)}
          />
          <Checkbox
            label={t("Home.Accounts.Casual")}
            checked={casual}
            onChange={(event) => setCasual(event.currentTarget.checked)}
          />
        </Group>
        <Group grow align="flex-start">
          <DateInput
            label={t("Common.From")}
            value={since}
            onChange={setSince}
            valueFormat="YYYY-MM-DD"
            clearable
          />
          <DateInput
            label={t("Common.To")}
            value={until}
            onChange={setUntil}
            valueFormat="YYYY-MM-DD"
            clearable
          />
        </Group>
        <Group justify="flex-end" gap="xs" mt="xs">
          <Button variant="default" onClick={onClose}>
            {t("Common.Cancel")}
          </Button>
          <Button
            disabled={!valid}
            onClick={() => {
              onDownload(options);
              onClose();
            }}
          >
            {t("Common.Download")}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
