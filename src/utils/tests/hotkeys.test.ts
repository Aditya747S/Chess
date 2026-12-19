import { expect, test, vi } from "vitest";
import { createHotkeyEvent, dispatchHotkey } from "@/utils/hotkeys";

test("maps letters, modifiers, and named keys to keyboard events", () => {
    const flip = createHotkeyEvent("f");
    expect(flip.key).toBe("f");
    expect(flip.code).toBe("KeyF");
    expect(flip.ctrlKey).toBe(false);

    const save = createHotkeyEvent("cmd+s");
    expect(save.key).toBe("s");
    expect(save.code).toBe("KeyS");
    expect(save.metaKey).toBe(true);

    const sidebar = createHotkeyEvent("ctrl+shift+b");
    expect(sidebar.ctrlKey).toBe(true);
    expect(sidebar.shiftKey).toBe(true);

    const up = createHotkeyEvent("shift+arrowup");
    expect(up.key).toBe("ArrowUp");
    expect(up.code).toBe("ArrowUp");
    expect(up.shiftKey).toBe(true);

    const report = createHotkeyEvent("f12");
    expect(report.key).toBe("F12");
    expect(report.code).toBe("F12");
});

test("dispatched hotkeys reach document listeners", () => {
    const listener = vi.fn<(event: KeyboardEvent) => void>();
    document.addEventListener("keydown", listener);
    try {
        dispatchHotkey("ctrl+a");
        expect(listener).toHaveBeenCalledTimes(1);
        expect(listener.mock.calls[0][0].ctrlKey).toBe(true);
        expect(listener.mock.calls[0][0].key).toBe("a");
    } finally {
        document.removeEventListener("keydown", listener);
    }
});
