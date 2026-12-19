import { Group, Slider, Text } from "@mantine/core";
import { useAtom } from "jotai";
import { useState } from "react";
import { soundVolumeAtom } from "@/state/atoms";
import { playSound } from "@/utils/sound";

function snapToFive(value: number, threshold = 1): number {
  const nearest = Math.round(value / 5) * 5;
  return Math.abs(value - nearest) <= threshold ? nearest : value;
}

export default function VolumeSlider() {
  const [volume, setVolume] = useAtom(soundVolumeAtom);
  const [draft, setDraft] = useState<number | null>(null);
  const displayValue = Math.min(100, Math.max(0, draft ?? Math.round(volume * 100)));

  return (
    <Group gap="sm" wrap="nowrap" align="center" style={{ flexShrink: 0 }}>
      <Slider
        min={0}
        max={100}
        step={1}
        size="md"
        thumbSize={16}
        w="14rem"
        label={null}
        value={displayValue}
        onChange={(value) => {
          setDraft(snapToFive(value));
        }}
        onChangeEnd={(value) => {
          const snapped = snapToFive(value);
          setDraft(null);
          setVolume(snapped / 100);
          playSound(false, false);
        }}
      />
      <Text size="sm" fw={600} w={42} ta="right" style={{ fontVariantNumeric: "tabular-nums" }}>
        {displayValue}%
      </Text>
    </Group>
  );
}
