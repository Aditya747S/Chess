import dayjs from "dayjs";
import customParseFormat from "dayjs/plugin/customParseFormat";
import i18n from "i18next";
import { createRoot } from "react-dom/client";
import { initReactI18next } from "react-i18next";
import App from "./App";

import en_US from "./translation/en-US.json";
import { setAutoFreeze } from "immer";
import LanguageDetector from "i18next-browser-languagedetector";

// Suppress the webview's native context menu (back, forward, reload, ...).
document.addEventListener("contextmenu", (event) => event.preventDefault());

// Each locale is a separate chunk: only the active language is loaded at startup.
const locales = import.meta.glob<{ default: { translation: Record<string, string> } }>([
  "./translation/*.json",
  "!./translation/en-US.json",
]);

function localeLoader(lng: string) {
  return locales[`./translation/${lng}.json`];
}

async function loadLocale(lng: string) {
  if (i18n.hasResourceBundle(lng, "translation")) return;
  const loader = localeLoader(lng);
  if (!loader) return;
  const { default: resource } = await loader();
  i18n.addResourceBundle(lng, "translation", resource.translation);
}

async function bootstrap() {
  // The language detector reads (and later writes) this key, so the initial
  // language can be loaded before the first render.
  const storedLng = localStorage.getItem("i18nextLng");
  const resources: Record<string, { translation: Record<string, string> }> = { "en-US": en_US };
  if (storedLng && storedLng !== "en-US") {
    const loader = localeLoader(storedLng);
    if (loader) resources[storedLng] = (await loader()).default;
  }

  await i18n
    .use(LanguageDetector)
    .use(initReactI18next)
    .init({
      resources,
      detection: {
        order: ["localStorage"],
        caches: ["localStorage"],
      },
      fallbackLng: "en-US",
      returnEmptyString: false,
    });

  i18n.on("languageChanged", (lng) => void loadLocale(lng));
  // Load the target locale before switching, so the UI never shows raw keys.
  const changeLanguage = i18n.changeLanguage.bind(i18n);
  i18n.changeLanguage = async (lng, callback) => {
    if (lng) await loadLocale(lng);
    return changeLanguage(lng, callback);
  };

  dayjs.extend(customParseFormat);

  setAutoFreeze(false);

  const container = document.getElementById("app");
  const root = createRoot(container!);
  root.render(<App />);
}

void bootstrap();
