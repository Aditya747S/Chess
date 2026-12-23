import { useAtom } from "jotai";
import { useEffect } from "react";
import { minimizedCardsAtom } from "@/state/workbench";

/** Vertical offset for a floating minimized card, stacked above the others. */
export function useStackedCard(id: string, active: boolean): number {
  const [cards, setCards] = useAtom(minimizedCardsAtom);
  useEffect(() => {
    if (!active) return;
    setCards((prev) => (prev.includes(id) ? prev : [...prev, id]));
    return () => setCards((prev) => prev.filter((card) => card !== id));
  }, [active, id, setCards]);
  const index = active ? Math.max(0, cards.indexOf(id)) : 0;
  return 16 + index * 72;
}
