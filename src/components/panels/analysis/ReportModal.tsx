import { Button, Checkbox, Group, Modal, NumberInput, Select, Stack } from "@mantine/core";
import { notifications } from "@mantine/notifications";
import { useForm } from "@mantine/form";
import { getDefaultStore, useAtom, useAtomValue, useSetAtom } from "jotai";
import { atomWithStorage } from "jotai/utils";
import { memo, useContext, useEffect, useMemo, useRef } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { commands, type GoMode } from "@/bindings";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { enginesAtom, referenceDbAtom, tabsAtom } from "@/state/atoms";
import { runningReportIdsAtom } from "@/state/report";
import { engineCanPlayVariant } from "@/utils/engineCapabilities";
import type { AnnotatedLine } from "@/utils/annotatedPgn";
import type { LocalEngine } from "@/utils/engines";
import { rulesFromVariant, variantInfo } from "@/utils/variants";

const reportSettingsAtom = atomWithStorage("report-settings", {
  novelty: true,
  reversed: true,
  variations: true,
  goMode: { t: "Time", c: 500 } as Exclude<GoMode, { t: "Infinite" }>,
  engine: "",
});

function ReportModal({
  tab,
  initialFen,
  moves,
  reportingMode,
  closeReportingMode,
  setInProgress,
  onAnalyzed,
}: {
  tab: string;
  initialFen: string;
  moves: string[];
  reportingMode: boolean;
  closeReportingMode: () => void;
  setInProgress: (value: boolean) => void;
  onAnalyzed?: (lines: AnnotatedLine[][]) => void;
}) {
  const { t } = useTranslation();

  const referenceDb = useAtomValue(referenceDbAtom);
  const engines = useAtomValue(enginesAtom);
  const localEngines = useMemo(
    () => (engines ?? []).filter((e): e is LocalEngine => e.type === "local"),
    [engines],
  );
  const store = useContext(TreeStateContext)!;
  const addAnalysis = useStore(store, (s) => s.addAnalysis);
  const variant = useStore(store, (s) => s.headers.variant);

  const [reportSettings, setReportSettings] = useAtom(reportSettingsAtom);
  const setRunningReportIds = useSetAtom(runningReportIdsAtom);
  const reportIdRef = useRef<string | null>(null);

  // Switching tabs also unmounts this panel, so only cancel when the tab was
  // actually released: otherwise a long report would die on every tab switch.
  useEffect(
    () => () => {
      const id = reportIdRef.current;
      if (!id) return;
      if (
        getDefaultStore()
          .get(tabsAtom)
          .some((item) => item.value === tab)
      )
        return;
      void commands.cancelAnalysis(id).catch(() => {});
      getDefaultStore().set(runningReportIdsAtom, (prev) => prev.filter((x) => x !== id));
    },
    [tab],
  );

  const form = useForm({
    initialValues: reportSettings,
    validate: {
      engine: (value) => {
        if (!value) return t("Board.Analysis.EngineRequired");
      },
      novelty: (value) => {
        if (value && !referenceDb) return t("Board.Analysis.RefDBRequired");
      },
    },
  });

  useEffect(() => {
    const engine =
      localEngines.length === 0
        ? ""
        : !reportSettings.engine || !localEngines.some((l) => l.id === reportSettings.engine)
          ? localEngines[0].id
          : reportSettings.engine;

    form.setValues({ ...reportSettings, engine });
  }, [localEngines, reportSettings]);

  async function analyze() {
    setReportSettings(form.values);
    setInProgress(true);
    closeReportingMode();
    const engine = localEngines.find((e) => e.id === form.values.engine);
    if (engine && !(await engineCanPlayVariant(engine, variant ?? "standard", initialFen))) {
      notifications.show({
        title: t("RatedGame.EngineUnsupported.Title"),
        message: `${engine.name} cannot analyze ${variantInfo(variant).label}. Choose an engine with UCI_Variant support.`,
        color: "orange",
      });
      setInProgress(false);
      return;
    }
    const rules = rulesFromVariant(variant);
    const engineSettings = [
      ...(engine?.settings ?? [])
        .filter((s) => s.name.toLowerCase() !== "uci_variant")
        .map((s) => ({
          ...s,
          value: s.value?.toString() ?? "",
        })),
      ...(rules === "chess" ? [] : [{ name: "UCI_Variant", value: rules }]),
    ];

    const reportId = `report_${tab}`;
    reportIdRef.current = reportId;
    setRunningReportIds((prev) => (prev.includes(reportId) ? prev : [...prev, reportId]));
    commands
      .analyzeGame(
        reportId,
        engine?.path ?? "",
        form.values.goMode,
        {
          annotateNovelties: form.values.novelty,
          fen: initialFen,
          referenceDb,
          reversed: form.values.reversed,
          moves,
        },
        engineSettings,
      )
      .then((analysis) => {
        if (analysis.status === "ok") {
          addAnalysis(analysis.data, {
            showVariations: form.values.variations,
          });
          onAnalyzed?.(
            analysis.data.map((item) =>
              item.best.map((line) => ({
                score: line.score.value,
                uciMoves: line.uciMoves,
                sanMoves: line.sanMoves,
              })),
            ),
          );
        }
      })
      .finally(() => {
        reportIdRef.current = null;
        setRunningReportIds((prev) => prev.filter((id) => id !== reportId));
        setInProgress(false);
      });
  }

  return (
    <Modal
      opened={reportingMode}
      onClose={closeReportingMode}
      title={t("Board.Analysis.GenerateReport")}
    >
      <form onSubmit={form.onSubmit(() => analyze())}>
        <Stack>
          <Select
            allowDeselect={false}
            withAsterisk
            label={t("Common.Engine")}
            placeholder={t("Report.PickOne")}
            data={
              localEngines.map((engine) => {
                return {
                  value: engine.id,
                  label: engine.name,
                };
              }) ?? []
            }
            {...form.getInputProps("engine")}
          />
          <Group wrap="nowrap">
            <Select
              allowDeselect={false}
              comboboxProps={{
                position: "bottom",
                middlewares: { flip: false, shift: false },
              }}
              data={[
                { label: t("GoMode.Depth"), value: "Depth" },
                { label: t("Board.Analysis.Time"), value: "Time" },
                { label: t("GoMode.Nodes"), value: "Nodes" },
              ]}
              value={form.values.goMode.t}
              onChange={(v) => {
                if (v === form.values.goMode.t) return;
                switch (v) {
                  case "Depth":
                    form.setFieldValue("goMode", { t: "Depth", c: 20 });
                    break;
                  case "Time":
                    form.setFieldValue("goMode", { t: "Time", c: 500 });
                    break;
                  case "Nodes":
                    form.setFieldValue("goMode", { t: "Nodes", c: 1000000 });
                    break;
                }
              }}
            />
            <NumberInput
              min={1}
              value={form.values.goMode.c as number}
              onChange={(v) =>
                form.setFieldValue("goMode", {
                  ...(form.values.goMode as any),
                  c: (v || 1) as number,
                })
              }
            />
          </Group>

          <Checkbox
            label={t("Board.Analysis.Reversed")}
            description={t("Board.Analysis.Reversed.Desc")}
            {...form.getInputProps("reversed", { type: "checkbox" })}
          />

          <Checkbox
            label={t("Board.Analysis.AnnotateNovelties")}
            description={t("Board.Analysis.AnnotateNovelties.Desc")}
            {...form.getInputProps("novelty", { type: "checkbox" })}
          />

          <Checkbox
            label={t("Board.Analysis.ShowVariations")}
            description={t("Board.Analysis.ShowVariations.Desc")}
            {...form.getInputProps("variations", { type: "checkbox" })}
          />

          <Group justify="right">
            <Button type="submit">{t("Board.Analysis.Analyze")}</Button>
          </Group>
        </Stack>
      </form>
    </Modal>
  );
}

export default memo(ReportModal);
