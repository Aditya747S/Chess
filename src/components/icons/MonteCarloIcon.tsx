import { useTranslation } from "react-i18next";

function MonteCarloIcon({
  size = 24,
  strokeWidth = 1.5,
}: {
  size?: number | string;
  strokeWidth?: number;
}) {
  const { t } = useTranslation();
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <title>{t("Board.Analysis.MonteCarlo")}</title>
      {/* A die whose pips branch like a game tree: one position, many outcomes. */}
      <rect x="3" y="3" width="18" height="18" rx="4.5" />
      <circle cx="7.25" cy="12" r="0.9" fill="currentColor" stroke="none" />
      <path d="M8.25 12c2.75 0 3.25-4.75 7-4.75" />
      <path d="M8.25 12h7" />
      <path d="M8.25 12c2.75 0 3.25 4.75 7 4.75" />
      <circle cx="16.25" cy="7.25" r="1" fill="currentColor" stroke="none" />
      <circle cx="16.25" cy="12" r="1" fill="currentColor" stroke="none" />
      <circle cx="16.25" cy="16.75" r="1" fill="currentColor" stroke="none" />
    </svg>
  );
}

export default MonteCarloIcon;
