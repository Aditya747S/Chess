import { Button, Group, Slider, Text } from "@mantine/core";
import { useAtom } from "jotai";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { fontSizeAtom } from "@/state/atoms";

function snapToFive(value: number, threshold = 1): number {
  const nearest = Math.round(value / 5) * 5;
  return Math.abs(value - nearest) <= threshold ? nearest : value;
}

export default function FontSizeSlider() {
  const { t } = useTranslation();
  const [fontSize, setFontSize] = useAtom(fontSizeAtom);
  const [draft, setDraft] = useState<number | null>(null);
  const displayValue = Math.min(150, Math.max(70, draft ?? fontSize));

  return (
    <Group gap="sm" wrap="nowrap" align="center" style={{ flexShrink: 0 }}>
      <Slider
        min={70}
        max={150}
        step={1}
        size="md"
        thumbSize={16}
        value={displayValue}
        w="14rem"
        label={null}
        onChange={(value) => {
          // Preview only the label while dragging; resizing the document here
          // reflows the whole app on every tick.
          setDraft(snapToFive(value));
        }}
        onChangeEnd={(value) => {
          const snapped = snapToFive(value);
          setDraft(null);
          setFontSize(snapped);
        }}
      />
      <Text size="sm" fw={600} w={42} ta="right" style={{ fontVariantNumeric: "tabular-nums" }}>
        {displayValue}%
      </Text>
      {fontSize !== 100 && (
        <Button
          size="compact-xs"
          variant="default"
          onClick={() => {
            setDraft(null);
            setFontSize(100);
          }}
        >
          {t("Common.Reset")}
        </Button>
      )}
    </Group>
  );
}
