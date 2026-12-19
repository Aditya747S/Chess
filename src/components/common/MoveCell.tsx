import { Box, darken, rgba, useMantineTheme } from "@mantine/core";
import { IconFlag } from "@tabler/icons-react";
import { useAtom } from "jotai";
import type { ReactNode, RefObject } from "react";
import { currentShowCommentsAtom, moveNotationTypeAtom } from "@/state/atoms";
import { ANNOTATION_INFO, type Annotation, addPieceSymbol } from "@/utils/annotation";
import classes from "./MoveCell.module.css";

interface MoveCellProps {
  annotations: Annotation[];
  isStart: boolean;
  isCurrentVariation: boolean;
  move: string;
  onClick: () => void;
  onContextMenu: (e: React.MouseEvent) => void;
  fullWidth?: boolean;
  rightAccessory?: ReactNode;
  ref?: RefObject<HTMLButtonElement>;
}

function MoveCell({ ref, ...props }: MoveCellProps) {
  const [moveNotationType] = useAtom(moveNotationTypeAtom);
  const [showComments] = useAtom(currentShowCommentsAtom);
  const visualAnnotation = showComments ? props.annotations[0] : "";

  const color = ANNOTATION_INFO[visualAnnotation]?.color || "gray";
  const theme = useMantineTheme();
  const hoverOpacity = props.isCurrentVariation ? 0.25 : 0.1;
  let baseLight = "#132336";
  let hoverLight = rgba(baseLight, hoverOpacity);
  let baseDark = "#edf3fa";
  let hoverDark = rgba(baseDark, hoverOpacity);
  let darkBg = "transparent";
  let lightBg = "transparent";

  if (color !== "gray") {
    baseLight = darken(theme.colors[color][6], 0.45);
    hoverLight = rgba(baseLight, hoverOpacity);
    baseDark = theme.colors[color][5];
    hoverDark = rgba(baseDark, hoverOpacity);
  }

  if (props.isCurrentVariation) {
    darkBg = color === "gray" ? "var(--ui-accent)" : theme.colors[color][7];
    lightBg = color === "gray" ? "var(--ui-accent)" : theme.colors[color][7];
    baseLight = "#ffffff";
    baseDark = "#ffffff";
    hoverLight = color === "gray" ? "var(--ui-accent-hover)" : theme.colors[color][8];
    hoverDark = color === "gray" ? "var(--ui-accent-hover)" : theme.colors[color][8];
  }

  return (
    <Box
      ref={ref}
      component="button"
      aria-current={props.isCurrentVariation ? "step" : undefined}
      className={`${classes.cell} ${props.fullWidth ? classes.cellFullWidth : ""}`}
      style={{
        "--light-color": baseLight,
        "--light-hover-color": hoverLight,
        "--dark-color": baseDark,
        "--dark-hover-color": hoverDark,
        "--dark-bg": darkBg,
        "--light-bg": lightBg,
      }}
      onClick={props.onClick}
      onContextMenu={props.onContextMenu}
    >
      <Box component="span" className={classes.moveText}>
        {props.isStart && <IconFlag style={{ marginRight: 5 }} size="0.875rem" />}
        {moveNotationType === "symbols" && props.move !== "NULL" ? addPieceSymbol(props.move) : props.move}
        {showComments ? props.annotations.join("") : ""}
      </Box>
      {props.rightAccessory && (
        <Box component="span" className={classes.rightAccessory}>
          {props.rightAccessory}
        </Box>
      )}
    </Box>
  );
}

export default MoveCell;
