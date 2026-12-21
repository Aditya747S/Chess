import type { ClockStyle } from "@/state/workbench";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import classes from "./ClocksDock.module.css";

export function formatClock(seconds: number | null): string {
  const total = Math.max(0, Math.floor(seconds ?? 0));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  return `${hours}:${String(minutes).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

export function ClockFace({
  style,
  whiteTime,
  blackTime,
  whiteMoveTime = 0,
  blackMoveTime = 0,
  turn,
  orientation = "white",
  whiteIcon,
  blackIcon,
  preview = false,
}: {
  style: ClockStyle;
  whiteTime: number | null;
  blackTime: number | null;
  whiteMoveTime?: number;
  blackMoveTime?: number;
  turn: "white" | "black";
  orientation?: "white" | "black";
  whiteIcon?: ReactNode;
  blackIcon?: ReactNode;
  preview?: boolean;
}) {
  const { t } = useTranslation();
  const whiteActive = turn === "white";
  const blackActive = turn === "black";

  if (style === "vertical") {
    // Sync top/bottom with board orientation:
    // orientation="white" -> Black on top, White on bottom
    // orientation="black" -> White on top, Black on bottom
    const topSide = orientation === "white" ? "black" : "white";
    const bottomSide = orientation === "white" ? "white" : "black";

    const sideData = {
      white: {
        label: t("Common.White"),
        time: whiteTime,
        active: whiteActive,
        icon: whiteIcon ?? <span className={`${classes.sideMark} ${classes.whiteSide}`} />,
      },
      black: {
        label: t("Common.Black"),
        time: blackTime,
        active: blackActive,
        icon: blackIcon ?? <span className={`${classes.sideMark} ${classes.blackSide}`} />,
      },
    };

    const top = sideData[topSide];
    const bottom = sideData[bottomSide];

    if (preview) {
      return (
        <div className={classes.verticalPreview}>
          <div className={classes.verticalPreviewCard} data-active={top.active || undefined}>
            <span className={classes.verticalPreviewIcon}>{top.icon}</span>
            <span className={classes.verticalPreviewTime}>{formatClock(top.time)}</span>
          </div>
          <div className={classes.verticalPreviewCard} data-active={bottom.active || undefined}>
            <span className={classes.verticalPreviewTime}>{formatClock(bottom.time)}</span>
            <span className={classes.verticalPreviewIcon}>{bottom.icon}</span>
          </div>
        </div>
      );
    }

    return (
      <div className={classes.verticalClockColumn}>
        <span
          className={classes.verticalPlayerIcon}
          data-active={top.active || undefined}
          title={top.label}
        >
          {top.icon}
        </span>
        <span className={`${classes.verticalTime} ${top.active ? classes.clockActive : ""}`}>
          {formatClock(top.time)}
        </span>
        <span className={`${classes.verticalTime} ${bottom.active ? classes.clockActive : ""}`}>
          {formatClock(bottom.time)}
        </span>
        <span
          className={classes.verticalPlayerIcon}
          data-active={bottom.active || undefined}
          title={bottom.label}
        >
          {bottom.icon}
        </span>
      </div>
    );
  }

  if (style === "minimal") {
    return (
      <div className={classes.minimalGrid} style={preview ? { gap: 5 } : undefined}>
        <div
          className={classes.minimalCard}
          data-active={whiteActive || undefined}
          style={preview ? { padding: "4px 6px" } : undefined}
        >
          <span className={classes.minimalHeader} style={preview ? { fontSize: "0.55rem" } : undefined}>
            {whiteIcon ?? <span className={`${classes.sideMark} ${classes.whiteSide}`} />}
            <span>{t("Common.White")}</span>
          </span>
          <span className={classes.minimalTime} style={preview ? { fontSize: "0.75rem" } : undefined}>
            {formatClock(whiteTime)}
          </span>
        </div>
        <div
          className={classes.minimalCard}
          data-active={blackActive || undefined}
          style={preview ? { padding: "4px 6px" } : undefined}
        >
          <span className={classes.minimalHeader} style={preview ? { fontSize: "0.55rem" } : undefined}>
            {blackIcon ?? <span className={`${classes.sideMark} ${classes.blackSide}`} />}
            <span>{t("Common.Black")}</span>
          </span>
          <span className={classes.minimalTime} style={preview ? { fontSize: "0.75rem" } : undefined}>
            {formatClock(blackTime)}
          </span>
        </div>
      </div>
    );
  }

  if (style === "dual-digital") {
    return (
      <div className={classes.dualWrap} style={preview ? { width: "100%" } : undefined}>
        <div className={classes.dualRow} data-active={whiteActive || undefined}>
          <span className={classes.playerIcon} title={t("Common.White")}>
            {whiteIcon ?? <span className={`${classes.sideMark} ${classes.whiteSide}`} />}
          </span>
          <div className={classes.dualGrid}>
            <span
              className={classes.dualLcd}
              data-active={whiteActive || undefined}
              style={preview ? { height: 19, fontSize: "0.68rem" } : undefined}
            >
              {formatClock(whiteTime)}
            </span>
            <span
              className={classes.dualLcd}
              data-active={blackActive || undefined}
              style={preview ? { height: 19, fontSize: "0.68rem" } : undefined}
            >
              {formatClock(blackTime)}
            </span>
          </div>
          <span className={classes.playerIcon} title={t("Common.Black")}>
            {blackIcon ?? <span className={`${classes.sideMark} ${classes.blackSide}`} />}
          </span>
        </div>
        <div className={classes.dualRow} data-active={blackActive || undefined}>
          <span className={classes.playerIcon} style={{ visibility: "hidden" }} />
          <div className={classes.dualGrid}>
            <span
              className={`${classes.dualLcd} ${classes.dualLcdSub}`}
              data-active={whiteActive || undefined}
              style={preview ? { height: 15, fontSize: "0.6rem" } : undefined}
            >
              {formatClock(whiteMoveTime)}
            </span>
            <span
              className={`${classes.dualLcd} ${classes.dualLcdSub}`}
              data-active={blackActive || undefined}
              style={preview ? { height: 15, fontSize: "0.6rem" } : undefined}
            >
              {formatClock(blackMoveTime)}
            </span>
          </div>
          <span className={classes.playerIcon} style={{ visibility: "hidden" }} />
        </div>
      </div>
    );
  }

  // Default: "digital" single-row LCD
  return (
    <div className={classes.digitalRow} style={preview ? { width: "100%" } : undefined}>
      <div className={classes.clockSide} data-active={whiteActive || undefined}>
        <span className={classes.playerIcon} title={t("Common.White")}>
          {whiteIcon ?? <span className={`${classes.sideMark} ${classes.whiteSide}`} />}
        </span>
        <span
          className={classes.lcd}
          data-active={whiteActive || undefined}
          style={preview ? { height: 24, maxWidth: "none", fontSize: "0.72rem" } : undefined}
        >
          {formatClock(whiteTime)}
        </span>
      </div>
      <div className={classes.clockSide} data-active={blackActive || undefined}>
        <span className={classes.playerIcon} title={t("Common.Black")}>
          {blackIcon ?? <span className={`${classes.sideMark} ${classes.blackSide}`} />}
        </span>
        <span
          className={classes.lcd}
          data-active={blackActive || undefined}
          style={preview ? { height: 24, maxWidth: "none", fontSize: "0.72rem" } : undefined}
        >
          {formatClock(blackTime)}
        </span>
      </div>
    </div>
  );
}
