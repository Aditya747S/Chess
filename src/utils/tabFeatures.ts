import type { Tab } from "./tabs";

type TabType = Tab["type"];

/** Tabs that render the dockable board workspace (BoardsPage.TabSwitch). */
export function hasDockLayout(type?: TabType): boolean {
  return type === "play" || type === "analysis" || type === "puzzles";
}

/** Tabs that mount the main board with its coach, print and clipboard controllers. */
export function hasBoardFeatures(type?: TabType): boolean {
  return type === "play" || type === "analysis";
}
