// Stages the bundled engine trees for the current platform into
// src-tauri/resources/engines/<os>/. The folder is gitignored, so a normal
// build never commits binaries; CI and local builds call this first.
//
//   node scripts/stage-engines.mjs
//
// Env:
//   ENGINE_TARGET_TRIPLE  Rust-style triple; selects the platform (optional)
//   ENGINE_CACHE_DIR      where archives are cached (default node_modules/.cache)
//   SEVEN_ZIP             path to a 7-Zip binary (default: 7z/7zz/7za on PATH)
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const catalog = JSON.parse(
  readFileSync(join(root, "src-tauri", "data", "engine-catalog.json"), "utf8"),
);

const triple = process.env.ENGINE_TARGET_TRIPLE ?? `${process.arch}-${process.platform}`;
const os = triple.includes("windows")
  ? "windows"
  : triple.includes("darwin")
    ? "darwin"
    : triple.includes("linux")
      ? "linux"
      : null;
const arch = /^(aarch64|arm64)/.test(triple)
  ? "arm64"
  : /^(x86_64|x86-64|amd64|x64)/.test(triple)
    ? "x64"
    : null;

if (!os) {
  console.log(`[engines] Unsupported target ${triple}; staging nothing.`);
  process.exit(0);
}

// ENGINE_DEST_DIR overrides the default (Tauri) resource path for native CI packaging.
const dest = process.env.ENGINE_DEST_DIR ?? join(root, "src-tauri", "resources", "engines", os);
// Keep the resource folder present even when there is nothing to stage for the
// architecture, so packaging/resource mappings still resolve.
mkdirSync(dest, { recursive: true });

// macOS: no LucasChess mac archive; native engines are staged by workflow steps.
if (os === "darwin") {
  console.log("[engines] No LucasChess macOS archive; skipping archive staging (workflow may add native engines).");
  process.exit(0);
}

// Linux ARM64: Lucas archive contains x86_64 binaries that won't run on arm64.
if (os === "linux" && arch !== "x64") {
  console.log(`[engines] No LucasChess Linux ${arch} archive; skipping archive staging (workflow may add native engines).`);
  process.exit(0);
}

// Release archives. The engine tree lives at ARCHIVE_ROOT/<os engines path>.
// Windows ARM64 can run many x86/x64 Windows engines under emulation, so use
// the same Windows archive as a fallback (native builds, when added, overwrite).
const RELEASE = "https://github.com/lukasmonk/lucaschessR6/releases/download/R6.3.3a";
const source =
  os === "windows"
    ? {
        url: `${RELEASE}/LucasChessR6_3_3.exe`,
        engines: "LucasChessR/bin/OS/win32/Engines",
      }
    : {
        url: `${RELEASE}/LucasChessR6_3_3_LINUX_PORTABLE.7z`,
        engines: "LucasChessR/bin/OS/linux/Engines",
      };

const cacheDir =
  process.env.ENGINE_CACHE_DIR ?? join(root, "node_modules", ".cache", "engine-staging");
const archive = join(cacheDir, source.url.split("/").pop());

function find7z() {
  const candidates = [
    process.env.SEVEN_ZIP,
    "7z",
    "7zz",
    "7za",
    process.platform === "win32" ? "C:\\Program Files\\7-Zip\\7z.exe" : null,
  ].filter(Boolean);
  for (const candidate of candidates) {
    const probe = spawnSync(candidate, ["i"], { stdio: "ignore" });
    if (!probe.error && probe.status === 0) return candidate;
  }
  throw new Error("7-Zip not found; install it or set SEVEN_ZIP to its path.");
}

async function download() {
  if (existsSync(archive)) {
    console.log(`[engines] Using cached ${archive}`);
    return;
  }
  mkdirSync(cacheDir, { recursive: true });
  console.log(`[engines] Downloading ${source.url}`);
  const response = await fetch(source.url, { redirect: "follow" });
  if (!response.ok) throw new Error(`${response.status} ${response.statusText} for ${source.url}`);
  const part = `${archive}.part`;
  writeFileSync(part, Buffer.from(await response.arrayBuffer()));
  renameSync(part, archive);
}

function extract() {
  const sevenZip = find7z();
  const temp = mkdtempSync(join(tmpdir(), "engine-stage-"));
  try {
    const result = spawnSync(sevenZip, ["x", archive, `-o${temp}`, "-y", `${source.engines}/*`], {
      stdio: "inherit",
    });
    if (result.status !== 0) throw new Error(`7-Zip could not extract ${archive}`);
    return { temp, tree: join(temp, ...source.engines.split("/")) };
  } catch (error) {
    rmSync(temp, { recursive: true, force: true });
    throw error;
  }
}

await download();
const { temp, tree } = extract();
try {
  const engines = catalog.engines.filter((engine) => engine.platforms[os]);
  rmSync(dest, { recursive: true, force: true });
  mkdirSync(dest, { recursive: true });
  let staged = 0;
  for (const engine of engines) {
    const { dir, binary } = engine.platforms[os];
    const sourceDir = join(tree, dir);
    const sourceBinary = join(sourceDir, binary);
    if (!existsSync(sourceDir) || !existsSync(sourceBinary)) {
      console.warn(
        `[engines] Skipping ${engine.id}: ${!existsSync(sourceDir) ? sourceDir : sourceBinary} is missing`,
      );
      continue;
    }
    cpSync(sourceDir, join(dest, dir), { recursive: true });
    if (os !== "windows") chmodSync(join(dest, dir, binary), 0o755);
    staged++;
  }
  console.log(`[engines] Staged ${staged} of ${engines.length} engines into ${dest}`);
} finally {
  rmSync(temp, { recursive: true, force: true });
}
