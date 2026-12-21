import { useAtomValue } from "jotai";
import { IconCpu, IconUser } from "@tabler/icons-react";
import { type ContextType, useContext, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import {
  clockStyleAtom,
  showClockDockAtom,
  workbenchLiveClocksAtom,
} from "@/state/workbench";
import { currentPlayersAtom } from "@/state/atoms";
import { ClockFace } from "./ClockFace";
import classes from "./ClocksDock.module.css";

function ClocksDockInner({ orientation }: { orientation: "white" | "black" }) {
  const { t } = useTranslation();
  const showClocks = useAtomValue(showClockDockAtom);
  const clockStyle = useAtomValue(clockStyleAtom);
  const { whiteTime, blackTime, turn, isPlaying } = useAtomValue(workbenchLiveClocksAtom);
  const players = useAtomValue(currentPlayersAtom);

  const [moveTimes, setMoveTimes] = useState<{ white: number; black: number }>({
    white: 0,
    black: 0,
  });

  useEffect(() => {
    if (!isPlaying) {
      setMoveTimes({ white: 0, black: 0 });
      return;
    }
    setMoveTimes((prev) => ({
      white: turn === "white" ? 0 : prev.white,
      black: turn === "black" ? 0 : prev.black,
    }));
    const timer = window.setInterval(() => {
      setMoveTimes((prev) => ({
        white: turn === "white" ? prev.white + 1 : prev.white,
        black: turn === "black" ? prev.black + 1 : prev.black,
      }));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [turn, isPlaying]);

  if (!showClocks) return null;

  const playerIcon = (player: typeof players.white, side: "White" | "Black") => {
    const isEngine = player.type === "engine";
    const sideLabel = side === "White" ? t("Common.White") : t("Common.Black");
    const label = isEngine ? player.engine?.name || t("Common.Engine") : player.name || sideLabel;
    const markClass = side === "White" ? classes.whiteSide : classes.blackSide;
    return (
      <span
        style={{
          display: "inline-flex",
          alignItems: "center",
          gap: 3,
        }}
        title={`${sideLabel}: ${label}`}
      >
        <span className={`${classes.sideMark} ${markClass}`} />
        {isEngine ? (
          <IconCpu size={14} aria-label={t("Workbench.SideEngine", { side: sideLabel, name: label })} />
        ) : (
          <IconUser size={14} aria-label={t("Workbench.SidePlayer", { side: sideLabel, name: label })} />
        )}
      </span>
    );
  };

  return (
    <section className={classes.clocksWrap} data-clock-style={clockStyle} aria-label={t("Workbench.Clocks")}>
      <div className={classes.body}>
        <ClockFace
          style={clockStyle}
          whiteTime={whiteTime}
          blackTime={blackTime}
          whiteMoveTime={moveTimes.white}
          blackMoveTime={moveTimes.black}
          turn={turn}
          orientation={orientation}
          whiteIcon={playerIcon(players.white, "White")}
          blackIcon={playerIcon(players.black, "Black")}
        />
      </div>
    </section>
  );
}

function ClocksDockConnected({ store }: { store: NonNullable<ContextType<typeof TreeStateContext>> }) {
  const orientation = useStore(store, (s) => (s.headers.orientation === "black" ? "black" : "white"));
  return <ClocksDockInner orientation={orientation} />;
}

export function ClocksDock() {
  const store = useContext(TreeStateContext);
  if (!store) return <ClocksDockInner orientation="white" />;
  return <ClocksDockConnected store={store} />;
}

export default ClocksDock;
