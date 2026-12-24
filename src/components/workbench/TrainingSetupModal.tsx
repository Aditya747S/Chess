import { Modal, Select, Text } from "@mantine/core";
import {
  IconAlertTriangle,
  IconCheck,
  IconChevronRight,
  IconLock,
  IconMountain,
  IconPlayerPlay,
  IconSwords,
  IconTrain,
  IconTrophy,
  IconWashMachine,
  IconWorld,
} from "@tabler/icons-react";
import { useNavigate } from "@tanstack/react-router";
import { resolve } from "@tauri-apps/api/path";
import { exists, readDir, readTextFile } from "@tauri-apps/plugin-fs";
import { useAtom, useAtomValue, useSetAtom, useStore } from "jotai";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { activeTabAtom, tabsAtom } from "@/state/atoms";
import { campaignProgressAtom, washQueueAtom } from "@/state/campaigns";
import { pathTo2000ProgressAtom, pathTo2000SelectedLevelAtom } from "@/state/pathTo2000";
import {
  campaignTabConfigAtom,
  gmTabConfigAtom,
  pathTabConfigAtom,
  writeTrainingTabConfig,
  type CampaignTabConfig,
  type GmTabConfig,
  type PathTabConfig,
} from "@/state/trainingTabs";
import {
  CAMPAIGN_TITLES,
  campaignCompletion,
  campaignList,
  findCampaignNode,
  isCampaignComplete,
  isNodeComplete,
  isNodeUnlocked,
  loadCampaigns,
  nextCampaignNode,
  WASH_CYCLES_REQUIRED,
  type CampaignId,
  type CampaignSet,
} from "@/utils/campaigns";
import {
  filterGamesBySide,
  gmAssetUrl,
  loadGmGames,
  mergeGmCollections,
  type GmGame,
  type GmSide,
} from "@/utils/gmGames";
import {
  DATA_ROOT,
  isLevelUnlocked,
  levelCompletion,
  loadPathTo2000,
  nextUnfinishedTask,
  type PathCampaign,
  type PathLevel,
  type PathProgress,
  type PathTaskKind,
} from "@/utils/pathTo2000";
import { createTab, genID } from "@/utils/tabs";
import {
  GM_LIST_FILE,
  GM_MANIFEST_URL,
  GM_SUBDIR,
  getTrainingResourcesDir,
  gmXgmFileName,
  parseGmList,
  parseGmManifest,
  type GmEntry,
} from "@/utils/trainingResources";
import {
  TrainingButton,
  TrainingEmpty,
  TrainingHeading,
  TrainingProgress,
  TrainingRow,
  TrainingSection,
  TrainingSegmented,
  TrainingSkeleton,
  TrainingTag,
  TrainingTile,
  TrainingTiles,
} from "./TrainingTabLayout";
import classes from "./TrainingSetupModal.module.css";

export type TrainingSetupKind = "gm" | "path" | "campaign";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const CAMPAIGN_ICONS: Record<CampaignId, typeof IconWorld> = {
  map: IconWorld,
  railway: IconTrain,
  everest: IconMountain,
  washer: IconWashMachine,
};

const KIND_LABELS: Record<PathTaskKind, { key: string; fallback: string }> = {
  opening: { key: "PathTo2000.Kind.Opening", fallback: "Opening line" },
  puzzle: { key: "PathTo2000.Kind.Puzzle", fallback: "Tactics" },
  ending: { key: "PathTo2000.Kind.Ending", fallback: "Endgame" },
  play: { key: "PathTo2000.Kind.Play", fallback: "Play" },
  replay: { key: "PathTo2000.Kind.Replay", fallback: "Replay" },
  tamer: { key: "PathTo2000.Kind.Tamer", fallback: "Tamer" },
  miniature: { key: "PathTo2000.Kind.Miniature", fallback: "Miniature" },
  coordinates: { key: "PathTo2000.Kind.Coordinates", fallback: "Coordinates" },
  writing: { key: "PathTo2000.Kind.Writing", fallback: "Writing down" },
  unscramble: { key: "PathTo2000.Kind.Unscramble", fallback: "Unscramble moves" },
  lights: { key: "PathTo2000.Kind.Lights", fallback: "Turn on lights" },
  exit: { key: "PathTo2000.Kind.Exit", fallback: "Exit" },
};

const CAMPAIGN_KIND_LABELS: Record<string, string> = {
  puzzle: "Tactics",
  ending: "Endgame",
  opening: "Opening",
  engineFollow: "Follow the engine",
};

// ------------------------------------------------------- installed GM collections

let bundledGmsPromise: Promise<GmEntry[]> | null = null;

/** Bundled collections, read from the manifest generated out of public/training/gm. */
async function listBundledGms(): Promise<GmEntry[]> {
  if (!bundledGmsPromise) {
    bundledGmsPromise = (async () => {
      try {
        const response = await fetch(GM_MANIFEST_URL);
        if (!response.ok) return [];
        return parseGmManifest(await response.json());
      } catch {
        return [];
      }
    })();
  }
  return bundledGmsPromise;
}

export async function listInstalledGms(): Promise<GmEntry[]> {
  const bundled = await listBundledGms();
  if (!IS_TAURI) return bundled;

  let downloaded: GmEntry[] = [];
  try {
    const dir = await getTrainingResourcesDir(GM_SUBDIR);
    const entries = await readDir(dir);
    const files = new Set(
      entries.filter((entry) => entry.isFile).map((entry) => entry.name.toLowerCase()),
    );

    let listed: GmEntry[] = [];
    try {
      const listPath = await resolve(dir, GM_LIST_FILE);
      if (await exists(listPath)) listed = parseGmList(await readTextFile(listPath));
    } catch {
      listed = [];
    }

    downloaded = listed.filter((entry) => files.has(gmXgmFileName(entry.gm).toLowerCase()));
    for (const file of files) {
      if (!file.endsWith(".xgm")) continue;
      const gm = file.slice(0, -4);
      if (downloaded.some((entry) => entry.gm.toLowerCase() === gm)) continue;
      downloaded.push({ gm, name: gm, fileSize: 0, games: 0, sex: "", birthYear: null });
    }
  } catch {
    downloaded = [];
  }

  return mergeGmCollections(downloaded, bundled);
}

export async function readGmCollection(fileName: string): Promise<string | null> {
  if (IS_TAURI) {
    try {
      const dir = await getTrainingResourcesDir(GM_SUBDIR);
      const entries = await readDir(dir);
      const file = entries.find((entry) => entry.name.toLowerCase() === fileName.toLowerCase());
      if (file) return readTextFile(await resolve(dir, file.name));
    } catch {
      // Fall through to the bundled copy.
    }
  }

  try {
    const response = await fetch(gmAssetUrl(fileName));
    return response.ok ? await response.text() : null;
  } catch {
    return null;
  }
}

// ------------------------------------------------------------------------ shell

/**
 * Setup popup shared by the training entries. It only selects settings; the
 * drill itself runs in the tab it opens.
 */
export function TrainingSetupModal({
  kind,
  onClose,
}: {
  kind: TrainingSetupKind | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const title =
    kind === "gm"
      ? t("Gm.Title", "Play like a Grandmaster")
      : kind === "path"
        ? t("PathTo2000.Title", { defaultValue: "Path to 2000" })
        : kind === "campaign"
          ? t("Campaign.WindowTitle", { defaultValue: "Campaigns" })
          : "";

  return (
    <Modal
      opened={kind !== null}
      onClose={onClose}
      title={
        <Text fw={700} size="md">
          {title}
        </Text>
      }
      size="xl"
      centered
    >
      {kind !== null && <TrainingSetupContent key={kind} kind={kind} onClose={onClose} />}
    </Modal>
  );
}

function TrainingSetupContent({ kind, onClose }: { kind: TrainingSetupKind; onClose: () => void }) {
  const navigate = useNavigate();
  const store = useStore();
  const [, setTabs] = useAtom(tabsAtom);
  const [, setActiveTab] = useAtom(activeTabAtom);

  const start = (type: TrainingSetupKind, name: string, writeConfig: (tabId: string) => void) => {
    const tabId = genID();
    writeConfig(tabId);
    void createTab({ id: tabId, tab: { name, type }, setTabs, setActiveTab });
    onClose();
    navigate({ to: "/" });
  };

  if (kind === "gm") {
    return (
      <GmSetup
        onClose={onClose}
        onStart={(config, name) =>
          start("gm", name, (tabId) =>
            writeTrainingTabConfig(store, gmTabConfigAtom, tabId, config),
          )
        }
      />
    );
  }
  if (kind === "path") {
    return (
      <PathSetup
        onClose={onClose}
        onStart={(config, name) =>
          start("path", name, (tabId) =>
            writeTrainingTabConfig(store, pathTabConfigAtom, tabId, config),
          )
        }
      />
    );
  }
  return (
    <CampaignSetup
      onClose={onClose}
      onStart={(config, name) =>
        start("campaign", name, (tabId) =>
          writeTrainingTabConfig(store, campaignTabConfigAtom, tabId, config),
        )
      }
    />
  );
}

function SetupFooter({
  summary,
  disabled,
  onCancel,
  onStart,
}: {
  summary: ReactNode;
  disabled?: boolean;
  onCancel: () => void;
  onStart: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className={classes.footer}>
      <span className={classes.summary}>{summary}</span>
      <TrainingButton onClick={onCancel}>{t("Common.Cancel", "Cancel")}</TrainingButton>
      <TrainingButton
        variant="primary"
        icon={<IconPlayerPlay size={13} />}
        onClick={onStart}
        disabled={disabled}
      >
        {t("Training.StartInNewTab", "Start in new tab")}
      </TrainingButton>
    </div>
  );
}

// --------------------------------------------------------------------------- GM

function GmSetup({
  onStart,
  onClose,
}: {
  onStart: (config: GmTabConfig, name: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [gmList, setGmList] = useState<GmEntry[]>([]);
  const [listLoading, setListLoading] = useState(true);
  const [selectedGm, setSelectedGm] = useState<string | null>(null);
  const [side, setSide] = useState<GmSide>("white");
  const [games, setGames] = useState<GmGame[]>([]);
  const [gamesLoading, setGamesLoading] = useState(false);
  const [gameKey, setGameKey] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setListLoading(true);
    void listInstalledGms()
      .then((list) => {
        if (cancelled) return;
        setGmList(list);
        setSelectedGm((current) => current ?? list[0]?.gm ?? null);
      })
      .catch(() => {
        if (!cancelled) setGmList([]);
      })
      .finally(() => {
        if (!cancelled) setListLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!selectedGm) {
      setGames([]);
      return;
    }
    let cancelled = false;
    setGamesLoading(true);
    setGameKey(null);
    void loadGmGames(selectedGm, readGmCollection)
      .then((loaded) => {
        if (!cancelled) setGames(loaded);
      })
      .catch(() => {
        if (!cancelled) setGames([]);
      })
      .finally(() => {
        if (!cancelled) setGamesLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedGm]);

  const sideGames = useMemo(() => filterGamesBySide(games, side), [games, side]);
  const entry = gmList.find((item) => item.gm === selectedGm);
  const chosen = gameKey ? (games.find((game) => game.xpv === gameKey) ?? null) : null;
  const sideLabel = side === "white" ? t("Fen.White", "White") : t("Fen.Black", "Black");

  return (
    <>
      <div className={classes.body}>
        <TrainingSection title={t("Gm.Grandmaster", "Grandmaster")}>
          <Select
            value={selectedGm}
            onChange={setSelectedGm}
            data={gmList.map((item) => ({ value: item.gm, label: item.name }))}
            placeholder={t("Gm.PickGrandmaster", "Pick a grandmaster")}
            searchable
            size="sm"
            className={classes.select}
            aria-label={t("Gm.Grandmaster", "Grandmaster")}
            disabled={gmList.length === 0}
          />
          {!listLoading && gmList.length === 0 && (
            <TrainingEmpty
              icon={<IconTrophy size={18} />}
              title={t(
                "Gm.NoCollections",
                "No grandmaster collections are installed. Download them in Settings → Training resources.",
              )}
            />
          )}
        </TrainingSection>

        <TrainingSection title={t("Gm.Side", "Play as")}>
          <TrainingSegmented
            value={side}
            onChange={(value) => {
              setSide(value === "black" ? "black" : "white");
              setGameKey(null);
            }}
            ariaLabel={t("Gm.Side", "Play as")}
            options={[
              { value: "white", label: t("Fen.White", "White") },
              { value: "black", label: t("Fen.Black", "Black") },
            ]}
          />
        </TrainingSection>

        <TrainingSection
          title={t("Gm.Game", "Game")}
          action={<TrainingTag>{sideGames.length}</TrainingTag>}
        >
          {gamesLoading ? (
            <TrainingSkeleton rows={4} label={t("Gm.Loading", "Loading games…")} />
          ) : (
            <div className={classes.list}>
              <TrainingRow
                label={t("Gm.AllGames", "All games")}
                meta={sideGames.length}
                active={gameKey === null}
                onClick={() => setGameKey(null)}
              />
              {sideGames.slice(0, 400).map((game, index) => (
                <TrainingRow
                  key={`${game.xpv}-${index}`}
                  label={game.opponent}
                  leading={<TrainingTag>{game.result}</TrainingTag>}
                  meta={game.date}
                  active={gameKey === game.xpv}
                  onClick={() => setGameKey(game.xpv)}
                />
              ))}
            </div>
          )}
        </TrainingSection>
      </div>

      <SetupFooter
        summary={
          <>
            {entry?.name ?? selectedGm ?? "–"} · {sideLabel} ·{" "}
            {chosen
              ? `${chosen.opponent} ${chosen.date}`
              : t("Gm.AllGamesCount", {
                  count: sideGames.length,
                  defaultValue: "All games ({{count}})",
                  defaultValue_one: "All games ({{count}})",
                })}
          </>
        }
        disabled={!selectedGm}
        onCancel={onClose}
        onStart={() => {
          if (!selectedGm) return;
          onStart({ gm: selectedGm, side, gameKey }, `${entry?.name ?? selectedGm} · ${sideLabel}`);
        }}
      />
    </>
  );
}

// ------------------------------------------------------------------------- path

function PathSetup({
  onStart,
  onClose,
}: {
  onStart: (config: PathTabConfig, name: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const progress = useAtomValue(pathTo2000ProgressAtom);
  // The Puzzles entry card reads the last selected level from the store.
  const setLastLevel = useSetAtom(pathTo2000SelectedLevelAtom);
  const [campaign, setCampaign] = useState<PathCampaign | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [levelNumber, setLevelNumber] = useState(1);
  const [taskId, setTaskId] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    loadPathTo2000()
      .then((value) => {
        if (!cancelled) setCampaign(value);
      })
      .catch((reason: unknown) => {
        if (!cancelled) setError(reason instanceof Error ? reason.message : String(reason));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const level = campaign?.levels.find((entry) => entry.number === levelNumber) ?? null;

  return (
    <>
      <div className={classes.body}>
        {error && (
          <TrainingEmpty
            icon={<IconAlertTriangle size={18} />}
            title={t("PathTo2000.LoadError", { defaultValue: "Could not load the campaign" })}
          >
            {error}
          </TrainingEmpty>
        )}
        {!campaign && !error && (
          <TrainingSkeleton
            rows={6}
            label={t("PathTo2000.Title", { defaultValue: "Path to 2000" })}
          />
        )}
        {campaign && (
          <>
            <TrainingSection
              title={t("PathTo2000.Title", { defaultValue: "Path to 2000" })}
              icon={
                <img
                  src={`${DATA_ROOT}/svg/certificado.svg`}
                  alt=""
                  width={12}
                  height={12}
                  style={{ objectFit: "contain" }}
                />
              }
            >
              <PathLevelTiles
                levels={campaign.levels}
                progress={progress}
                selected={levelNumber}
                onSelect={(number) => {
                  setLevelNumber(number);
                  setTaskId(null);
                  setLastLevel(number);
                }}
              />
            </TrainingSection>

            {level && (
              <>
                <TrainingHeading
                  icon={
                    <img
                      src={`${DATA_ROOT}/svg/${level.icon}`}
                      alt=""
                      width={22}
                      height={22}
                      style={{ objectFit: "contain" }}
                    />
                  }
                  title={`${t("PathTo2000.Level", { defaultValue: "Level" })} ${level.number}: ${level.name}`}
                  subtitle={`${level.tasks.filter((task) => progress[task.id]?.done).length}/${level.tasks.length} ${t(
                    "PathTo2000.TasksDone",
                    { defaultValue: "tasks complete" },
                  )}`}
                  action={
                    <TrainingTag tone="accent">{levelCompletion(level, progress)}%</TrainingTag>
                  }
                />

                <TrainingRow
                  icon={<IconSwords size={14} />}
                  label={`${t("PathTo2000.SparringPartner", {
                    defaultValue: "Sparring partner",
                  })}: ${level.sparring.name}`}
                  meta={
                    <>
                      <TrainingTag>{level.sparring.rating}</TrainingTag>
                      <TrainingTag>{level.sparring.style}</TrainingTag>
                    </>
                  }
                />

                <TrainingSection
                  title={t("PathTo2000.Tasks", { defaultValue: "Tasks" })}
                  action={
                    <TrainingTag>
                      {level.tasks.filter((task) => progress[task.id]?.done).length}/
                      {level.tasks.length}
                    </TrainingTag>
                  }
                >
                  <div className={classes.list}>
                    {level.tasks.map((task) => {
                      const done = progress[task.id]?.done ?? false;
                      const info = KIND_LABELS[task.kind];
                      return (
                        <TrainingRow
                          key={task.id}
                          icon={done ? <IconCheck size={13} /> : <IconChevronRight size={13} />}
                          label={task.label}
                          meta={
                            <TrainingTag>
                              {t(info.key, { defaultValue: info.fallback })}
                            </TrainingTag>
                          }
                          active={taskId === task.id}
                          done={done}
                          onClick={() => setTaskId(task.id === taskId ? null : task.id)}
                        />
                      );
                    })}
                  </div>
                </TrainingSection>
              </>
            )}
          </>
        )}
      </div>

      <SetupFooter
        summary={
          level
            ? `${t("PathTo2000.Level", { defaultValue: "Level" })} ${level.number} · ${
                level.tasks.find((task) => task.id === taskId)?.label ??
                t("PathTo2000.Continue", { defaultValue: "Continue" })
              }`
            : t("PathTo2000.ChooseLevel", { defaultValue: "Choose a level" })
        }
        disabled={!level}
        onCancel={onClose}
        onStart={() => {
          if (!level) return;
          onStart(
            {
              level: level.number,
              taskId:
                taskId ?? nextUnfinishedTask(level, progress)?.id ?? level.tasks[0]?.id ?? null,
            },
            `${t("PathTo2000.Title", { defaultValue: "Path to 2000" })} · ${level.number}`,
          );
        }}
      />
    </>
  );
}

function PathLevelTiles({
  levels,
  progress,
  selected,
  onSelect,
}: {
  levels: PathLevel[];
  progress: PathProgress;
  selected: number;
  onSelect: (level: number) => void;
}) {
  const { t } = useTranslation();
  return (
    <TrainingTiles dense>
      {levels.map((level) => {
        const unlocked = isLevelUnlocked(levels, progress, level.number);
        const completion = levelCompletion(level, progress);
        const levelLabel = `${t("PathTo2000.Level", { defaultValue: "Level" })} ${level.number}`;
        return (
          <TrainingTile
            key={level.number}
            icon={
              unlocked ? (
                <img
                  src={`${DATA_ROOT}/svg/${level.icon}`}
                  alt=""
                  width={16}
                  height={16}
                  style={{ objectFit: "contain" }}
                />
              ) : (
                <IconLock size={14} />
              )
            }
            label={level.number}
            meta={`${completion}%`}
            progress={completion}
            active={selected === level.number}
            locked={!unlocked}
            onClick={() => onSelect(level.number)}
            title={levelLabel}
            ariaLabel={`${levelLabel}${
              unlocked ? "" : ` - ${t("PathTo2000.Locked", { defaultValue: "Locked" })}`
            }`}
          />
        );
      })}
    </TrainingTiles>
  );
}

// --------------------------------------------------------------------- campaign

function CampaignSetup({
  onStart,
  onClose,
}: {
  onStart: (config: CampaignTabConfig, name: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const progress = useAtomValue(campaignProgressAtom);
  const wash = useAtomValue(washQueueAtom);
  const [campaigns, setCampaigns] = useState<CampaignSet | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<CampaignId>("map");
  const [nodeId, setNodeId] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    loadCampaigns()
      .then((value) => {
        if (!cancelled) setCampaigns(value);
      })
      .catch((reason: unknown) => {
        if (!cancelled) setError(reason instanceof Error ? reason.message : String(reason));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const campaign = campaigns?.[selected] ?? null;
  const node = campaigns && nodeId ? (findCampaignNode(campaigns, nodeId)?.node ?? null) : null;
  const title = campaign
    ? t(`Campaign.Title.${campaign.id}`, { defaultValue: campaign.title })
    : t("Campaign.WindowTitle", { defaultValue: "Campaigns" });

  const resolvedNode = (): string | null => {
    if (!campaign) return null;
    if (nodeId) return nodeId;
    if (campaign.id === "washer") return wash[0]?.nodeId ?? null;
    return nextCampaignNode(campaign, progress)?.id ?? null;
  };

  return (
    <>
      <div className={classes.body}>
        {error && (
          <TrainingEmpty
            icon={<IconAlertTriangle size={18} />}
            title={t("Campaign.LoadError", { defaultValue: "Could not load the campaigns" })}
          >
            {error}
          </TrainingEmpty>
        )}
        {!campaigns && !error && (
          <TrainingSkeleton
            rows={6}
            label={t("Campaign.WindowTitle", { defaultValue: "Campaigns" })}
          />
        )}
        {campaigns && campaign && (
          <>
            <TrainingSection title={t("Campaign.WindowTitle", { defaultValue: "Campaigns" })}>
              <TrainingTiles>
                {campaignList(campaigns).map((entry) => {
                  const Icon = CAMPAIGN_ICONS[entry.id];
                  const completion = campaignCompletion(entry, progress);
                  const entryTitle = t(`Campaign.Title.${entry.id}`, {
                    defaultValue: CAMPAIGN_TITLES[entry.id],
                  });
                  return (
                    <TrainingTile
                      key={entry.id}
                      icon={<Icon size={16} />}
                      label={entryTitle}
                      meta={`${completion}%`}
                      progress={completion}
                      active={entry.id === selected}
                      onClick={() => {
                        setSelected(entry.id);
                        setNodeId(null);
                      }}
                      title={entryTitle}
                    />
                  );
                })}
              </TrainingTiles>
            </TrainingSection>

            <TrainingHeading
              title={title}
              subtitle={t("Campaign.NodesDone", {
                defaultValue: "{{done}} / {{total}} positions",
                done: campaign.nodes.filter((entry) => isNodeComplete(entry, progress)).length,
                total: campaign.nodes.length,
              })}
              action={
                <TrainingTag tone="accent">{campaignCompletion(campaign, progress)}%</TrainingTag>
              }
            />
            <TrainingProgress value={campaignCompletion(campaign, progress)} label={title} />

            <TrainingSection
              title={t("Campaign.Positions", { defaultValue: "Positions" })}
              action={
                <TrainingTag>
                  {campaign.id === "washer" ? wash.length : campaign.nodes.length}
                </TrainingTag>
              }
            >
              {campaign.id === "washer" ? (
                wash.length === 0 ? (
                  <TrainingEmpty
                    title={t("Campaign.WasherEmpty", {
                      defaultValue: "Nothing to wash. Mistakes from any campaign land here.",
                    })}
                  />
                ) : (
                  <div className={classes.list}>
                    {wash.map((item) => (
                      <TrainingRow
                        key={item.nodeId}
                        label={item.label}
                        meta={
                          <TrainingTag>
                            {item.cycles}/{WASH_CYCLES_REQUIRED}
                          </TrainingTag>
                        }
                        active={nodeId === item.nodeId}
                        onClick={() => setNodeId(item.nodeId)}
                      />
                    ))}
                  </div>
                )
              ) : (
                <div className={classes.list}>
                  <TrainingRow
                    label={t("Campaign.NextPosition", {
                      defaultValue: "Next unfinished position",
                    })}
                    icon={<IconPlayerPlay size={13} />}
                    active={nodeId === null}
                    onClick={() => setNodeId(null)}
                  />
                  {campaign.nodes.map((entry) => (
                    <TrainingRow
                      key={entry.id}
                      icon={
                        isNodeComplete(entry, progress) ? (
                          <IconCheck size={13} />
                        ) : isNodeUnlocked(entry, progress) ? (
                          <IconChevronRight size={13} />
                        ) : (
                          <IconLock size={13} />
                        )
                      }
                      label={entry.task.label}
                      meta={
                        <TrainingTag>
                          {t(`Campaign.Kind.${entry.task.kind}`, {
                            defaultValue: CAMPAIGN_KIND_LABELS[entry.task.kind] ?? entry.task.kind,
                          })}
                        </TrainingTag>
                      }
                      disabled={!isNodeUnlocked(entry, progress)}
                      done={isNodeComplete(entry, progress)}
                      active={nodeId === entry.id}
                      onClick={() => setNodeId(entry.id)}
                    />
                  ))}
                </div>
              )}
            </TrainingSection>

            {isCampaignComplete(campaign, progress) && (
              <TrainingEmpty
                title={t("Campaign.Complete", { defaultValue: "Campaign complete" })}
              />
            )}
          </>
        )}
      </div>

      <SetupFooter
        summary={node?.task.label ?? title}
        disabled={!campaign}
        onCancel={onClose}
        onStart={() => onStart({ campaignId: selected, nodeId: resolvedNode() }, title)}
      />
    </>
  );
}
