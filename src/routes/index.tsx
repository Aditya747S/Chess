import { createFileRoute } from "@tanstack/react-router";

export const Route = createFileRoute("/")({
  component: () => null,
  loader: ({ context: { loadDirs } }) => loadDirs(),
});
