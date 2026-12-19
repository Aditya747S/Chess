import {
  Box,
  Combobox,
  Group,
  Input,
  InputBase,
  ScrollArea,
  Text,
  useCombobox,
} from "@mantine/core";
import { useAtom } from "jotai";
import { useTranslation } from "react-i18next";
import {
  boardImageAtom,
  customBoardColorsAtom,
  customBoardTexturesAtom,
  is3dAtom,
} from "@/state/atoms";
import { BOARD_IMAGES_2D, BOARD_IMAGES_3D } from "@/utils/boardAssets";
import { useSetAtom } from "jotai";

const BOARD_DISPLAY_NAMES: Record<string, string> = {
  "aero-blue.svg": "Default Blue",
};

function SelectOption({ label, is3d }: { label: string; is3d: boolean }) {
  let image = label;
  if (!label.endsWith(".svg")) {
    image = label.replace(".", ".thumbnail.");
  }
  const boardPath = is3d ? "/board-3d" : "/board";

  return (
    <Group wrap="nowrap">
      <Box
        style={{
          width: "64px",
          height: "32px",
          backgroundImage: `url(${boardPath}/${image})`,
          flexShrink: 0,
          backgroundSize: label.endsWith(".svg") ? "256px" : undefined,
        }}
      />
      <Text fz="sm" fw={500}>
        {BOARD_DISPLAY_NAMES[label] ?? label.split(".")[0]}
      </Text>
    </Group>
  );
}

export default function BoardSelect() {
  const { t } = useTranslation();
  const combobox = useCombobox({
    onDropdownClose: () => combobox.resetSelectedOption(),
  });

  const [board, setBoard] = useAtom(boardImageAtom);
  const setCustomBoardColors = useSetAtom(customBoardColorsAtom);
  const setCustomBoardTextures = useSetAtom(customBoardTexturesAtom);
  const [is3d] = useAtom(is3dAtom);

  const boardImages = is3d ? BOARD_IMAGES_3D : BOARD_IMAGES_2D;

  const options = boardImages.map((item) => (
    <Combobox.Option value={item} key={item}>
      <SelectOption label={item} is3d={is3d} />
    </Combobox.Option>
  ));

  const selected = boardImages.find((p) => p === board);

  return (
    <Combobox
      store={combobox}
      withinPortal={false}
      onOptionSubmit={(val) => {
        setCustomBoardColors(null);
        setCustomBoardTextures(null);
        setBoard(val);
        combobox.closeDropdown();
      }}
    >
      <Combobox.Target>
        <InputBase
          component="button"
          type="button"
          pointer
          onClick={() => combobox.toggleDropdown()}
          multiline
          w="12rem"
        >
          {selected ? (
            <SelectOption label={selected} is3d={is3d} />
          ) : (
            <Input.Placeholder>{t("Common.PickValue")}</Input.Placeholder>
          )}
        </InputBase>
      </Combobox.Target>

      <Combobox.Dropdown>
        <Combobox.Options>
          <ScrollArea.Autosize mah={200} type="always">
            {options}
          </ScrollArea.Autosize>
        </Combobox.Options>
      </Combobox.Dropdown>
    </Combobox>
  );
}
