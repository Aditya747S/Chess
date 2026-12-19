import { Modal, Text } from "@mantine/core";
import { getTauriVersion, getVersion } from "@tauri-apps/api/app";
import { arch, version as OSVersion, type } from "@tauri-apps/plugin-os";
import { useEffect, useState } from "react";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function AboutModal({
  opened,
  setOpened,
}: {
  opened: boolean;
  setOpened: React.Dispatch<React.SetStateAction<boolean>>;
}) {
  const [info, setInfo] = useState<{
    version: string;
    tauri: string;
    os: string;
    architecture: string;
    osVersion: string;
  } | null>(null);

  useEffect(() => {
    if (!IS_TAURI) return;
    async function load() {
      try {
        const os = await type();
        const version = await getVersion();
        const tauri = await getTauriVersion();
        const architecture = await arch();
        const osVersion = await OSVersion();
        setInfo({ version, tauri, os, architecture, osVersion });
      } catch {
        // Info is unavailable outside the desktop runtime.
      }
    }
    load();
  }, []);
  return (
    <Modal centered opened={opened} onClose={() => setOpened(false)} title="Chess">
      <Text fw={700}>Chess — Modern Chess Workbench</Text>
      <Text size="xs" c="dimmed" mb="sm">
        A desktop chess workbench licensed under GPL-3.0.
      </Text>
      <Text>Version: {info?.version ?? (IS_TAURI ? "—" : "Web preview")}</Text>
      <Text>Tauri version: {info?.tauri ?? (IS_TAURI ? "—" : "Browser runtime")}</Text>
      <Text>
        OS: {info ? `${info.os} ${info.architecture} ${info.osVersion}` : "Browser"}
      </Text>
    </Modal>
  );
}

export default AboutModal;
