import {
  ActionIcon,
  Autocomplete,
  createTheme,
  Input,
  localStorageColorSchemeManager,
  MantineProvider,
  Textarea,
  TextInput,
  v8CssVariablesResolver,
} from "@mantine/core";
import { Notifications } from "@mantine/notifications";
import { createRouter, RouterProvider } from "@tanstack/react-router";
import { getMatches } from "@tauri-apps/plugin-cli";
import { listen } from "@tauri-apps/api/event";
import { attachConsole, info, warn } from "@tauri-apps/plugin-log";
import { getDefaultStore, useAtom, useAtomValue, useSetAtom } from "jotai";
import i18n from "i18next";
import { ContextMenuProvider } from "mantine-contextmenu";
import { useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { getCurrent, onOpenUrl } from "@tauri-apps/plugin-deep-link";

import { DndProvider } from "react-dnd";
import { HTML5Backend } from "react-dnd-html5-backend";
import {
  activeTabAtom,
  boardImageAtom,
  databaseConversionStateAtom,
  fontSizeAtom,
  is3dAtom,
  pieceSetAtom,
  customPieceSetsAtom,
  primaryColorAtom,
  spellCheckAtom,
  storedDatabasesDirAtom,
  storedDocumentDirAtom,
  storedEnginesDirAtom,
  storedPuzzlesDirAtom,
  tabsAtom,
} from "./state/atoms";

import "@/styles/chessgroundBaseOverride.css";
import "@/styles/chessgroundColorsOverride.css";

import "@mantine/charts/styles.css";
import "@mantine/core/styles.css";
import "@mantine/dates/styles.css";
import "@mantine/notifications/styles.css";
import "@mantine/tiptap/styles.css";

import "mantine-contextmenu/styles.css";
import "mantine-datatable/styles.css";

import "@/styles/global.css";
import "@/styles/aero.css";

import { commands } from "./bindings";
import { handleDeepLink, openCommandLineFile } from "./utils/launch";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const colorSchemeManager = localStorageColorSchemeManager({
  key: "chess-color-scheme",
});

import { ask } from "@tauri-apps/plugin-dialog";
import { relaunch } from "@tauri-apps/plugin-process";
import ErrorComponent from "@/components/ErrorComponent";
import { normalizeBoardImage, normalizePieceSet } from "@/utils/boardAssets";
import { customPieceSetCss } from "@/utils/customPieceSets";
import { getDatabasesDir, getDocumentDir, getEnginesDir, getPuzzlesDir } from "@/utils/directories";
import { initUserAgent } from "@/utils/http";
import { checkForUpdate } from "@/utils/updater";
import { routeTree } from "./routeTree.gen";

export type Dirs = {
  documentDir: string;
  databasesDir: string;
  enginesDir: string;
  puzzlesDir: string;
};

const router = createRouter({
  routeTree,
  defaultErrorComponent: ErrorComponent,
  context: {
    loadDirs: async () => {
      const store = getDefaultStore();

      const documentDir = await getDocumentDir();
      const databasesDir = await getDatabasesDir();
      const enginesDir = await getEnginesDir();
      const puzzlesDir = await getPuzzlesDir();

      if (!store.get(storedDocumentDirAtom)) {
        store.set(storedDocumentDirAtom, documentDir);
      }

      if (!store.get(storedDatabasesDirAtom)) {
        store.set(storedDatabasesDirAtom, databasesDir);
      }

      if (!store.get(storedEnginesDirAtom)) {
        store.set(storedEnginesDirAtom, enginesDir);
      }

      if (!store.get(storedPuzzlesDirAtom)) {
        store.set(storedPuzzlesDirAtom, puzzlesDir);
      }

      return {
        documentDir,
        databasesDir,
        enginesDir,
        puzzlesDir,
      } as Dirs;
    },
  },
});

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}

const checkForUpdates = async () => {
  try {
    const result = await checkForUpdate();
    if (result.status !== "available") return;
    const yes = await ask(i18n.t("Notifications.UpdateInstallPrompt"), {
      title: i18n.t("Notifications.UpdateAvailableTitle"),
    });
    if (yes) {
      await result.update.downloadAndInstall();
      await relaunch();
    }
  } catch (e) {
    // A failed background check must not interrupt startup.
    warn(`Failed to check for updates: ${e}`);
  }
};

const navigateToBoard = () => router.navigate({ to: "/" });

function useAppStartup() {
  const initialized = useRef(false);
  const [, setTabs] = useAtom(tabsAtom);
  const [, setActiveTab] = useAtom(activeTabAtom);

  useEffect(() => {
    if (initialized.current) return;
    initialized.current = true;

    const startupSequence = async () => {
      if (!IS_TAURI) return () => {};
      await commands.closeSplashscreen();
      await initUserAgent();

      const detach = await attachConsole();
      info("React app started successfully");

      checkForUpdates();

      const unlistenFile = await listen<string>("open-cli-file", ({ payload }) => {
        void openCommandLineFile(payload, setTabs, setActiveTab, navigateToBoard);
      });

      try {
        const matches = await getMatches();
        if (matches.args.file.occurrences > 0) {
          info(`Opening file from command line: ${matches.args.file.value}`);
          if (typeof matches.args.file.value === "string") {
            const file = matches.args.file.value;
            await openCommandLineFile(file, setTabs, setActiveTab, navigateToBoard);
          }
        }
      } catch (e) {
        warn(`Failed to parse CLI args: ${e}`);
      }

      let unlistenDeepLink: (() => void) | undefined;
      try {
        const initialUrls = await getCurrent();
        if (initialUrls && initialUrls.length > 0) {
          for (const url of initialUrls) {
            void handleDeepLink(url, setTabs, setActiveTab, navigateToBoard);
          }
        }

        unlistenDeepLink = await onOpenUrl((urls) => {
          for (const url of urls) {
            void handleDeepLink(url, setTabs, setActiveTab, navigateToBoard);
          }
        });
      } catch (e) {
        warn(`Failed to setup deep links: ${e}`);
      }

      return () => {
        unlistenFile();
        if (detach) detach();
        if (unlistenDeepLink) unlistenDeepLink();
      };
    };

    let detachFn: (() => void) | undefined;
    startupSequence().then((fn) => {
      detachFn = fn;
    });

    return () => {
      if (detachFn) detachFn();
    };
  }, [setTabs, setActiveTab]);
}

export default function App() {
  const primaryColor = useAtomValue(primaryColorAtom);
  const pieceSet = useAtomValue(pieceSetAtom);
  const customPieceSets = useAtomValue(customPieceSetsAtom);
  const setBoardImage = useSetAtom(boardImageAtom);
  const setPieceSet = useSetAtom(pieceSetAtom);
  const fontSize = useAtomValue(fontSizeAtom);
  const spellCheck = useAtomValue(spellCheckAtom);
  const is3d = useAtomValue(is3dAtom);
  const customPieceSet = is3d ? undefined : customPieceSets.find((set) => set.id === pieceSet);
  const setDatabaseConversionState = useSetAtom(databaseConversionStateAtom);

  // Keep the selected board and pieces valid whenever the dimension changes.
  useLayoutEffect(() => {
    setBoardImage((prev) => normalizeBoardImage(prev, is3d));
    setPieceSet((prev) => normalizePieceSet(prev, is3d));
  }, [is3d, setBoardImage, setPieceSet]);

  useAppStartup();

  useEffect(() => {
    document.documentElement.style.fontSize = `${fontSize}%`;
  }, [fontSize]);

  useEffect(() => {
    if (!IS_TAURI) return;
    let unlisten: (() => void) | undefined;

    void listen<[number, number, string | null]>("convert_progress", (event) => {
      const [totalGames, elapsedMs, sourceFileName] = event.payload;
      setDatabaseConversionState((prev) => ({
        ...prev,
        inProgress: true,
        totalGames,
        elapsedSeconds: elapsedMs / 1000,
        sourceFileName: sourceFileName ?? prev.sourceFileName,
      }));
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      unlisten?.();
    };
  }, [setDatabaseConversionState]);

  const theme = useMemo(
    () =>
      createTheme({
        defaultRadius: "sm",
        primaryColor,
        fontFamily: '"Noto Sans", "Liberation Sans", "DejaVu Sans", sans-serif',
        headings: {
          fontFamily: '"Noto Sans", "Liberation Sans", "DejaVu Sans", sans-serif',
          fontWeight: "600",
        },
        colors: {
          blue: [
            "#eaf5ff",
            "#d5e9fd",
            "#b9daf8",
            "#98c8f2",
            "#75b2ea",
            "#519be0",
            "#2f82d2",
            "#1f6dbb",
            "#1759a0",
            "#104680",
          ],
          dark: [
            "#ededed",
            "#d4d4d4",
            "#a3a3a3",
            "#737373",
            "#383838",
            "#2b2b2b",
            "#222222",
            "#161616",
            "#111111",
            "#0a0a0a",
          ],
        },
        components: {
          ActionIcon: ActionIcon.extend({
            defaultProps: {
              variant: "transparent",
              color: "gray",
            },
          }),
          TextInput: TextInput.extend({ defaultProps: { spellCheck } }),
          Autocomplete: Autocomplete.extend({ defaultProps: { spellCheck } }),
          Textarea: Textarea.extend({ defaultProps: { spellCheck } }),
          Input: Input.extend({
            defaultProps: {
              // @ts-expect-error - Solve mantine input type check
              spellCheck,
            },
          }),
        },
      }),
    [primaryColor, spellCheck],
  );

  return (
    <DndProvider backend={HTML5Backend}>
      {customPieceSet ? (
        <style>{customPieceSetCss(customPieceSet)}</style>
      ) : (
        <link
          rel="stylesheet"
          href={`/pieces${is3d ? "-3d" : ""}/${normalizePieceSet(pieceSet, is3d)}.css`}
        />
      )}

      <MantineProvider
        cssVariablesResolver={v8CssVariablesResolver}
        colorSchemeManager={colorSchemeManager}
        defaultColorScheme="light"
        theme={theme}
      >
        <ContextMenuProvider>
          <Notifications pauseResetOnHover="notification" />
          <RouterProvider router={router} />
        </ContextMenuProvider>
      </MantineProvider>
    </DndProvider>
  );
}
