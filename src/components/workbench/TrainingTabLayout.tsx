import { useElementSize } from "@mantine/hooks";
import { useTranslation } from "react-i18next";
import {
  useState,
  type ButtonHTMLAttributes,
  type MouseEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import classes from "./TrainingTabLayout.module.css";

const BOARD_GAP = 12;
const STACK_BREAKPOINT = 760;
const RAIL_MIN = 280;
const RAIL_MAX = 560;
const RAIL_DEFAULT = 340;
const RAIL_STORAGE_KEY = "training-rail-width";

function clampRail(value: number): number {
  return Math.max(RAIL_MIN, Math.min(RAIL_MAX, Math.round(value)));
}

function readRailWidth(): number {
  if (typeof localStorage === "undefined") return RAIL_DEFAULT;
  const stored = Number(localStorage.getItem(RAIL_STORAGE_KEY));
  return Number.isFinite(stored) && stored > 0 ? clampRail(stored) : RAIL_DEFAULT;
}

/**
 * Board workspace for training tabs: the board area takes the leftover space
 * and the control panel keeps a readable min/max width. Both panes shrink to
 * zero so nothing overflows the tab, and the board is sized from the measured
 * area (the same ResizeObserver-driven approach as the play tab).
 */
export function TrainingTabLayout({
  board,
  secondaryBoard,
  header,
  children,
}: {
  board: ReactNode;
  secondaryBoard?: ReactNode;
  header?: ReactNode;
  children: ReactNode;
}) {
  const { ref, width, height } = useElementSize();
  const [railWidth, setRailWidth] = useState(readRailWidth);
  const twoBoards = secondaryBoard != null;
  const stacked = width > 0 && width < STACK_BREAKPOINT;

  const startRailDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (stacked) return;
    event.preventDefault();
    const startX = event.clientX;
    const startWidth = railWidth;
    let next = startWidth;
    const onMove = (moveEvent: PointerEvent) => {
      next = clampRail(startWidth - (moveEvent.clientX - startX));
      setRailWidth(next);
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      try {
        localStorage.setItem(RAIL_STORAGE_KEY, String(next));
      } catch {
        // Storage can be unavailable; the width still applies for this session.
      }
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  let boardSize = 0;
  if (width > 0 && height > 0) {
    if (!twoBoards) {
      boardSize = Math.min(width, height);
    } else if (stacked) {
      boardSize = Math.max(0, Math.min(width, (height - BOARD_GAP) / 2));
    } else {
      boardSize = Math.max(0, Math.min((width - BOARD_GAP) / 2, height));
    }
  }

  const boardStyle = {
    width: boardSize,
    height: boardSize,
    opacity: boardSize > 0 ? 1 : 0,
  };

  return (
    <div className={classes.root}>
      {header != null && <div className={classes.header}>{header}</div>}
      <div className={classes.body}>
        <div className={classes.boardArea} ref={ref}>
          <div className={stacked && twoBoards ? classes.boardsStacked : classes.boards}>
            <div className={classes.boardCell} style={boardStyle}>
              {board}
            </div>
            {twoBoards && (
              <div className={classes.boardCell} style={boardStyle}>
                {secondaryBoard}
              </div>
            )}
          </div>
        </div>
        <div
          className={classes.railHandle}
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize panel"
          onPointerDown={startRailDrag}
        />
        <div
          className={classes.side}
          style={stacked ? undefined : { flex: `0 0 ${railWidth}px`, width: railWidth }}
        >
          {children}
        </div>
      </div>
    </div>
  );
}

/** Fills its square board cell and anchors overlays such as promotion pickers. */
export function TrainingBoard({
  children,
  onContextMenu,
}: {
  children: ReactNode;
  onContextMenu?: (event: MouseEvent<HTMLDivElement>) => void;
}) {
  return (
    <div className={classes.boardSurface} onContextMenu={onContextMenu}>
      {children}
    </div>
  );
}

/** Scrollable full-bleed page for the training menus that have no board yet. */
export function TrainingPage({ children }: { children: ReactNode }) {
  return <div className={classes.page}>{children}</div>;
}

// ---------------------------------------------------------------- vocabulary

/** Compact 42px control strip that sits above a board or a menu page. */
export function TrainingToolbar({ children, end }: { children: ReactNode; end?: ReactNode }) {
  return (
    <div className={classes.toolbar} role="toolbar">
      <div className={classes.toolbarGroup}>{children}</div>
      {end != null && (
        <>
          <span className={classes.toolbarSpacer} />
          <div className={classes.toolbarGroup}>{end}</div>
        </>
      )}
    </div>
  );
}

/** A rail section with a small uppercase header and optional header action. */
export function TrainingSection({
  title,
  icon,
  action,
  children,
}: {
  title: ReactNode;
  icon?: ReactNode;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className={classes.section}>
      <div className={classes.sectionHead}>
        <span className={classes.sectionTitle}>
          {icon}
          {title}
        </span>
        {action != null && <span className={classes.sectionAction}>{action}</span>}
      </div>
      <div className={classes.sectionBody}>{children}</div>
    </section>
  );
}

/**
 * Rail section whose body scrolls on its own, so the status and actions above it
 * stay reachable while a long list is browsed.
 */
export function TrainingListSection({
  title,
  action,
  toolbar,
  children,
}: {
  title: ReactNode;
  action?: ReactNode;
  toolbar?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className={`${classes.section} ${classes.scrollSection}`}>
      <div className={classes.sectionHead}>
        <span className={classes.sectionTitle}>{title}</span>
        {action != null && <span className={classes.sectionAction}>{action}</span>}
      </div>
      {toolbar != null && <div className={classes.sectionToolbar}>{toolbar}</div>}
      <div className={classes.scrollBody}>{children}</div>
    </section>
  );
}

/** Two-column grid of compact label/value pairs with tabular numbers. */
export function TrainingStats({ children }: { children: ReactNode }) {
  return <div className={classes.stats}>{children}</div>;
}

export function TrainingStat({
  label,
  value,
  title,
}: {
  label: ReactNode;
  value: ReactNode;
  title?: string;
}) {
  return (
    <div className={classes.stat} title={title}>
      <span className={classes.statLabel}>{label}</span>
      <span className={classes.statValue}>{value}</span>
    </div>
  );
}

/** Compact button used across training surfaces. */
export function TrainingButton({
  variant = "ghost",
  icon,
  children,
  className,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "ghost" | "default" | "primary" | "soft";
  icon?: ReactNode;
}) {
  return (
    <button
      type="button"
      className={className ? `${classes.button} ${className}` : classes.button}
      data-variant={variant}
      {...rest}
    >
      {icon != null && <span className={classes.buttonIcon}>{icon}</span>}
      {children}
    </button>
  );
}

/** Small non-interactive pill for counts, results and state words. */
export function TrainingTag({
  children,
  tone = "neutral",
  title,
}: {
  children: ReactNode;
  tone?: "neutral" | "accent" | "success" | "warn" | "danger";
  title?: string;
}) {
  return (
    <span className={classes.tag} data-tone={tone} title={title}>
      {children}
    </span>
  );
}

/** Segmented control with the app's compact proportions. */
export function TrainingSegmented({
  value,
  onChange,
  options,
  ariaLabel,
  wrap = false,
}: {
  value: string;
  onChange: (value: string) => void;
  options: { value: string; label?: ReactNode; icon?: ReactNode; title?: string }[];
  ariaLabel: string;
  wrap?: boolean;
}) {
  return (
    <div
      className={classes.segmented}
      role="group"
      aria-label={ariaLabel}
      data-wrap={wrap || undefined}
    >
      {options.map((option) => {
        const active = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            className={classes.segment}
            data-active={active || undefined}
            aria-pressed={active}
            aria-label={option.label == null ? option.title : undefined}
            title={option.title}
            onClick={() => onChange(option.value)}
          >
            {option.icon}
            {option.label}
          </button>
        );
      })}
    </div>
  );
}

/**
 * Compact list row. Renders a button when `onClick` is set and a plain row
 * otherwise, so non-interactive rows can still hold their own controls.
 */
export function TrainingRow({
  label,
  meta,
  icon,
  leading,
  onClick,
  disabled = false,
  active = false,
  done = false,
  title,
}: {
  label: ReactNode;
  meta?: ReactNode;
  icon?: ReactNode;
  leading?: ReactNode;
  onClick?: () => void;
  disabled?: boolean;
  active?: boolean;
  done?: boolean;
  title?: string;
}) {
  const content = (
    <>
      {icon != null && <span className={classes.rowIcon}>{icon}</span>}
      {leading}
      <span className={classes.rowLabel}>{label}</span>
      {meta != null && <span className={classes.rowMeta}>{meta}</span>}
    </>
  );
  const state = {
    "data-active": active || undefined,
    "data-done": done || undefined,
    title,
  };

  if (onClick) {
    return (
      <button
        type="button"
        className={classes.row}
        onClick={onClick}
        disabled={disabled}
        {...state}
      >
        {content}
      </button>
    );
  }

  return (
    <div className={classes.row} {...state}>
      {content}
    </div>
  );
}

/** Compact tile used for level grids and campaign switchers. */
export function TrainingTile({
  icon,
  label,
  meta,
  active,
  locked,
  progress,
  onClick,
  title,
  ariaLabel,
}: {
  icon?: ReactNode;
  label: ReactNode;
  meta?: ReactNode;
  active?: boolean;
  locked?: boolean;
  progress?: number;
  onClick?: () => void;
  title?: string;
  ariaLabel?: string;
}) {
  return (
    <button
      type="button"
      className={classes.tile}
      data-active={active || undefined}
      data-locked={locked || undefined}
      onClick={onClick}
      disabled={locked}
      title={title}
      aria-label={ariaLabel}
    >
      {icon != null && <span className={classes.tileIcon}>{icon}</span>}
      <span className={classes.tileLabel}>{label}</span>
      {meta != null && <span className={classes.tileMeta}>{meta}</span>}
      {progress !== undefined && <TrainingProgress value={progress} label={title} />}
    </button>
  );
}

export function TrainingTiles({
  children,
  dense = false,
}: {
  children: ReactNode;
  dense?: boolean;
}) {
  return (
    <div className={classes.tiles} data-dense={dense || undefined}>
      {children}
    </div>
  );
}

/** Two-column menu layout: primary browser on the left, detail on the right. */
export function TrainingSplit({ children, aside }: { children: ReactNode; aside: ReactNode }) {
  return (
    <div className={classes.split}>
      <div className={classes.splitMain}>{children}</div>
      <div className={classes.splitAside}>{aside}</div>
    </div>
  );
}

/** Short inline heading with optional icon, subtitle and trailing action. */
export function TrainingHeading({
  icon,
  title,
  subtitle,
  action,
}: {
  icon?: ReactNode;
  title: ReactNode;
  subtitle?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className={classes.heading}>
      {icon != null && <span className={classes.headingIcon}>{icon}</span>}
      <span className={classes.headingText}>
        <span className={classes.headingTitle}>{title}</span>
        {subtitle != null && <span className={classes.headingSubtitle}>{subtitle}</span>}
      </span>
      {action != null && <span className={classes.headingAction}>{action}</span>}
    </div>
  );
}

/** Muted (or semantic) line of copy inside a rail or page section. */
export function TrainingNote({
  children,
  tone = "muted",
  icon,
}: {
  children: ReactNode;
  tone?: "muted" | "success" | "warn" | "danger";
  icon?: ReactNode;
}) {
  return (
    <div className={classes.note} data-tone={tone}>
      {icon != null && <span className={classes.noteIcon}>{icon}</span>}
      <span>{children}</span>
    </div>
  );
}

/** Wrapping row for a group of compact actions. */
export function TrainingActions({ children }: { children: ReactNode }) {
  return <div className={classes.actions}>{children}</div>;
}

export function TrainingProgress({ value, label }: { value: number; label?: string }) {
  const clamped = Math.max(0, Math.min(100, Math.round(value)));
  return (
    <span
      className={classes.progress}
      role="progressbar"
      aria-valuenow={clamped}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-label={label}
    >
      <span className={classes.progressFill} style={{ width: `${clamped}%` }} />
    </span>
  );
}

export function TrainingEmpty({
  icon,
  title,
  children,
}: {
  icon?: ReactNode;
  title: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className={classes.empty}>
      {icon != null && <span className={classes.emptyIcon}>{icon}</span>}
      <span className={classes.emptyTitle}>{title}</span>
      {children != null && <span className={classes.emptyText}>{children}</span>}
    </div>
  );
}

/** Shown when a training tab has no drill config (for example after a reload). */
export function TrainingConfigMissing({ icon }: { icon?: ReactNode }) {
  const { t } = useTranslation();
  return (
    <TrainingPage>
      <TrainingEmpty
        icon={icon}
        title={t("Training.OpenFromTraining", "Open from Training to choose a drill")}
      />
    </TrainingPage>
  );
}

/** Quiet loading placeholder made of pulsing rows instead of a spinner. */
export function TrainingSkeleton({ rows = 4, label }: { rows?: number; label: string }) {
  return (
    <div className={classes.skeleton} role="status" aria-label={label}>
      {Array.from({ length: rows }, (_, index) => (
        <div key={index} className={classes.skeletonRow} />
      ))}
    </div>
  );
}
