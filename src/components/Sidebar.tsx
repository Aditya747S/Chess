"use no memo";
import { Box, Divider, Stack, Tooltip } from "@mantine/core";
import {
  type Icon,
  IconChess,
  IconCpu,
  IconDatabase,
  IconFiles,
  IconPlus,
  IconPuzzle,
  IconSettings,
  IconUser,
  IconX,
  IconZoomCheck,
} from "@tabler/icons-react";
import { Link, useMatchRoute, useNavigate } from "@tanstack/react-router";
import cx from "clsx";
import { useAtom } from "jotai";
import { useTranslation } from "react-i18next";
import { activeTabAtom, tabsAtom } from "@/state/atoms";
import { createTab, releaseTab, type Tab } from "@/utils/tabs";
import classes from "./Sidebar.module.css";

interface NavbarLinkProps {
  icon: Icon;
  label: string;
  url: string;
}

function NavbarLink({ url, icon: Icon, label }: NavbarLinkProps) {
  const match = useMatchRoute();
  return (
    <Tooltip label={label} position="right">
      <Link
        to={url}
        className={cx(classes.link, {
          [classes.active]: match({ to: url, fuzzy: true }) !== false,
        })}
      >
        <Icon size="1.25rem" stroke={1.6} />
      </Link>
    </Tooltip>
  );
}

function tabIcon(type: Tab["type"]) {
  if (type === "play") return IconChess;
  if (type === "puzzles") return IconPuzzle;
  return IconZoomCheck;
}

const linksdata = [
  { icon: IconChess, label: "Board", url: "/" },
  { icon: IconUser, label: "User", url: "/accounts" },
  { icon: IconFiles, label: "Files", url: "/files" },
  { icon: IconDatabase, label: "Databases", url: "/databases" },
  { icon: IconCpu, label: "Engines", url: "/engines" },
];

export function SideBar() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [tabs, setTabs] = useAtom(tabsAtom);
  const [activeTab, setActiveTab] = useAtom(activeTabAtom);

  const handleCloseTab = (value: string) => {
    releaseTab(value);
    setTabs((prev) => {
      const next = prev.filter((item) => item.value !== value);
      if (value === activeTab) {
        setActiveTab(next.length > 0 ? next[next.length - 1].value : null);
      }
      return next;
    });
  };

  return (
    <Box className={classes.railInner}>
      {/* Vertical open-tab strip — zero vertical height taken from the chessboard */}
      <Stack gap={2} align="center" className={classes.tabList}>
        <Tooltip label={t("Tab.NewTab")} position="right">
          <button
            type="button"
            className={classes.tabAddBtn}
            aria-label={t("Tab.NewTab")}
            onClick={() => {
              navigate({ to: "/" });
              void createTab({
                tab: { name: t("Tab.NewTab"), type: "new" },
                setTabs,
                setActiveTab,
              });
            }}
          >
            <IconPlus size={14} stroke={2} />
          </button>
        </Tooltip>
        {tabs.map((tab) => {
          const IconComp = tabIcon(tab.type);
          const isActive = tab.value === activeTab;
          return (
            <Tooltip key={tab.value} label={tab.name} position="right" openDelay={180}>
              <div className={cx(classes.tabItem, { [classes.tabActive]: isActive })}>
                <button
                  type="button"
                  className={classes.tabSelectBtn}
                  aria-label={tab.name}
                  onClick={() => {
                    setActiveTab(tab.value);
                    navigate({ to: "/" });
                  }}
                >
                  <IconComp size={15} stroke={1.7} />
                </button>
                {tabs.length > 1 && (
                  <button
                    type="button"
                    className={classes.tabCloseBtn}
                    aria-label={t("Common.CloseTab", { name: tab.name })}
                    onClick={(e) => {
                      e.stopPropagation();
                      handleCloseTab(tab.value);
                    }}
                  >
                    <IconX size={9} stroke={2.4} />
                  </button>
                )}
              </div>
            </Tooltip>
          );
        })}
      </Stack>

      <Divider my={6} color="rgba(102, 134, 170, 0.45)" w="72%" mx="auto" />

      <Box style={{ flexGrow: 1 }}>
        <Stack justify="flex-start" gap={2}>
          {linksdata.map((link) => (
            <NavbarLink {...link} label={t(`SideBar.${link.label}`)} key={link.label} />
          ))}
        </Stack>
      </Box>
      <Box>
        <Stack justify="center" gap={0}>
          <NavbarLink icon={IconSettings} label={t("SideBar.Settings")} url="/settings" />
        </Stack>
      </Box>
    </Box>
  );
}
