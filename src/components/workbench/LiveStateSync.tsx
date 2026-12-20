import { useAtomValue, useSetAtom } from "jotai";
import { useContext, useEffect } from "react";
import useSWRImmutable from "swr/immutable";
import { useStore } from "zustand";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { enginesAtom } from "@/state/atoms";
import {
  workbenchActiveEngineAtom,
  workbenchLiveClocksAtom,
  workbenchOpeningAtom,
  workbenchScoreAtom,
  workbenchTimeControlAtom,
} from "@/state/workbench";
import { getOpening, getVariationLine } from "@/utils/chess";
import { positionFromFen } from "@/utils/chessops";
import { getClockInfo } from "@/utils/clock";
import { formatScore } from "@/utils/score";

interface LiveStateSyncProps {
  manageClocks?: boolean;
}

export function LiveStateSync({ manageClocks = true }: LiveStateSyncProps) {
  const store = useContext(TreeStateContext)!;
  const root = useStore(store, (s) => s.root);
  const position = useStore(store, (s) => s.position);
  const headers = useStore(store, (s) => s.headers);
  const currentNode = useStore(store, (s) => s.currentNode());

  const engines = useAtomValue(enginesAtom);
  const setOpening = useSetAtom(workbenchOpeningAtom);
  const setTimeControl = useSetAtom(workbenchTimeControlAtom);
  const setScore = useSetAtom(workbenchScoreAtom);
  const setActiveEngine = useSetAtom(workbenchActiveEngineAtom);
  const setLiveClocks = useSetAtom(workbenchLiveClocksAtom);
  const [pos] = positionFromFen(currentNode.fen, headers.variant);
  const turn = pos?.turn ?? "white";

  const lineKey = getVariationLine(root, position, false, headers.variant);
  const { data: openingName = "" } = useSWRImmutable(
    ["wb-opening", root.fen, ...lineKey],
    () => getOpening(root, position),
    { keepPreviousData: true },
  );

  useEffect(() => {
    setOpening(openingName);
  }, [openingName, setOpening]);

  useEffect(() => {
    const tc = headers.time_control || headers.white_time_control || "";
    setTimeControl(tc && tc !== "-" ? tc : "");
  }, [headers.time_control, headers.white_time_control, setTimeControl]);

  useEffect(() => {
    if (currentNode.score) {
      setScore(formatScore(currentNode.score.value));
    } else {
      setScore("");
    }
  }, [currentNode.score, setScore]);

  useEffect(() => {
    const loaded = engines?.find((e) => e.loaded);
    setActiveEngine(loaded?.name || "");
  }, [engines, setActiveEngine]);

  const clockInfo = getClockInfo({
    headers,
    root,
    currentClock: currentNode.clock,
    pos,
    position,
  });

  useEffect(() => {
    if (!manageClocks) return;
    setLiveClocks({
      whiteTime: clockInfo.white.value ?? null,
      blackTime: clockInfo.black.value ?? null,
      turn,
      isPlaying: false,
    });
  }, [manageClocks, clockInfo.white.value, clockInfo.black.value, turn, setLiveClocks]);

  return null;
}

export default LiveStateSync;
