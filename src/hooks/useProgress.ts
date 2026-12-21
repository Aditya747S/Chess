import { useCallback, useEffect, useState } from "react";
import { commands, events, type ProgressItem } from "@/bindings";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function useProgress(id: string) {
    const [item, setItem] = useState<ProgressItem | null>(null);

    useEffect(() => {
        setItem(null);
        if (!IS_TAURI) return;
        commands.getProgress(id).then((result) => {
            if (result) {
                setItem(result);
            }
        }).catch(() => {});
    }, [id]);

    useEffect(() => {
        if (!IS_TAURI) return;
        const unlisten = events.progressEvent.listen(({ payload }) => {
            if (payload.id === id) {
                setItem({
                    id: payload.id,
                    progress: payload.progress,
                    finished: payload.finished,
                });
            }
        });
        return () => {
            void unlisten.then((f) => f()).catch(() => {});
        };
    }, [id]);

    const clear = useCallback(() => {
        if (IS_TAURI) void commands.clearProgress(id).catch(() => {});
        setItem(null);
    }, [id]);

    return {
        progress: item?.progress ?? 0,
        finished: item?.finished ?? false,
        isActive: item !== null && !item.finished,
        clear,
        item,
    };
}
