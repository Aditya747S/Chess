import { createFileRoute } from "@tanstack/react-router";
import { getVersion } from "@tauri-apps/api/app";
import { version as appVersion } from "../../package.json";
import SettingsPage from "@/components/settings/SettingsPage";

export const Route = createFileRoute("/settings")({
  component: SettingsPage,
  loader: async ({ context: { loadDirs } }) => ({
    dirs: await loadDirs(),
    version:
      typeof window !== "undefined" && "__TAURI_INTERNALS__" in window
        ? await getVersion()
        : appVersion,
  }),
});
