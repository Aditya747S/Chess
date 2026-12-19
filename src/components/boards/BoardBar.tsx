import { Group } from "@mantine/core";
import type { ReactNode } from "react";

interface BoardBarProps {
  height: string;
  children?: ReactNode;
}

export function BoardBar({ height, children }: BoardBarProps) {
  return (
    <Group
      className="board-bar"
      px={4}
      h={height}
      justify="space-between"
      wrap="nowrap"
      align="center"
      style={{ flexShrink: 0 }}
    >
      {children}
    </Group>
  );
}
