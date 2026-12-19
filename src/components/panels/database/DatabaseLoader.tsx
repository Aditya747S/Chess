import { Progress } from "@mantine/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

type ProgressPayload = {
  id: string;
  progress: number;
  finished: boolean;
};

function DatabaseLoader({ isLoading, tab }: { isLoading: boolean; tab: string | null }) {
  const [progress, setProgress] = useState(0);
  const [completed, setCompleted] = useState(false);

  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    async function getProgress() {
      try {
        let stopListening: (() => void) | undefined;
        const stop = await listen<ProgressPayload>("search_progress", async ({ payload }) => {
          if (payload.id !== tab) return;
          if (payload.finished) {
            setCompleted(true);
            setProgress(0);
            stopListening?.();
          } else {
            setProgress(payload.progress);
          }
        });
        stopListening = stop;
        if (cancelled) stop();
        else unlisten = stop;
      } catch {
        // Browser previews do not expose Tauri's database progress events.
      }
    }
    void getProgress();
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [tab]);

  const isLoadingFromMemory = isLoading && progress === 0;

  return (
    <Progress
      animated={isLoadingFromMemory}
      value={isLoadingFromMemory ? 100 : progress}
      size="xs"
      mt="xs"
    />
  );
}

export default DatabaseLoader;
