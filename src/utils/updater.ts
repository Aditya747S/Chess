import { check, type Update } from "@tauri-apps/plugin-updater";
import { commands, type UpdateChannel } from "@/bindings";

export type UpdateCheck =
  | { status: "available"; update: Update }
  | { status: "none" }
  | { status: "managed"; channel: Exclude<UpdateChannel, "self-managed"> };

/**
 * Checks for an update, unless the installation is updated by a store or the
 * system package manager (MSIX, Mac App Store, Flatpak, Snap, .deb, .rpm,
 * Homebrew).
 */
export async function checkForUpdate(): Promise<UpdateCheck> {
  const channel = await commands.updateChannel();
  if (channel !== "self-managed") return { status: "managed", channel };
  const update = await check();
  return update ? { status: "available", update } : { status: "none" };
}
