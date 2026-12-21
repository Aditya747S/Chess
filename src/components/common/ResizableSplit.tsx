import {
  Children,
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
  useRef,
  useState,
} from "react";

const STORAGE_PREFIX = "ag-split:";

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

/**
 * Two side-by-side panes with a draggable divider. With a storageKey the width
 * ratio is remembered across restarts. A single child simply fills the space.
 */
export function ResizableSplit({
  children,
  storageKey,
  defaultPercent = 50,
  minPercent = 15,
  maxPercent = 85,
  style,
}: {
  children: ReactNode;
  storageKey?: string;
  defaultPercent?: number;
  minPercent?: number;
  maxPercent?: number;
  style?: CSSProperties;
}) {
  const items = Children.toArray(children);
  const containerRef = useRef<HTMLDivElement>(null);
  const [percent, setPercent] = useState(() => {
    if (!storageKey) return defaultPercent;
    const saved = Number(localStorage.getItem(STORAGE_PREFIX + storageKey));
    return Number.isFinite(saved) && saved > 0
      ? clamp(saved, minPercent, maxPercent)
      : defaultPercent;
  });
  const percentRef = useRef(percent);
  const draggingRef = useRef(false);

  const apply = (next: number) => {
    percentRef.current = next;
    containerRef.current?.style.setProperty("--split-percent", `${next}%`);
  };

  const commit = () => {
    setPercent(percentRef.current);
    if (storageKey) {
      localStorage.setItem(STORAGE_PREFIX + storageKey, String(Math.round(percentRef.current)));
    }
  };

  const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    draggingRef.current = true;
    event.currentTarget.setPointerCapture(event.pointerId);
    event.preventDefault();
  };

  const onPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current || !containerRef.current) return;
    const rect = containerRef.current.getBoundingClientRect();
    if (rect.width === 0) return;
    apply(clamp(((event.clientX - rect.left) / rect.width) * 100, minPercent, maxPercent));
  };

  const onPointerUp = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    event.currentTarget.releasePointerCapture(event.pointerId);
    commit();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 10 : 2;
    let next: number | null = null;
    if (event.key === "ArrowLeft") next = percentRef.current - step;
    else if (event.key === "ArrowRight") next = percentRef.current + step;
    else if (event.key === "Home") next = minPercent;
    else if (event.key === "End") next = maxPercent;
    if (next === null) return;
    event.preventDefault();
    apply(clamp(next, minPercent, maxPercent));
    commit();
  };

  const single = items.length < 2;
  const paneStyle: CSSProperties = {
    display: "flex",
    flexDirection: "column",
    minWidth: 0,
    overflow: "hidden",
  };

  return (
    <div
      ref={containerRef}
      style={
        {
          display: "flex",
          minWidth: 0,
          minHeight: 0,
          overflow: "hidden",
          "--split-percent": `${percent}%`,
          ...style,
        } as CSSProperties
      }
    >
      <div style={{ ...paneStyle, flex: single ? 1 : "0 0 var(--split-percent)" }}>{items[0]}</div>
      {!single && (
        <>
          <div
            role="separator"
            aria-orientation="vertical"
            aria-valuenow={Math.round(percent)}
            aria-valuemin={minPercent}
            aria-valuemax={maxPercent}
            tabIndex={0}
            onPointerDown={onPointerDown}
            onPointerMove={onPointerMove}
            onPointerUp={onPointerUp}
            onPointerCancel={onPointerUp}
            onKeyDown={onKeyDown}
            style={{
              flex: "0 0 8px",
              cursor: "col-resize",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              touchAction: "none",
            }}
          >
            <div
              style={{
                width: 2,
                height: "100%",
                borderRadius: 1,
                background: "var(--ui-border, #8884)",
              }}
            />
          </div>
          <div style={{ ...paneStyle, flex: 1 }}>{items[1]}</div>
        </>
      )}
    </div>
  );
}
