import { Box } from "@mantine/core";
import type { ReactNode } from "react";
import { ResizableSplit } from "../common/ResizableSplit";
import classes from "./GridLayout.module.css";

function GridLayout({
  search,
  table,
  preview,
  compactSearch = false,
  storageKey,
}: {
  search: ReactNode;
  table: ReactNode;
  preview: ReactNode;
  compactSearch?: boolean;
  storageKey?: string;
}) {
  return (
    <ResizableSplit storageKey={storageKey} style={{ width: "100%", height: "100%" }}>
      <Box
        style={{
          display: "flex",
          gap: compactSearch ? "0.5rem" : "1rem",
          flexDirection: "column",
          height: "100%",
          width: "100%",
          minWidth: 0,
        }}
      >
        <Box className={compactSearch ? classes.compactSearch : classes.search}>{search}</Box>
        {table}
      </Box>

      <Box
        style={{
          display: "flex",
          gap: "1rem",
          flexDirection: "column",
          height: "100%",
          width: "100%",
          minWidth: 0,
        }}
      >
        {preview}
      </Box>
    </ResizableSplit>
  );
}

export default GridLayout;
