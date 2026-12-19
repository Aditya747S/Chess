import { createTheme } from "@mantine/core";

/**
 * Chess workbench design tokens.
 * Original blue-slate Aero glass palette.
 */
export const workbenchTokens = {
    font: '"Noto Sans", "Liberation Sans", "DejaVu Sans", sans-serif',
    chromeLight: "#e6f0fc",
    chromeMid: "#c9dff6",
    chromeBorder: "#6f92b7",
    dockHeaderTop: "#dceafb",
    dockHeaderMid: "#bad4f0",
    dockHeaderBottom: "#a3c2e6",
    dockHeaderActive: "#f2bb42",
    boardCanvasStart: "#617696",
    boardCanvasMid: "#475a78",
    boardCanvasEnd: "#32435e",
    boardFrame: "#2f3845",
    panelBg: "#f5f8fc",
    scoreSheetBg: "#ffffff",
    activeMoveBg: "#12171e",
    activeMoveFg: "#ffffff",
    clockBg: "#07090d",
    clockFg: "#f4f7fb",
    ink: "#142c48",
    inkSoft: "#4e6b89",
    accent: "#1f7fd4",
    warn: "#d98218",
    danger: "#c93636",
    success: "#2e8b43",
} as const;

export const theme = createTheme({
    defaultRadius: "sm",
    primaryColor: "blue",
    fontFamily: workbenchTokens.font,
    headings: {
        fontFamily: workbenchTokens.font,
        fontWeight: "600",
    },
});
