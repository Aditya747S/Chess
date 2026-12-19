import { ActionIcon, Box, Group, Stack, Tabs, Title } from "@mantine/core";
import { IconArrowBackUp, IconChartBar, IconChess, IconTrophy, IconUser } from "@tabler/icons-react";
import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import GameTable from "@/components/databases/GameTable";
import PlayerTable from "@/components/databases/PlayerTable";
import {
  activeDatabaseViewStore,
  type DatabaseViewStore,
  useActiveDatabaseViewStore,
} from "@/state/store/database";
import DatabaseInsightsPanel from "./DatabaseInsightsPanel";
import { DatabaseViewStateContext } from "./DatabaseViewStateContext";
import TournamentTable from "./TournamentTable";

function DatabaseView() {
  const { t } = useTranslation();
  const database = useActiveDatabaseViewStore((s) => s.database);
  const databaseTitle = useActiveDatabaseViewStore((s) => s.database?.title)!;
  const mode = useActiveDatabaseViewStore((s) => s.activeTab);
  const clearDatabase = useActiveDatabaseViewStore((s) => s.clearDatabase);
  const setActiveTab = useActiveDatabaseViewStore((s) => s.setActiveTab);

  return (
    <Box p="sm" h="100%">
      {database && (
        <DatabaseViewStateContext.Provider value={activeDatabaseViewStore}>
          <Stack h="100%" style={{ overflow: "hidden" }}>
            <Group align="center" gap="xs">
              <Link onClick={() => clearDatabase()} to={"/databases"}>
                <ActionIcon variant="default" size="sm" radius="xs">
                  <IconArrowBackUp size="0.95rem" />
                </ActionIcon>
              </Link>
              <Title order={4} fw={600}>
                {databaseTitle}
              </Title>
            </Group>
            <Tabs
              value={mode}
              onChange={(value) =>
                setActiveTab((value ?? "games") as DatabaseViewStore["activeTab"])
              }
              flex={1}
              style={{
                display: "flex",
                overflow: "hidden",
                flexDirection: "column",
              }}
            >
              <Tabs.List>
                <Tabs.Tab leftSection={<IconChess size="1rem" />} value="games">
                  {t("Common.Games")}
                </Tabs.Tab>
                <Tabs.Tab leftSection={<IconUser size="1rem" />} value="players">
                  {t("Databases.Card.Players")}
                </Tabs.Tab>
                <Tabs.Tab leftSection={<IconTrophy size="1rem" />} value="tournaments">
                  {t("Databases.Settings.Events")}
                </Tabs.Tab>
                <Tabs.Tab leftSection={<IconChartBar size="1rem" />} value="insights">
                  Insights
                </Tabs.Tab>
              </Tabs.List>
              <Tabs.Panel value="games" flex={1} style={{ overflow: "hidden" }} pt="md">
                <GameTable />
              </Tabs.Panel>
              <Tabs.Panel value="players" flex={1} style={{ overflow: "hidden" }} pt="md">
                <PlayerTable />
              </Tabs.Panel>
              <Tabs.Panel value="tournaments" flex={1} style={{ overflow: "hidden" }} pt="md">
                <TournamentTable />
              </Tabs.Panel>
              <Tabs.Panel value="insights" flex={1} style={{ overflow: "hidden" }} pt="md">
                <DatabaseInsightsPanel />
              </Tabs.Panel>
            </Tabs>
          </Stack>
        </DatabaseViewStateContext.Provider>
      )}
    </Box>
  );
}

export default DatabaseView;
