#!/usr/bin/env node
// Guardrail: release version, updater pubkey/endpoint and packaging
// associations must stay consistent with the native app identity and features.
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const failures = [];
const read = (rel) => readFileSync(join(root, rel), "utf8");
const mustContain = (label, text, needles) => {
  for (const needle of needles) {
    if (!text.includes(needle)) failures.push(`${label} is missing ${JSON.stringify(needle)}`);
  }
};

const packageVersion = JSON.parse(read("package.json")).version;
const cargoToml = read("native/Cargo.toml");
const cargoVersion = cargoToml.match(/\[workspace\.package\][\s\S]*?\bversion\s*=\s*"([^"]+)"/)?.[1];
if (!cargoVersion || cargoVersion !== packageVersion) {
  failures.push(`version mismatch: package.json=${packageVersion}, native/Cargo.toml=${cargoVersion}`);
}
if (process.env.GITHUB_REF_NAME?.startsWith("v") && process.env.GITHUB_REF_NAME !== `v${packageVersion}`) {
  failures.push(
    `tag ${process.env.GITHUB_REF_NAME} does not match package version v${packageVersion}`,
  );
}

const tauri = JSON.parse(read("src-tauri/tauri.conf.json"));
const tauriUpdater = tauri.plugins?.updater;
const pubkey = tauriUpdater?.pubkey;
const endpoint = tauriUpdater?.endpoints?.[0];
const platformUpdater = read("native/crates/platform/src/updater.rs");
const onlineUpdater = read("native/crates/online/src/updater.rs");
const nativePubkey =
  platformUpdater.match(/pub const UPDATE_PUBKEY:\s*&str\s*=\s*"([^"]+)"/)?.[1];
const onlinePubkey = onlineUpdater.match(/pub const UPDATE_PUBKEY:\s*&str\s*=\s*"([^"]+)"/)?.[1];
const nativeEndpoint =
  platformUpdater.match(/pub const UPDATE_ENDPOINT:\s*&str\s*=\s*"([^"]+)"/)?.[1];
const onlineEndpoint =
  onlineUpdater.match(/pub const UPDATE_ENDPOINT:\s*&str\s*=\s*"([^"]+)"/)?.[1];
if (!pubkey || pubkey !== nativePubkey || pubkey !== onlinePubkey) {
  failures.push("updater pubkey differs between tauri.conf.json, platform::updater and online::updater");
}
if (!endpoint || endpoint !== nativeEndpoint || endpoint !== onlineEndpoint) {
  failures.push("updater endpoint differs between tauri.conf.json, platform::updater and online::updater");
}
if (!endpoint?.endsWith("/releases/latest/download/latest.json")) {
  failures.push(`unexpected updater endpoint: ${endpoint}`);
}
try {
  const decoded = Buffer.from(pubkey, "base64").toString("utf8");
  if (!decoded.startsWith("untrusted comment: minisign public key:")) {
    failures.push("updater pubkey is not a base64 minisign public key file");
  }
} catch {
  failures.push("updater pubkey is not valid base64");
}

const desktop = read("native/packaging/linux/app.chess.desktop.desktop");
mustContain("Linux desktop entry", desktop, [
  "Exec=chess %U",
  "Icon=app.chess.desktop",
  "StartupWMClass=app.chess.desktop",
  "MimeType=",
  "x-scheme-handler/chess",
  "application/vnd.chess-pgn",
  "application/x-chess-pgn",
]);
const plist = read("native/packaging/macos/Info.plist.template");
mustContain("macOS Info.plist template", plist, [
  "CFBundleIdentifier",
  "app.chess.desktop",
  "CFBundleURLTypes",
  "<string>chess</string>",
  "CFBundleDocumentTypes",
  "<string>pgn</string>",
  "application/vnd.chess-pgn",
  "ITSAppUsesNonExemptEncryption",
]);
const msixManifest = read("native/packaging/windows/AppxManifest.xml.template");
mustContain("Windows MSIX manifest template", msixManifest, [
  "windows.protocol",
  'Name="chess"',
  "windows.fileTypeAssociation",
  ".pgn",
]);
const nsi = read("native/packaging/windows/installer.nsi");
mustContain("Windows NSIS installer", nsi, [
  "Software\\Classes\\chess",
  "Software\\Classes\\.pgn",
  "Software\\Classes\\Chess.pgn",
]);
const wxs = read("native/packaging/windows/installer.wxs");
mustContain("Windows MSI installer", wxs, [
  "Software\\Classes\\chess",
  "Software\\Classes\\.pgn",
  "Software\\Classes\\Chess.pgn",
]);

const workflow = read(".github/workflows/build.yml");
for (const featureSet of [
  "--features gpui-app,duckdb,tools-vision,tools-gaviota",
  "--features duckdb",
  "--features vision,gaviota",
]) {
  if (!workflow.includes(featureSet)) {
    failures.push(`workflow does not exercise required feature set: ${featureSet}`);
  }
}
if (!existsSync(join(root, "native/packaging/linux/app.chess.desktop.json"))) {
  failures.push("missing Flatpak manifest template");
}

if (failures.length > 0) {
  console.error(`config check failed (${failures.length}):`);
  for (const failure of failures) console.error(`  - ${failure}`);
  process.exit(1);
}
console.log(`config check passed: version ${packageVersion}, updater metadata and packaging associations consistent`);
