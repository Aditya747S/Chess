import { notifications } from "@mantine/notifications";
import { createRootRouteWithContext, Outlet, useNavigate } from "@tanstack/react-router";
import { TauriEvent } from "@tauri-apps/api/event";
import { Menu, MenuItem, PredefinedMenuItem, Submenu } from "@tauri-apps/api/menu";
import { appLogDir, resolve } from "@tauri-apps/api/path";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask, message, open } from "@tauri-apps/plugin-dialog";
import { error } from "@tauri-apps/plugin-log";
import { platform } from "@tauri-apps/plugin-os";
import { exit, relaunch } from "@tauri-apps/plugin-process";
import { openPath } from "@tauri-apps/plugin-opener";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useHotkeys } from "react-hotkeys-hook";
import { useTranslation } from "react-i18next";
import useSWRImmutable from "swr/immutable";
import { match } from "ts-pattern";
import type { Dirs } from "@/App";
import AboutModal from "@/components/About";
import Workbench from "@/components/Workbench";
import { activeTabAtom, nativeBarAtom, tabsAtom } from "@/state/atoms";
import { keyMapAtom } from "@/state/keybinds";
import { gameSetupRequestAtom, ribbonCollapsedAtom, showStatusBarAtom } from "@/state/workbench";
import { openFile } from "@/utils/files";
import { dispatchHotkey } from "@/utils/hotkeys";
import { createTab } from "@/utils/tabs";
import { checkForUpdate } from "@/utils/updater";

type MenuGroup = {
  label: string;
  options: MenuAction[];
};

type MenuAction = {
  id?: string;
  label: string;
  shortcut?: string;
  action?: () => void;
  item?: "Hide" | "Copy" | "Cut" | "Paste" | "SelectAll" | "Undo" | "Redo" | "Quit";
};

async function createMenu(menuActions: MenuGroup[]) {
  const items = await Promise.all(
    menuActions.map(async (group) => {
      const submenuItems = await Promise.all(
        group.options.map(async (option) => {
          return match(option.label)
            .with("divider", () =>
              PredefinedMenuItem.new({
                item: "Separator",
              }),
            )
            .otherwise(() => {
              if (option.item) {
                return PredefinedMenuItem.new({
                  text: option.label,
                  item: option.item,
                });
              }

              return MenuItem.new({
                id: option.id,
                text: option.label,
                accelerator: option.shortcut,
                action: option.action,
              });
            });
        }),
      );

      return Submenu.new({
        text: group.label,
        items: submenuItems,
      });
    }),
  );

  return Menu.new({
    items: items,
  });
}

export const Route = createRootRouteWithContext<{
  loadDirs: () => Promise<Dirs>;
}>()({
  component: RootLayout,
});

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function RootLayout() {
  const isNative = useAtomValue(nativeBarAtom);
  const navigate = useNavigate();
  const osPlatform = IS_TAURI ? platform() : "browser";
  const usesCustomTitleBar =
    IS_TAURI && !isNative && (osPlatform === "linux" || osPlatform === "windows");
  const showTitleBar = !IS_TAURI || usesCustomTitleBar;

  const [, setTabs] = useAtom(tabsAtom);
  const [, setActiveTab] = useAtom(activeTabAtom);

  const { t } = useTranslation();

  const openNewFile = useCallback(async () => {
    if (!IS_TAURI) {
      const picker = document.createElement("input");
      picker.type = "file";
      picker.accept = ".pgn,application/x-chess-pgn,text/plain";
      picker.onchange = () => {
        const file = picker.files?.[0];
        if (!file) return;
        void file.text().then(async (pgn) => {
          await createTab({
            tab: { name: file.name.replace(/\.pgn$/i, "") || "PGN", type: "analysis" },
            setTabs,
            setActiveTab,
            pgn,
          });
          navigate({ to: "/" });
        });
      };
      picker.click();
      return;
    }
    const selected = await open({
      multiple: false,
      filters: [{ name: "PGN file", extensions: ["pgn"] }],
    });
    if (typeof selected === "string") {
      navigate({ to: "/" });
      openFile(selected, setTabs, setActiveTab);
    }
  }, [navigate, setActiveTab, setTabs]);

  const createNewTab = useCallback(() => {
    navigate({ to: "/" });
    createTab({
      tab: { name: "Analysis", type: "analysis" },
      setTabs,
      setActiveTab,
    });
  }, [navigate, setActiveTab, setTabs]);

  const updateInProgress = useRef(false);
  const checkForUpdates = useCallback(async () => {
    if (updateInProgress.current) return;
    updateInProgress.current = true;
    try {
      const result = await checkForUpdate();
      if (result.status === "managed") {
        await message(
          result.channel === "store"
            ? "Updates for this installation are managed by your app store."
            : "Updates for this installation are managed by your package manager.",
        );
        return;
      }
      if (result.status === "none") {
        await message(t("Notifications.NoUpdatesAvailable"));
        return;
      }
      const yes = await ask(t("Notifications.UpdateInstallPrompt"), {
        title: t("Notifications.UpdateAvailableTitle"),
      });
      if (yes) {
        await result.update.downloadAndInstall();
        await relaunch();
      }
    } catch (cause) {
      const text = cause instanceof Error ? cause.message : String(cause);
      void error(text).catch(console.error);
      notifications.show({ title: t("Common.Error"), message: text, color: "red" });
    } finally {
      updateInProgress.current = false;
    }
  }, [t]);

  const openSettings = useCallback(async () => {
    navigate({ to: "/settings" });
  }, [navigate]);

  const toggleFullscreen = useCallback(async () => {
    if (!IS_TAURI) return;
    try {
      const currentWindow = getCurrentWindow();
      const isFullscreen = await currentWindow.isFullscreen();
      await currentWindow.setFullscreen(!isFullscreen);
    } catch {
      // ignore if compositor rejects fullscreen toggle
    }
  }, []);

  const setGameSetupRequest = useSetAtom(gameSetupRequestAtom);
  const [, setRibbonCollapsed] = useAtom(ribbonCollapsedAtom);
  const [, setShowStatusBar] = useAtom(showStatusBarAtom);

  const [keyMap] = useAtom(keyMapAtom);

  useHotkeys(keyMap.OPEN_FILE.keys, openNewFile, { enabled: Boolean(keyMap.OPEN_FILE.keys) });
  const [opened, setOpened] = useState(false);

  const isMacOS = osPlatform === "macos";

  const aboutOption = {
    label: t("Menu.Help.About"),
    id: "about",
    action: () => setOpened(true),
  };

  const checkForUpdatesOption = {
    label: t("Menu.Help.CheckUpdate"),
    id: "check_for_updates",
    action: checkForUpdates,
  };

  const appMenu: MenuGroup = {
    label: "Application Menu",
    options: [
      {
        label: t("Menu.Application.About", {
          defaultValue: t("Menu.Help.About"),
        }),
        id: aboutOption.id,
        action: aboutOption.action,
      },
      checkForUpdatesOption,
      { label: "divider" },
      {
        label: t("SideBar.Settings") + "...",
        id: "settings",
        shortcut: "cmd+,",
        action: openSettings,
      },
      {
        label: t("Menu.Application.Hide"),
        item: "Hide",
      },
      { label: "divider" },
      {
        label: t("Menu.Application.Quit", {
          defaultValue: t("Menu.File.Exit"),
        }),
        item: "Quit",
      },
    ],
  };

  const macOSEditMenu: MenuGroup = {
    label: t("Menu.Edit"),
    options: [
      {
        label: t("Menu.Edit.Undo"),
        item: "Undo",
      },
      {
        label: t("Menu.Edit.Redo"),
        item: "Redo",
      },
      { label: "divider" },
      {
        label: t("Menu.Edit.Copy"),
        item: "Copy",
      },
      {
        label: t("Menu.Edit.Cut"),
        item: "Cut",
      },
      {
        label: t("Menu.Edit.Paste"),
        item: "Paste",
      },
      { label: "divider" },
      {
        label: t("Menu.Edit.SelectAll"),
        item: "SelectAll",
      },
    ],
  };

  const menuActions: MenuGroup[] = useMemo(
    () => [
      ...(isMacOS ? [appMenu] : []),
      {
        label: t("Menu.File"),
        options: [
          {
            label: t("Menu.File.NewAnalysis"),
            id: "new_analysis",
            action: createNewTab,
          },
          {
            label: t("Menu.File.NewGame"),
            id: "new_game",
            action: () =>
              setGameSetupRequest({ id: Date.now(), preset: null, variant: "standard" }),
          },
          {
            label: t("Menu.File.OpenFile"),
            id: "open_file",
            shortcut: keyMap.OPEN_FILE.keys,
            action: openNewFile,
          },
          {
            label: t("Menu.File.SaveGame"),
            id: "save_game",
            shortcut: keyMap.SAVE_FILE.keys,
            action: () => window.dispatchEvent(new CustomEvent("ag-save-game")),
          },
          { label: "divider" },
          {
            label: t("Menu.File.PrintGame"),
            id: "print_game",
            action: () => window.dispatchEvent(new CustomEvent("ag-print", { detail: "game" })),
          },
          {
            label: t("Menu.File.PrintDiagram"),
            id: "print_diagram",
            action: () => window.dispatchEvent(new CustomEvent("ag-print", { detail: "diagram" })),
          },
          {
            label: t("Menu.File.PrintEvaluation"),
            id: "print_evaluation",
            action: () =>
              window.dispatchEvent(new CustomEvent("ag-print", { detail: "evaluation" })),
          },
          {
            label: t("Menu.File.PrintScoresheet"),
            id: "print_scoresheet",
            action: () =>
              window.dispatchEvent(new CustomEvent("ag-print", { detail: "scoresheet" })),
          },
          ...(!isMacOS
            ? [
                { label: "divider" },
                {
                  label: t("Menu.File.Settings"),
                  id: "settings",
                  action: openSettings,
                },
                {
                  label: t("Menu.File.Exit"),
                  id: "exit",
                  action: () => exit(0),
                },
              ]
            : []),
        ],
      },
      ...(!isMacOS ? [] : [macOSEditMenu]),
      {
        label: t("Menu.View"),
        options: [
          {
            label: t("Menu.View.ToggleRibbon", {
              defaultValue: "Toggle Ribbon",
            }),
            id: "toggle_ribbon",
            action: () => setRibbonCollapsed((prev) => !prev),
          },
          {
            label: t("Menu.View.ToggleStatusBar", {
              defaultValue: "Toggle Status Bar",
            }),
            id: "toggle_status_bar",
            action: () => setShowStatusBar((prev) => !prev),
          },
          { label: "divider" },
          {
            label: t("Menu.View.FlipBoard", {
              defaultValue: "Flip Board",
            }),
            id: "flip_board",
            shortcut: keyMap.SWAP_ORIENTATION.keys,
            action: () => dispatchHotkey(keyMap.SWAP_ORIENTATION.keys),
          },
          {
            label: t("Menu.View.PreviousMove", {
              defaultValue: "Previous Move",
            }),
            id: "previous_move",
            shortcut: keyMap.PREVIOUS_MOVE.keys,
            action: () => dispatchHotkey(keyMap.PREVIOUS_MOVE.keys),
          },
          { label: "divider" },
          {
            label: t("Menu.View.Reload"),
            id: "reload",
            shortcut: "Ctrl+R",
            action: () => location.reload(),
          },
          {
            label: t("Menu.View.Fullscreen", {
              defaultValue: "Toggle Fullscreen",
            }),
            id: "toggle_fullscreen",
            shortcut: isMacOS ? "Ctrl+Cmd+F" : "F11",
            action: toggleFullscreen,
          },
        ],
      },
      {
        label: t("Menu.Help"),
        options: [
          {
            label: t("Menu.Help.OpenLogs"),
            id: "logs",
            action: async () => {
              const path = await resolve(await appLogDir(), "chess.log");
              notifications.show({
                title: "Logs",
                message: `Opened logs in ${path}`,
              });
              await openPath(path);
            },
          },
          ...(!isMacOS ? [{ label: "divider" }, checkForUpdatesOption, aboutOption] : []),
        ],
      },
    ],
    [
      t,
      checkForUpdates,
      createNewTab,
      keyMap,
      openNewFile,
      openSettings,
      setGameSetupRequest,
      setRibbonCollapsed,
      setShowStatusBar,
      toggleFullscreen,
    ],
  );

  const { data: menu } = useSWRImmutable(IS_TAURI ? ["menu", menuActions] : null, () =>
    createMenu(menuActions),
  );

  useEffect(() => {
    if (!IS_TAURI) return;
    getCurrentWindow().setDecorations(!usesCustomTitleBar);
  }, [usesCustomTitleBar]);

  useEffect(() => {
    if (!menu || !IS_TAURI) return;
    if (!usesCustomTitleBar) {
      menu.setAsAppMenu();
    } else {
      Menu.new().then((m) => m.setAsAppMenu());
    }
  }, [menu, usesCustomTitleBar]);

  useEffect(() => {
    if (!IS_TAURI) return;
    const unlisten = getCurrentWindow().listen(TauriEvent.DRAG_DROP, (event) => {
      const payload = event.payload as { paths: string[] };
      if (payload?.paths) {
        const pgnFiles = payload.paths.filter((path) => path.toLowerCase().endsWith(".pgn"));

        if (pgnFiles.length > 0) {
          navigate({ to: "/" });
          for (const file of pgnFiles) {
            openFile(file, setTabs, setActiveTab);
          }
        }
      }
    });

    return () => {
      unlisten.then((fn) => fn());
    };
  }, [navigate, setTabs, setActiveTab]);

  return (
    <>
      <AboutModal opened={opened} setOpened={setOpened} />
      <Workbench
        showTitleBar={showTitleBar}
        onOpenFile={openNewFile}
        onAbout={() => setOpened(true)}
        onToggleFullscreen={toggleFullscreen}
      >
        <Outlet />
      </Workbench>
    </>
  );
}
