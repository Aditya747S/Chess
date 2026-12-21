import { Box, Group, Stack } from "@mantine/core";
import { useAtomValue } from "jotai";
import { sessionsAtom } from "@/state/atoms";
import { ResizableSplit } from "@/components/common/ResizableSplit";
import Accounts from "./Accounts";
import Databases from "./Databases";

function AccountsPage() {
  const sessions = useAtomValue(sessionsAtom);

  return (
    <Box p="md" h="100%" style={{ overflow: "hidden" }}>
      <Group
        px="lg"
        py="md"
        h="100%"
        align="stretch"
        style={{
          overflow: "hidden",
          borderRadius: "var(--ui-radius-sm)",
          border: "1px solid var(--ui-border)",
          background: "var(--ui-surface)",
        }}
      >
        <ResizableSplit storageKey="accounts" style={{ flex: 1, height: "100%" }}>
          <Stack h="100%" style={{ minHeight: 0, overflow: "hidden" }}>
            <Accounts />
          </Stack>

          {sessions.length > 0 && (
            <Box h="100%" style={{ minHeight: 0, overflow: "hidden" }}>
              <Databases />
            </Box>
          )}
        </ResizableSplit>
      </Group>
    </Box>
  );
}

export default AccountsPage;
