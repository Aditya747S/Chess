import { Box, Button, Checkbox, CopyButton, Group, Stack, Text, Textarea } from "@mantine/core";
import { IconCheck, IconCopy } from "@tabler/icons-react";
import deepEqual from "fast-deep-equal";
import { useAtom } from "jotai";
import { useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useStore } from "zustand";
import { TreeStateContext } from "@/components/common/TreeStateContext";
import { currentPgnOptionsAtom } from "@/state/atoms";
import { getPGN, parsePGN } from "@/utils/chess";

function PgnInput() {
  const store = useContext(TreeStateContext)!;
  const root = useStore(store, (s) => s.root);
  const headers = useStore(store, (s) => s.headers);
  const setState = useStore(store, (s) => s.setState);
  const [options, setOptions] = useAtom(currentPgnOptionsAtom);
  const { t } = useTranslation();

  const realPGN = useMemo(
    () =>
      getPGN(root, {
        headers: headers,
        glyphs: true,
        comments: true,
        variations: true,
        extraMarkups: true,
      }),
    [root, headers],
  );

  const pgn = useMemo(
    () =>
      getPGN(root, {
        headers: headers,
        glyphs: options.glyphs,
        comments: options.comments,
        variations: options.variations,
        extraMarkups: options.extraMarkups,
      }),
    [root, headers, options],
  );

  const [tmp, setTmp] = useState(pgn);

  useEffect(() => {
    setTmp(pgn);
  }, [pgn]);

  const controls = (
    <>
      <Group justify="space-between" align="center" wrap="nowrap">
        <Text fw="bold">PGN</Text>
        <CopyButton value={tmp} timeout={2000}>
          {({ copied, copy }) => (
            <Button
              size="xs"
              variant="light"
              color={copied ? "teal" : "blue"}
              leftSection={copied ? <IconCheck size={14} /> : <IconCopy size={14} />}
              onClick={copy}
            >
              {copied ? t("Common.Copied") : t("PgnInput.CopyPGN")}
            </Button>
          )}
        </CopyButton>
      </Group>
      <Group my="sm">
        <Checkbox
          label={t("PgnInput.Comments")}
          size="xs"
          checked={options.comments}
          onChange={() => setOptions({ ...options, comments: !options.comments })}
        />
        <Checkbox
          label={t("PgnInput.Glyphs")}
          size="xs"
          checked={options.glyphs}
          onChange={() => setOptions({ ...options, glyphs: !options.glyphs })}
        />
        <Checkbox
          label={t("PgnInput.Variations")}
          size="xs"
          checked={options.variations}
          onChange={() => setOptions({ ...options, variations: !options.variations })}
        />
        <Checkbox
          label={t("PgnInput.ExtraMarkups")}
          size="xs"
          checked={options.extraMarkups}
          onChange={() => setOptions({ ...options, extraMarkups: !options.extraMarkups })}
        />
      </Group>
    </>
  );

  async function updatePgn() {
    const tree = await parsePGN(tmp);
    tree.dirty = true;
    tree.position = [];

    if (deepEqual(tree.root, root) && deepEqual(tree.headers, headers)) {
      setTmp(pgn);
    } else {
      setState(tree);
    }
  }

  const pgnArea = (
    <Box>
      <Textarea autosize value={tmp} onChange={(e) => setTmp(e.currentTarget.value)} />
      {realPGN !== tmp && (
        <Group justify="flex-end" mt="xs">
          <Button size="xs" onClick={() => updatePgn()}>
            {t("PgnInput.Update")}
          </Button>
        </Group>
      )}
    </Box>
  );

  return (
    <Stack gap={0}>
      {controls}
      {pgnArea}
    </Stack>
  );
}

export default PgnInput;
