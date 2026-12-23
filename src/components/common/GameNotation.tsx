import {
  ActionIcon,
  Box,
  Divider,
  Group,
  Overlay,
  Paper,
  ScrollArea,
  Stack,
  Table,
  Text,
  Tooltip,
  UnstyledButton,
  useComputedColorScheme,
} from "@mantine/core";
import {
  IconArrowRight,
  IconArrowsSplit,
  IconArticle,
  IconArticleOff,
  IconEye,
  IconEyeOff,
  IconLayoutList,
  IconList,
  IconMinus,
  IconPlus,
  IconWand,
  IconWandOff,
} from "@tabler/icons-react";
import equal from "fast-deep-equal";
import { useAtom, useAtomValue } from "jotai";
import React, { memo, useContext, useEffect, useRef, useState } from "react";
import { useHotkeys } from "react-hotkeys-hook";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import Comment from "@/components/common/Comment";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import {
  activeTabAtom,
  currentInvisibleAtom,
  currentShowCommentsAtom,
  currentShowVariationsAtom,
  moveNotationTypeAtom,
  tableViewAtom,
} from "@/state/atoms";
import { autoAnalysisAnnotationsFamily, autoAnalysisToggleAtom } from "@/state/autoAnalysis";
import { keyMapAtom } from "@/state/keybinds";
import { addPieceSymbol } from "@/utils/annotation";
import { formatAnnotationScore, type MoveAnnotation } from "@/utils/autoAnalysis";
import { formatScore } from "@/utils/score";
import { getNodeAtPath, type TreeNode } from "@/utils/treeReducer";
import CompleteMoveCell from "./CompleteMoveCell";
import styles from "./GameNotation.module.css";
import OpeningName from "./OpeningName";
import { makeLan } from "@/utils/chess";
import wbClasses from "@/components/workbench/WorkbenchPanels.module.css";

function GameNotation({
  topBar,
  controls,
  showBranchChoices,
}: {
  topBar?: boolean;
  controls?: React.ReactNode;
  showBranchChoices?: boolean;
}) {
  const store = useContext(TreeStateContext)!;
  const position = useStore(store, (s) => s.position);
  const tableView = useAtomValue(tableViewAtom);
  const showVariations = useAtomValue(currentShowVariationsAtom);
  const showComments = useAtomValue(currentShowCommentsAtom);
  const copyPgn = useStore(store, (s) => s.copyPgn);
  const headers = useStore(store, (s) => s.headers);
  const rootComment = useStore(store, (s) => s.root.comment);

  const viewport = useRef<HTMLDivElement>(null);
  const targetRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (viewport.current) {
      if (position.length === 0) {
        viewport.current.scrollTo({ top: 0, behavior: "auto" });
      } else if (targetRef.current) {
        const viewportEl = viewport.current;
        const targetEl = targetRef.current;
        const viewportRect = viewportEl.getBoundingClientRect();
        const targetRect = targetEl.getBoundingClientRect();
        const offsetInViewport = targetRect.top - viewportRect.top + viewportEl.scrollTop;
        viewportEl.scrollTo({
          top: offsetInViewport - 65,
          behavior: "auto",
        });
      }
    }
  }, [position, tableView, showVariations, showComments]);

  const [invisibleValue, setInvisible] = useAtom(currentInvisibleAtom);
  const invisible = topBar && invisibleValue;
  const colorScheme = useComputedColorScheme("dark");

  const keyMap = useAtomValue(keyMapAtom);
  useHotkeys(keyMap.TOGGLE_BLUR.keys, () => setInvisible((v) => !v));
  useHotkeys(keyMap.COPY_PGN.keys, () => copyPgn());

  return (
    <Paper
      withBorder
      flex={1}
      style={{ position: "relative", overflow: "hidden", minHeight: 0, minWidth: 0 }}
    >
      <Group h="100%" wrap="nowrap" align="stretch" gap={0} style={{ minHeight: 0, minWidth: 0 }}>
        {controls && (
          <>
            <ScrollArea type="never" py="md" mx="xs" style={{ flexShrink: 0 }}>
              {controls}
            </ScrollArea>
            <Divider orientation="vertical" />
          </>
        )}
        <Stack h="100%" gap={0} style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
          {topBar && <NotationHeader />}
          <ScrollArea
            type="always"
            flex={1}
            offsetScrollbars
            scrollbarSize={6}
            scrollbars="y"
            style={{ minHeight: 0 }}
            viewportRef={viewport}
          >
            <Stack gap="xs">
              <Box>
                {invisible && (
                  <Overlay
                    backgroundOpacity={0.6}
                    color={colorScheme === "dark" ? "#1a1b1e" : undefined}
                    blur={8}
                    zIndex={2}
                  />
                )}
                {showComments && rootComment && (
                  <Box p="sm" fz="sm">
                    <Comment comment={rootComment} />
                  </Box>
                )}
                {tableView ? (
                  <TableNotation targetRef={targetRef} />
                ) : (
                  <Box pt="md" px="sm">
                    <RenderVariationTree targetRef={targetRef} nodePath={[]} first />
                  </Box>
                )}
              </Box>
              <Box pb="md">
                {headers.result !== "*" && (
                  <Text ta="center">
                    {headers.result}
                    <br />
                    <Text span fs="italic">
                      {headers.result === "1/2-1/2"
                        ? "Draw"
                        : headers.result === "1-0"
                          ? "White wins"
                          : "Black wins"}
                    </Text>
                  </Text>
                )}
              </Box>
            </Stack>
          </ScrollArea>
          {showBranchChoices && !invisible && <BranchChoices />}
        </Stack>
      </Group>
    </Paper>
  );
}

function BranchChoices() {
  const store = useContext(TreeStateContext)!;
  const children = useStore(store, (s) => s.currentNode().children);
  const showVariations = useAtomValue(currentShowVariationsAtom);
  const notation = useAtomValue(moveNotationTypeAtom);
  if (!showVariations || children.length < 2) return null;

  return (
    <div className={styles.choices}>
      {children.map((child, index) => {
        const san = child.san ?? "";
        const move =
          notation === "lan"
            ? makeLan(child)
            : notation === "symbols" && san !== "NULL"
              ? addPieceSymbol(san)
              : san;
        const number = Math.ceil(child.halfMoves / 2);
        return (
          <UnstyledButton
            key={child.fen}
            className={styles.choice}
            onClick={() => {
              const { position, goToMove } = store.getState();
              goToMove([...position, index]);
            }}
          >
            {number}
            {child.halfMoves % 2 ? "." : "..."}
            {move}
          </UnstyledButton>
        );
      })}
    </div>
  );
}

function NotationHeader() {
  const { t } = useTranslation();
  const store = useContext(TreeStateContext)!;
  const headers = useStore(store, (s) => s.headers);
  const [invisible, setInvisible] = useAtom(currentInvisibleAtom);
  const [showComments, setShowComments] = useAtom(currentShowCommentsAtom);
  const [showVariations, setShowVariations] = useAtom(currentShowVariationsAtom);
  const [tableView, setTableView] = useAtom(tableViewAtom);
  const [autoAnalysis, toggleAutoAnalysis] = useAtom(autoAnalysisToggleAtom);

  const whiteName = headers.white && headers.white !== "?" ? headers.white : "New game";
  const blackName = headers.black && headers.black !== "?" ? headers.black : "";
  const resultLabel = headers.result && headers.result !== "*" ? `  ${headers.result}` : "";
  const matchLine = blackName ? `${whiteName} - ${blackName}${resultLabel}` : whiteName;

  return (
    <Stack gap={0}>
      <div className={wbClasses.notationBanner}>
        <div className={wbClasses.notationBannerPlayers}>{matchLine}</div>
        {(headers.time_control || (headers.date && headers.date !== "????.??.??")) && (
          <div className={wbClasses.notationBannerSub}>
            {[headers.time_control, headers.date !== "????.??.??" ? headers.date : ""]
              .filter(Boolean)
              .join("  ")}
          </div>
        )}
      </div>
      <Group justify="space-between" px="sm" py={3}>
        <OpeningName />
        <Group gap="xs">
          <Tooltip label={t("Board.Tabs.Analysis")}>
            <ActionIcon
              size="sm"
              variant={autoAnalysis ? "light" : "subtle"}
              onClick={() => toggleAutoAnalysis()}
            >
              {autoAnalysis ? <IconWand size="0.9rem" /> : <IconWandOff size="0.9rem" />}
            </ActionIcon>
          </Tooltip>
          <Tooltip label={invisible ? t("Notation.ShowMoves") : t("Notation.HideMoves")}>
            <ActionIcon size="sm" onClick={() => setInvisible((v) => !v)}>
              {invisible ? <IconEyeOff size="0.9rem" /> : <IconEye size="0.9rem" />}
            </ActionIcon>
          </Tooltip>
          <Tooltip label={tableView ? t("Notation.NormalView") : t("Notation.TableView")}>
            <ActionIcon size="sm" onClick={() => setTableView((v) => !v)}>
              {tableView ? <IconList size="0.9rem" /> : <IconLayoutList size="0.9rem" />}
            </ActionIcon>
          </Tooltip>
          <Tooltip label={showComments ? t("Notation.HideComments") : t("Notation.ShowComments")}>
            <ActionIcon size="sm" onClick={() => setShowComments((v) => !v)}>
              {showComments ? <IconArticle size="0.9rem" /> : <IconArticleOff size="0.9rem" />}
            </ActionIcon>
          </Tooltip>
          <Tooltip
            label={showVariations ? t("Notation.HideVariations") : t("Notation.ShowVariations")}
          >
            <ActionIcon size="sm" onClick={() => setShowVariations((v) => !v)}>
              {showVariations ? (
                <IconArrowsSplit size="0.9rem" />
              ) : (
                <IconArrowRight size="0.9rem" />
              )}
            </ActionIcon>
          </Tooltip>
        </Group>
      </Group>
      <Divider />
    </Stack>
  );
}

type LineProps = {
  nodePath: number[];
  targetRef: React.RefObject<HTMLSpanElement | null>;
  first?: boolean;
};

type MoveAtPath = { node: TreeNode; nodePath: number[] };

const AUTO_ANALYSIS_STYLE = {
  better: { color: "teal", labelKey: "Coach.Better" },
  mistake: { color: "yellow", labelKey: "Annotate.Mistake" },
  blunder: { color: "red", labelKey: "Annotate.Blunder" },
} as const;

const INDEX_LABELS: Record<string, string> = {
  complexity: "Cx",
  efficientMobility: "EM",
  narrowness: "Nw",
  piecesActivity: "PA",
  exchangeTendency: "XT",
  winProbability: "WP",
  positionalPressure: "PP",
  materialAsymmetry: "MA",
  gameStage: "GS",
};

/**
 * Compact "a better line existed" tag. It sits after the move and collapses to
 * an ellipsis on click, so it can never cover the move itself.
 */
function AutoAnalysisBadge({ annotation }: { annotation: MoveAnnotation }) {
  const { t } = useTranslation();
  const [expanded, setExpanded] = useState(true);
  const { color, labelKey } = AUTO_ANALYSIS_STYLE[annotation.kind];
  const score = formatAnnotationScore(annotation.bestScore);
  const best = annotation.bestSan ? `${annotation.bestSan} ${score}` : score;
  const label = `${t(labelKey)}: ${best}`;
  const wdl = annotation.wdl
    ? `W/D/L ${annotation.wdl.map((value) => Math.round(value)).join("/")}`
    : null;
  const indices = annotation.indices
    ? Object.entries(annotation.indices)
        .filter(([, value]) => Number.isFinite(value) && value !== 0)
        .map(([key, value]) => `${INDEX_LABELS[key] ?? key} ${value.toFixed(1)}`)
        .join(" · ")
    : "";
  const details = [
    `${t("ExplainMoves.Quality.Best")}: ${best}`,
    `${t("Coach.Played")}: ${annotation.playedSan} ${formatAnnotationScore(annotation.playedScore)}`,
    `Δ ${(annotation.deltaCp / 100).toFixed(2)}`,
    `${t("Coach.Accuracy", { defaultValue: "Accuracy" })} ${annotation.accuracy.toFixed(1)}%`,
    `${t("Coach.WinChance", { defaultValue: "Win chance" })} ${annotation.winChanceBefore.toFixed(0)}% → ${annotation.winChanceAfter.toFixed(0)}%`,
    wdl,
    `${t("Coach.MoveElo", { defaultValue: "Move Elo" })} ${annotation.estimatedElo} ×${annotation.eloFactor}`,
    annotation.classification
      ? `${t("Coach.Classification", { defaultValue: "Class" })} ${annotation.classification}`
      : null,
    indices || null,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <Tooltip label={details} withArrow multiline maw={280}>
      <button
        type="button"
        aria-expanded={expanded}
        aria-label={details}
        onClick={(event) => {
          event.stopPropagation();
          setExpanded((value) => !value);
        }}
        style={{
          marginLeft: 4,
          padding: "0 5px",
          border: 0,
          borderRadius: 4,
          font: "inherit",
          fontSize: "0.7rem",
          fontWeight: 700,
          lineHeight: 1.4,
          verticalAlign: "middle",
          cursor: "pointer",
          color: `var(--mantine-color-${color}-light-color)`,
          background: `var(--mantine-color-${color}-light)`,
          maxWidth: expanded ? 170 : 20,
          overflow: "hidden",
          textOverflow: "ellipsis",
          whiteSpace: "nowrap",
        }}
      >
        {expanded ? label : "…"}
      </button>
    </Tooltip>
  );
}

function NotationMove({
  node,
  nodePath,
  targetRef,
  first,
  tableLayout,
}: LineProps & MoveAtPath & { tableLayout?: boolean }) {
  const showComments = useAtomValue(currentShowCommentsAtom);
  const moveNotationType = useAtomValue(moveNotationTypeAtom);
  const activeTab = useAtomValue(activeTabAtom);
  const autoAnnotations = useAtomValue(autoAnalysisAnnotationsFamily(activeTab ?? ""));
  const autoAnnotation = autoAnnotations.get(nodePath.join("."));

  return (
    <>
      <CompleteMoveCell
        targetRef={targetRef}
        annotations={node.annotations}
        comment={node.comment}
        halfMoves={node.halfMoves}
        move={moveNotationType === "lan" ? makeLan(node) : node.san === "NULL" ? "NULL" : node.san}
        fen={node.fen}
        movePath={nodePath}
        showComments={showComments}
        first={first}
        tableLayout={tableLayout}
        scoreText={
          tableLayout && showComments && node.score ? formatScore(node.score.value, 1) : undefined
        }
      />
      {autoAnnotation && <AutoAnalysisBadge annotation={autoAnnotation} />}
    </>
  );
}

// A single short reply can stay beside the move it replaces. Bound the
// lookahead so rendering a fork never requires traversing its whole subtree.
function inlineMoves(node: TreeNode, showComments: boolean): TreeNode[] | null {
  const moves = [];
  for (let ply = 0; ply < 6; ply++) {
    if (node.children.length > 1 || (showComments && node.comment)) return null;
    moves.push(node);
    if (!node.children.length) return moves;
    node = node.children[0];
  }
  return null;
}

const RenderVariationTree = memo(
  function VariationTree({ nodePath, first, targetRef }: LineProps) {
    const store = useContext(TreeStateContext)!;
    const showVariations = useAtomValue(currentShowVariationsAtom);
    const showComments = useAtomValue(currentShowCommentsAtom);
    const parent = useStore(store, (s) => getNodeAtPath(s.root, nodePath));
    const { children } = parent;
    if (!children.length) return null;

    const hasVariations = showVariations && children.length > 1;
    const sideLineFork = hasVariations && nodePath.some((index) => index !== 0);
    const inline =
      sideLineFork && children.length === 2 ? inlineMoves(children[1], showComments) : null;

    if (sideLineFork && !inline) {
      return (
        <VariationGroup
          key={parent.fen}
          parent={parent}
          parentPath={nodePath}
          targetRef={targetRef}
          startIndex={0}
        />
      );
    }

    const mainLinePath = [...nodePath, 0];
    return (
      <>
        <NotationMove
          node={children[0]}
          nodePath={mainLinePath}
          targetRef={targetRef}
          first={first}
        />
        {inline ? (
          <span className={styles.alternative}>
            {inline.map((node, ply) => (
              <span key={node.fen}>
                {ply === 0 && "("}
                <NotationMove
                  node={node}
                  nodePath={[...nodePath, 1, ...Array(ply).fill(0)]}
                  targetRef={targetRef}
                  first={ply === 0}
                />
                {ply === inline.length - 1 && ")"}
              </span>
            ))}
          </span>
        ) : (
          hasVariations && (
            <VariationGroup
              key={parent.fen}
              parent={parent}
              parentPath={nodePath}
              targetRef={targetRef}
              startIndex={1}
            />
          )
        )}
        <RenderVariationTree targetRef={targetRef} nodePath={mainLinePath} first={hasVariations} />
      </>
    );
  },
  (prev, next) => equal(prev.nodePath, next.nodePath) && prev.first === next.first,
);

function VariationLine({ node, nodePath, targetRef }: LineProps & MoveAtPath) {
  return (
    <>
      <NotationMove node={node} nodePath={nodePath} targetRef={targetRef} first />
      <RenderVariationTree targetRef={targetRef} nodePath={nodePath} />
    </>
  );
}

type VariationGroupProps = {
  parent: TreeNode;
  parentPath: number[];
  targetRef: LineProps["targetRef"];
  startIndex: 0 | 1;
};

function VariationGroup(props: VariationGroupProps) {
  const { parent, parentPath, targetRef, startIndex } = props;
  const showComments = useAtomValue(currentShowCommentsAtom);
  if (
    parent.children.length === startIndex + 1 &&
    inlineMoves(parent.children[startIndex], showComments)
  ) {
    return (
      <div className={styles.variations}>
        <VariationLine
          node={parent.children[startIndex]}
          nodePath={[...parentPath, startIndex]}
          targetRef={targetRef}
        />
      </div>
    );
  }
  return <CollapsibleVariations {...props} />;
}

function CollapsibleVariations({ parent, parentPath, targetRef, startIndex }: VariationGroupProps) {
  const { t } = useTranslation();
  const store = useContext(TreeStateContext)!;
  const [expanded, setExpanded] = useState(true);

  // A deliberate collapse lasts until navigation enters one of its lines.
  useEffect(() => {
    if (expanded) return;
    return store.subscribe(({ position }, previous) => {
      if (
        position !== previous.position &&
        position[parentPath.length] >= startIndex &&
        parentPath.every((step, i) => position[i] === step)
      ) {
        setExpanded(true);
      }
    });
  }, [store, expanded, parentPath, startIndex]);

  return (
    <div className={styles.variations}>
      <UnstyledButton
        className={styles.toggle}
        aria-label={expanded ? t("Notation.HideVariations") : undefined}
        aria-expanded={expanded}
        onClick={() => setExpanded((v) => !v)}
      >
        {expanded ? <IconMinus /> : <IconPlus />}
        {!expanded && `${t("Notation.ShowVariations")} (${parent.children.length - startIndex})`}
      </UnstyledButton>
      {expanded &&
        parent.children.map(
          (variation, index) =>
            index >= startIndex && (
              <div className={styles.branch} key={variation.fen}>
                <VariationLine
                  node={variation}
                  nodePath={[...parentPath, index]}
                  targetRef={targetRef}
                />
              </div>
            ),
        )}
    </div>
  );
}

type RowItem = {
  type: "row";
  moveNumber: number;
  white?: MoveAtPath;
  black?: MoveAtPath;
};
type VariationItem = {
  type: "variations";
  parent: TreeNode;
  parentPath: number[];
};
type CommentItem = {
  type: "comment";
  comment: string;
};
type Segment = RowItem | VariationItem | CommentItem;

const TableNotation = memo(function TableNotation({
  targetRef,
}: {
  targetRef: React.RefObject<HTMLSpanElement | null>;
}) {
  const store = useContext(TreeStateContext)!;
  const showVariations = useAtomValue(currentShowVariationsAtom);
  const showComments = useAtomValue(currentShowCommentsAtom);
  const root = useStore(store, (s) => s.root);

  const segments: Segment[] = [];

  let current = root;
  let path: number[] = [];

  while (current.children.length > 0) {
    const child = current.children[0];
    const childPath = [...path, 0];
    const moveNumber = Math.ceil(child.halfMoves / 2);
    const move = { node: child, nodePath: childPath };
    const previous = segments.at(-1);

    // A comment or a variation after White interrupts the row. In that case
    // Black resumes on a fresh row with the same move number.
    if (child.halfMoves % 2 === 1) {
      segments.push({ type: "row", moveNumber, white: move });
    } else if (previous?.type === "row" && previous.moveNumber === moveNumber) {
      previous.black = move;
    } else {
      segments.push({ type: "row", moveNumber, black: move });
    }

    if (showComments && child.comment) {
      segments.push({ type: "comment", comment: child.comment });
    }
    if (showVariations && current.children.length > 1) {
      segments.push({ type: "variations", parent: current, parentPath: path });
    }
    current = child;
    path = childPath;
  }

  return (
    <Table layout="fixed">
      <Table.Tbody>
        {segments.map((seg, idx) => {
          if (seg.type === "comment") {
            return (
              <tr key={`comment-${idx}`}>
                <td colSpan={3}>
                  <Box pl="sm" pt="xs">
                    <Comment comment={seg.comment} />
                  </Box>
                </td>
              </tr>
            );
          }

          if (seg.type === "variations") {
            return (
              <tr key={`var-${seg.parent.fen}`}>
                <td colSpan={3} className={styles.variationCell}>
                  <VariationGroup
                    parent={seg.parent}
                    startIndex={1}
                    parentPath={seg.parentPath}
                    targetRef={targetRef}
                  />
                </td>
              </tr>
            );
          }

          const placeholder = (
            <Text c="dimmed" px="xs" py={5}>
              ...
            </Text>
          );
          return (
            <Table.Tr key={`row-${idx}`}>
              <Table.Td className={styles.moveTableMoveNumber}>{seg.moveNumber}</Table.Td>
              <Table.Td className={styles.moveTableCell}>
                {seg.white ? (
                  <NotationMove {...seg.white} targetRef={targetRef} tableLayout />
                ) : (
                  placeholder
                )}
              </Table.Td>
              <Table.Td className={styles.moveTableCell}>
                {seg.black ? (
                  <NotationMove {...seg.black} targetRef={targetRef} tableLayout />
                ) : seg.white?.node.children.length ? (
                  placeholder
                ) : null}
              </Table.Td>
            </Table.Tr>
          );
        })}
      </Table.Tbody>
    </Table>
  );
});

export default memo(GameNotation);
