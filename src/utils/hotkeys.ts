const SPECIAL_KEYS: Record<string, string> = {
    arrowleft: "ArrowLeft",
    arrowright: "ArrowRight",
    arrowup: "ArrowUp",
    arrowdown: "ArrowDown",
    delete: "Delete",
    pageup: "PageUp",
    pagedown: "PageDown",
};

/** Build a keyboard event matching a hotkey string such as "ctrl+shift+b" or "f". */
export function createHotkeyEvent(combo: string): KeyboardEvent {
    const parts = combo.split("+");
    const key = parts.pop() ?? "";
    const ctrlKey = parts.includes("ctrl") || parts.includes("control");
    const metaKey = parts.includes("cmd") || parts.includes("meta");
    const shiftKey = parts.includes("shift");
    const altKey = parts.includes("alt");
    const special =
        key.length === 1 ? undefined : (SPECIAL_KEYS[key.toLowerCase()] ?? key.toUpperCase());

    return new KeyboardEvent("keydown", {
        key: key.length === 1 ? key : special,
        code: key.length === 1 ? `Key${key.toUpperCase()}` : special,
        ctrlKey,
        metaKey,
        shiftKey,
        altKey,
        bubbles: true,
        cancelable: true,
    });
}

/** Dispatch a registered in-app hotkey so UI commands drive the real board actions. */
export function dispatchHotkey(combo: string): void {
    const target = document.documentElement ?? document;
    target.dispatchEvent(createHotkeyEvent(combo));
}
