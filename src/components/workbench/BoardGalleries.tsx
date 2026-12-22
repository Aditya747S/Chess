import {
  ActionIcon,
  Button,
  Flex,
  Menu,
  ScrollArea,
  SimpleGrid,
  Text,
  UnstyledButton,
} from "@mantine/core";
import {
  IconChessKnight,
  IconChevronDown,
  IconLayoutGrid,
  IconPlus,
  IconTrash,
} from "@tabler/icons-react";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  boardImageAtom,
  customBoardColorsAtom,
  customBoardTexturesAtom,
  customPieceSetsAtom,
  is3dAtom,
  pieceSetAtom,
} from "@/state/atoms";
import {
  BOARD_IMAGES_2D,
  BOARD_IMAGES_3D,
  PIECE_SETS_2D,
  PIECE_SETS_3D,
} from "@/utils/boardAssets";
import { customPiecePreview } from "@/utils/customPieceSets";
import PieceComponent from "../common/Piece";
import { CustomPieceSetModal } from "./CustomPieceSetModal";

export const BOARD_GALLERY_2D = BOARD_IMAGES_2D;
export const BOARD_GALLERY_3D = BOARD_IMAGES_3D;
export const PIECE_GALLERY_2D = PIECE_SETS_2D;
export const PIECE_GALLERY_3D = PIECE_SETS_3D;

const BOARD_DISPLAY_NAMES: Record<string, string> = {
  "aero-blue.svg": "Default Blue",
};

const PIECE_ROLES = ["rook", "knight", "bishop", "queen", "king", "pawn"] as const;

// Preview-only images, so hovering a set never swaps the board's stylesheet.
export function pieceImagesFromCss(css: string): Record<string, string> {
  return Object.fromEntries(
    [...css.matchAll(/\.([a-z]+)\.white\s*\{\s*background-image:\s*url\('([^']+)'\)/g)].map(
      (match) => [match[1], match[2]],
    ),
  );
}

const pieceImageCache = new Map<string, Promise<Record<string, string>>>();

function loadPieceImages(set: string, is3d: boolean): Promise<Record<string, string>> {
  const key = `${is3d ? "3d" : "2d"}:${set}`;
  let images = pieceImageCache.get(key);
  if (!images) {
    images = fetch(`/pieces${is3d ? "-3d" : ""}/${set}.css`)
      .then((res) => res.text())
      .then(pieceImagesFromCss)
      .catch(() => ({}));
    pieceImageCache.set(key, images);
  }
  return images;
}

function thumbFor(file: string, is3d: boolean): string {
  const folder = is3d ? "/board-3d" : "/board";
  const img = file.endsWith(".svg") ? file : file.replace(".", ".thumbnail.");
  return `${folder}/${img}`;
}

export function BoardSquareGalleryButton({
  className,
  iconClassName,
  labelClassName,
  onSelect,
}: {
  className: string;
  iconClassName: string;
  labelClassName: string;
  onSelect?: (name: string) => void;
}) {
  const [board, setBoard] = useAtom(boardImageAtom);
  const setCustomBoardColors = useSetAtom(customBoardColorsAtom);
  const setCustomBoardTextures = useSetAtom(customBoardTexturesAtom);
  const is3d = useAtomValue(is3dAtom);
  const items = is3d ? BOARD_GALLERY_3D : BOARD_GALLERY_2D;
  const { t } = useTranslation();

  return (
    <Menu shadow="sm" width={286} position="bottom-start" offset={2}>
      <Menu.Target>
        <button type="button" className={className} title={t("Workbench.ChooseBoardColorPreset")}>
          <span
            className={iconClassName}
            style={{
              backgroundImage: `url(${thumbFor(board, is3d)})`,
              backgroundSize: board.endsWith(".svg") ? "144px" : "cover",
              backgroundPosition: "center",
              border: "1px solid #35475c",
              borderRadius: 2,
              width: 36,
              height: 36,
            }}
            aria-hidden="true"
          >
            {!board && <IconLayoutGrid size={22} stroke={1.6} />}
          </span>
          <span
            className={labelClassName}
            style={{ display: "inline-flex", alignItems: "center", gap: 2 }}
          >
            {t("Workbench.ColorPresets")} <IconChevronDown size={10} />
          </span>
        </button>
      </Menu.Target>
      <Menu.Dropdown p="xs">
        <Text size="sm" fw={600} c="dimmed" mb={6}>
          {is3d ? t("Workbench.SurfacePresets3D") : t("Workbench.BoardColorPresets")}
        </Text>
        <ScrollArea.Autosize mah={250} offsetScrollbars scrollbarSize={6}>
          <SimpleGrid cols={3} spacing={5}>
            {items.map((item) => {
              const selected = board === item;
              const name = BOARD_DISPLAY_NAMES[item] ?? item.split(".")[0];
              return (
                <UnstyledButton
                  key={item}
                  onClick={() => {
                    setCustomBoardColors(null);
                    setCustomBoardTextures(null);
                    setBoard(item);
                    onSelect?.(`Board: ${name}`);
                  }}
                  style={{
                    display: "flex",
                    flexDirection: "column",
                    alignItems: "center",
                    gap: 4,
                    padding: 4,
                    borderRadius: 6,
                    border: selected
                      ? "1px solid var(--ui-accent-border)"
                      : "1px solid var(--ui-border)",
                    background: selected ? "var(--ui-accent-soft)" : "var(--ui-surface-subtle)",
                    color: selected ? "var(--ui-accent-ink)" : "var(--ui-ink)",
                  }}
                >
                  <div
                    style={{
                      width: 72,
                      height: 36,
                      borderRadius: 3,
                      backgroundImage: `url(${thumbFor(item, is3d)})`,
                      backgroundSize: item.endsWith(".svg") ? "144px" : "cover",
                      backgroundPosition: "center",
                      border: "1px solid light-dark(rgba(60,82,108,0.45), rgba(255,255,255,0.18))",
                    }}
                  />
                  <Text size="13px" fw={selected ? 700 : 500} truncate w="100%" ta="center">
                    {name}
                  </Text>
                </UnstyledButton>
              );
            })}
          </SimpleGrid>
        </ScrollArea.Autosize>
      </Menu.Dropdown>
    </Menu>
  );
}

export function PieceGalleryButton({
  className,
  iconClassName,
  labelClassName,
  onSelect,
}: {
  className: string;
  iconClassName: string;
  labelClassName: string;
  onSelect?: (name: string) => void;
}) {
  const [pieceSet, setPieceSet] = useAtom(pieceSetAtom);
  const [customSets, setCustomSets] = useAtom(customPieceSetsAtom);
  const [addOpen, setAddOpen] = useState(false);
  const is3d = useAtomValue(is3dAtom);
  const items = is3d
    ? PIECE_GALLERY_3D
    : [...PIECE_GALLERY_2D, ...customSets.map((set) => ({ label: set.name, value: set.id }))];
  const { t } = useTranslation();
  // 3D piece artwork fills its whole square, so it needs a larger cell to read.
  const previewSize = is3d ? 42 : 30;
  const [hovered, setHovered] = useState<string | null>(null);
  const [hoveredImages, setHoveredImages] = useState<Record<string, string>>({});

  useEffect(() => {
    if (!hovered) {
      setHoveredImages({});
      return;
    }
    const custom = customSets.find((set) => set.id === hovered);
    if (custom) {
      setHoveredImages(customPiecePreview(custom.images));
      return;
    }
    let cancelled = false;
    loadPieceImages(hovered, is3d).then((images) => {
      if (!cancelled) setHoveredImages(images);
    });
    return () => {
      cancelled = true;
    };
  }, [hovered, is3d, customSets]);

  const removeCustomSet = (id: string) => {
    const set = customSets.find((item) => item.id === id);
    if (set && !window.confirm(t("Workbench.CustomPieceDeleteConfirm", { name: set.name }))) {
      return;
    }
    setCustomSets((prev) => prev.filter((item) => item.id !== id));
    if (pieceSet === id) setPieceSet("merida");
  };

  return (
    <>
      <Menu shadow="sm" width={is3d ? 330 : 260} position="bottom-start" offset={2}>
        <Menu.Target>
          <button type="button" className={className} title={t("Workbench.ChoosePieceSet")}>
            <span className={iconClassName}>
              <IconChessKnight size={30} stroke={1.65} />
            </span>
            <span
              className={labelClassName}
              style={{ display: "inline-flex", alignItems: "center", gap: 2 }}
            >
              {t("Workbench.Pieces")} <IconChevronDown size={10} />
            </span>
          </button>
        </Menu.Target>
        <Menu.Dropdown p="xs" onMouseLeave={() => setHovered(null)}>
          <Text size="sm" fw={600} c="dimmed" mb={6}>
            {is3d ? t("Workbench.PieceSets3D") : t("Workbench.PieceSets2D")}
          </Text>
          <Flex
            gap={2}
            justify="center"
            mb={6}
            p={4}
            style={{
              borderRadius: 6,
              background: "var(--ui-surface-subtle)",
              border: "1px solid var(--ui-border)",
            }}
          >
            {PIECE_ROLES.map((role) => {
              const image = hoveredImages[role];
              return (
                <div
                  key={role}
                  style={{
                    width: previewSize,
                    height: previewSize,
                    backgroundImage: image ? `url('${image}')` : undefined,
                    backgroundSize: "cover",
                  }}
                >
                  {!image && <PieceComponent piece={{ color: "white", role }} />}
                </div>
              );
            })}
          </Flex>
          <ScrollArea.Autosize mah={250} offsetScrollbars scrollbarSize={6}>
            <SimpleGrid cols={2} spacing={4}>
              {items.map((item) => {
                const selected = pieceSet === item.value;
                const custom = customSets.find((set) => set.id === item.value);
                return (
                  <UnstyledButton
                    key={item.value}
                    onMouseEnter={() => setHovered(item.value)}
                    onClick={() => {
                      setPieceSet(item.value);
                      onSelect?.(`Pieces: ${item.label}`);
                    }}
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 4,
                      padding: "7px 12px",
                      borderRadius: 6,
                      border: selected
                        ? "1px solid var(--ui-accent-border)"
                        : "1px solid var(--ui-border)",
                      background: selected ? "var(--ui-accent-soft)" : "var(--ui-surface-subtle)",
                      color: selected ? "var(--ui-accent-ink)" : "var(--ui-ink)",
                      fontSize: 15,
                      fontWeight: selected ? 700 : 500,
                    }}
                  >
                    <span>{item.label}</span>
                    {custom && (
                      <ActionIcon
                        size="xs"
                        variant="subtle"
                        color="red"
                        aria-label={t("Workbench.CustomPieceDelete")}
                        onClick={(event) => {
                          event.stopPropagation();
                          removeCustomSet(custom.id);
                        }}
                      >
                        <IconTrash size={12} />
                      </ActionIcon>
                    )}
                  </UnstyledButton>
                );
              })}
            </SimpleGrid>
          </ScrollArea.Autosize>
          {!is3d && (
            <Button
              fullWidth
              size="xs"
              variant="light"
              mt={6}
              leftSection={<IconPlus size={12} />}
              onClick={() => setAddOpen(true)}
            >
              {t("Workbench.AddPieceDesign")}
            </Button>
          )}
        </Menu.Dropdown>
      </Menu>
      <CustomPieceSetModal
        opened={addOpen}
        onClose={() => setAddOpen(false)}
        onSaved={(id) => setPieceSet(id)}
      />
    </>
  );
}
