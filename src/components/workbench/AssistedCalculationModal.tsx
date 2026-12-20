import type { DrawShape } from "@lichess-org/chessground/draw";
import { Button, Modal, ScrollArea } from "@mantine/core";
import { IconTargetArrow } from "@tabler/icons-react";
import { useAtomValue } from "jotai";
import { useEffect, useMemo, useState } from "react";
import type { BestMoves } from "@/bindings";
import { Chessground } from "@/chessground/Chessground";
import { activeTabAtom, engineMovesFamily, enginesAtom } from "@/state/atoms";
import { computeAssistedCalculation } from "@/utils/coach";
import classes from "./AssistedCalculationModal.module.css";

type MoveRating = "green" | "yellow" | "red";

const RATING_META: Record<MoveRating, { label: string }> = {
  green: { label: "Strong" },
  yellow: { label: "Playable" },
  red: { label: "Risky" },
};

export function AssistedCalculationModal({
  opened,
  fen,
  engineKey,
  variant,
  onClose,
}: {
  opened: boolean;
  fen: string;
  engineKey?: string;
  variant?: string | null;
  onClose: () => void;
}) {
  const [selectedSquare, setSelectedSquare] = useState<string | null>(null);
  const activeTab = useAtomValue(activeTabAtom);
  const engines = useAtomValue(enginesAtom);

  const primaryEngine = useMemo(
    () =>
      engines?.find((e) => e.type === "local" && e.loaded) ??
      engines?.find((e) => e.type === "local") ??
      null,
    [engines],
  );

  const engineMovesMap = useAtomValue(
    engineMovesFamily({
      tab: activeTab ?? "",
      engine: primaryEngine?.id ?? "",
    }),
  );

  const bestLines: BestMoves[] = useMemo(
    () => engineMovesMap.get(engineKey ?? `${fen}:`) ?? [],
    [engineMovesMap, engineKey, fen],
  );

  useEffect(() => {
    setSelectedSquare(null);
  }, [fen, opened]);

  const ratings = useMemo(
    () =>
      selectedSquare
        ? computeAssistedCalculation(fen, selectedSquare, bestLines, variant)
        : [],
    [fen, selectedSquare, bestLines, variant],
  );

  const autoShapes = useMemo<DrawShape[]>(() => {
    const shapes: DrawShape[] = [];
    if (selectedSquare) {
      shapes.push({ orig: selectedSquare as DrawShape["orig"], brush: "blue" });
    }
    for (const r of ratings) {
      shapes.push({
        orig: r.dest as DrawShape["orig"],
        brush: r.rating,
      });
    }
    return shapes;
  }, [selectedSquare, ratings]);

  const hasEngineLines = bestLines.length > 0;

  return (
    <Modal
      opened={opened}
      onClose={onClose}
      classNames={{
        content: classes.modalContent,
        header: classes.modalHeader,
        title: classes.modalTitle,
        body: classes.modalBody,
      }}
      title={
        <div className={classes.titleGroup}>
          <span className={classes.titleIcon} aria-hidden="true">
            <IconTargetArrow size={17} stroke={1.8} />
          </span>
          <div className={classes.titleCopy}>
            <span className={classes.titleText}>Assisted Calculation</span>
            <span className={classes.titleSubtitle}>
              Review candidate moves for a selected piece without revealing the full line.
            </span>
          </div>
        </div>
      }
      size={720}
      centered
      padding="lg"
    >
      <div className={classes.layout}>
        <section className={classes.boardColumn} aria-label="Position board">
          <div className={classes.boardFrame}>
            <Chessground
              fen={fen}
              viewOnly={false}
              coordinates
              movable={{ free: false }}
              drawable={{
                enabled: false,
                visible: true,
                autoShapes,
              }}
              events={{
                select: (key) => setSelectedSquare(key),
              }}
            />
          </div>

          <div className={classes.legend} aria-label="Move quality legend">
            {(["green", "yellow", "red"] as const).map((rating) => (
              <span key={rating} className={classes.legendItem} data-rating={rating}>
                <span className={classes.legendSwatch} aria-hidden="true" />
                {RATING_META[rating].label}
              </span>
            ))}
          </div>
        </section>

        <section className={classes.sidePanel} aria-label="Move assessment">
          <div className={classes.panelHeader}>
            <div className={classes.panelHeading}>
              <span className={classes.panelTitle}>
                {selectedSquare ? `Moves from ${selectedSquare}` : "Select a piece"}
              </span>
              <span className={classes.panelMeta}>
                {selectedSquare
                  ? `${ratings.length} legal ${
                      ratings.length === 1 ? "destination" : "destinations"
                    }`
                  : "Choose a piece for the side to move"}
              </span>
            </div>
            <span
              className={classes.sourceChip}
              data-engine={hasEngineLines || undefined}
              title={
                hasEngineLines
                  ? `${primaryEngine?.name ?? "Engine"} lines are available for this position`
                  : "No engine lines available; using positional move patterns"
              }
            >
              {hasEngineLines ? "Engine analysis" : "Positional estimate"}
            </span>
          </div>

          <ScrollArea className={classes.scrollArea} offsetScrollbars scrollbarSize={6}>
            {!selectedSquare ? (
              <div className={classes.emptyState}>
                <span className={classes.emptyIcon} aria-hidden="true">
                  <IconTargetArrow size={20} stroke={1.6} />
                </span>
                <span className={classes.emptyTitle}>Select a piece on the board</span>
                <span className={classes.emptyText}>
                  Its legal moves will be rated for tactical and positional quality. Click a
                  different piece to switch selection.
                </span>
              </div>
            ) : ratings.length === 0 ? (
              <div className={classes.emptyState}>
                <span className={classes.emptyTitle}>No legal moves available</span>
                <span className={classes.emptyText}>
                  The selected piece on {selectedSquare} has no legal destinations in this
                  position.
                </span>
              </div>
            ) : (
              <div className={classes.moveList}>
                {ratings.map((r) => {
                  const rating = r.rating as MoveRating;
                  return (
                    <div key={r.dest} className={classes.moveRow} data-rating={rating}>
                      <div className={classes.moveTop}>
                        <span className={classes.ratingDot} aria-hidden="true" />
                        <span className={classes.moveSan}>{r.san}</span>
                        <span className={classes.ratingLabel}>{RATING_META[rating].label}</span>
                      </div>
                      <div className={classes.reason}>{r.reason}</div>
                    </div>
                  );
                })}
              </div>
            )}
          </ScrollArea>
        </section>
      </div>

      <div className={classes.footer}>
        <span className={classes.footerHint}>
          Select another piece at any time to evaluate its moves.
        </span>
        <Button variant="default" size="xs" radius="xs" onClick={onClose}>
          Close
        </Button>
      </div>
    </Modal>
  );
}
