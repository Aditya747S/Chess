import { Alert, Button, Group, Modal, NumberInput, Select, Stack, TextInput } from "@mantine/core";
import { notifications } from "@mantine/notifications";
import { useAtom } from "jotai";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import useSWRImmutable from "swr/immutable";
import { commands } from "@/bindings";
import { enginesAtom, funEnginesSeededAtom, standardFunEnginesSeededAtom } from "@/state/atoms";
import type { LocalEngine } from "@/utils/engines";
import {
  createFunEngines,
  findStandardEngine,
  findVariantEngine,
  planFunEngines,
} from "@/utils/funEngines";
import { unwrap } from "@/utils/unwrap";

export default function AddFunEngine({
  opened,
  setOpened,
}: {
  opened: boolean;
  setOpened: (opened: boolean) => void;
}) {
  const { t } = useTranslation();
  const [engines, setEngines] = useAtom(enginesAtom);
  const [, setFunEnginesSeeded] = useAtom(funEnginesSeededAtom);
  const [, setStandardFunEnginesSeeded] = useAtom(standardFunEnginesSeededAtom);
  const enginesList = useMemo(() => engines ?? [], [engines]);
  const localEngines = useMemo(
    () => enginesList.filter((engine): engine is LocalEngine => engine.type === "local"),
    [enginesList],
  );

  // Fairy-Stockfish first (it also plays variants), then the bundled Stockfish.
  const defaultEngine = findVariantEngine(enginesList) ?? findStandardEngine(enginesList);
  const [baseId, setBaseId] = useState<string | null>(null);
  const base = localEngines.find((engine) => engine.id === baseId) ?? defaultEngine;

  const [name, setName] = useState("");
  const [rating, setRating] = useState<number | string>("");

  const { data: config } = useSWRImmutable(
    base ? ["engine-config", base.path] : null,
    async ([, path]) => unwrap(await commands.getEngineConfig(path as string)),
  );
  const eloOption = config?.options.find(
    (option) => option.type === "spin" && option.value.name === "UCI_Elo",
  );
  const minElo =
    eloOption?.type === "spin" && eloOption.value.min !== null
      ? Number(eloOption.value.min)
      : undefined;
  const maxElo =
    eloOption?.type === "spin" && eloOption.value.max !== null
      ? Number(eloOption.value.max)
      : undefined;

  useEffect(() => {
    if (!opened) return;
    setBaseId(null);
    setName("");
    setRating("");
  }, [opened]);

  // The engine decides how weak it can honestly get: never allow less than its UCI_Elo minimum.
  useEffect(() => {
    if (rating === "" || minElo === undefined) return;
    const clamped = Math.min(Math.max(Number(rating), minElo), maxElo ?? Number(rating));
    if (clamped !== Number(rating)) setRating(clamped);
  }, [minElo, maxElo, rating]);

  const canSubmit = Boolean(base) && name.trim() !== "" && rating !== "" && minElo !== undefined;

  const restoreDefaults = () => {
    const { created, seeds } = planFunEngines(enginesList, { variant: false, standard: false });
    setFunEnginesSeeded(seeds.variant);
    setStandardFunEnginesSeeded(seeds.standard);
    if (created.length === 0) {
      notifications.show({ message: t("Engines.Fun.NoneToAdd") });
      return;
    }
    setEngines(async (prev) => [...(await prev), ...created]);
    notifications.show({ message: t("Engines.Fun.Added") });
  };

  const submit = () => {
    if (!base || !canSubmit) return;
    const [created] = createFunEngines(base, enginesList, [
      { name: name.trim(), elo: Number(rating) },
    ]);
    setEngines(async (prev) => [...(await prev), created]);
    notifications.show({ message: t("Engines.Fun.Added") });
    setOpened(false);
  };

  return (
    <Modal
      opened={opened}
      onClose={() => setOpened(false)}
      title={t("Engines.Fun.Title")}
      size="lg"
    >
      <Stack>
        {localEngines.length === 0 ? (
          <Alert color="red">{t("Engines.Fun.NoEngines")}</Alert>
        ) : (
          <>
            <Select
              label={t("Engines.Fun.Binary")}
              allowDeselect={false}
              data={localEngines.map((engine) => ({
                value: engine.id,
                label: engine.version ? `${engine.name} ${engine.version}` : engine.name,
              }))}
              value={base?.id ?? null}
              onChange={setBaseId}
            />
            <TextInput
              label={t("Engines.Add.Name")}
              placeholder={t("Engines.Add.Name.Autodetect")}
              value={name}
              onChange={(event) => setName(event.currentTarget.value)}
            />
            <NumberInput
              label={t("Engines.Fun.Rating")}
              value={rating}
              min={minElo}
              max={maxElo}
              clampBehavior="strict"
              disabled={minElo === undefined}
              onChange={setRating}
              description={
                minElo !== undefined && maxElo !== undefined
                  ? t("Engines.Fun.Rating.Range", { min: minElo, max: maxElo })
                  : t("Engines.Fun.NoElo")
              }
            />
            <Group justify="space-between">
              <Button variant="default" onClick={restoreDefaults}>
                {t("Engines.Fun.RestoreDefaults")}
              </Button>
              <Button onClick={submit} disabled={!canSubmit}>
                {t("Common.Add")}
              </Button>
            </Group>
          </>
        )}
      </Stack>
    </Modal>
  );
}
