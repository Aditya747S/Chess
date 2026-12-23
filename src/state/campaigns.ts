import { atom } from "jotai";
import { atomWithStorage } from "jotai/utils";
import type { CampaignId, CampaignProgress, WashQueue } from "@/utils/campaigns";

/** Per-node progress of every campaign, persisted in localStorage. */
export const campaignProgressAtom = atomWithStorage<CampaignProgress>(
  "campaign-progress-v1",
  {},
  undefined,
  { getOnInit: true },
);

/** Positions queued for the washing machine (errored in any campaign). */
export const washQueueAtom = atomWithStorage<WashQueue>("campaign-wash-queue-v1", [], undefined, {
  getOnInit: true,
});

/** Campaign selected in the window. */
export const campaignSelectedAtom = atom<CampaignId>("map");

/** Node opened in the task runner, or null for the campaign view. */
export const campaignNodeAtom = atom<string | null>(null);
