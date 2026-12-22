// Downloads the engines bundled with the app into src-tauri/resources/engines.
// CI passes the target triple so each installer gets binaries for its own OS,
// architecture and instruction set; local runs default to the current machine.
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const outDir = join(root, "src-tauri", "resources", "engines");
mkdirSync(outDir, { recursive: true });

// e.g. aarch64-pc-windows-msvc (from CI) or the host platform locally.
const triple = process.env.ENGINE_TARGET_TRIPLE || `${process.arch}-${process.platform}`;
const os = triple.includes("windows")
  ? "windows"
  : triple.includes("darwin")
    ? "macos"
    : triple.includes("linux")
      ? "linux"
      : null;
const arch =
  triple.startsWith("aarch64") || triple.startsWith("arm64")
    ? "arm64"
    : triple.startsWith("x86_64") ||
        triple.startsWith("x86-64") ||
        triple.startsWith("amd64") ||
        triple.startsWith("x64")
      ? "x64"
      : null;
// The baseline x86-64 build runs everywhere; opt into BMI2 for faster installers.
const bmi2 = process.env.ENGINE_X86_64_BMI2 === "1";
const exe = os === "windows" ? ".exe" : "";

if (!os || !arch) {
  console.warn(`[engines] Unsupported target ${triple}; skipping bundled engines.`);
  process.exit(0);
}

const FAIRY_RELEASE =
  "https://github.com/fairy-stockfish/Fairy-Stockfish/releases/download/fairy_sf_14_0_1_xq";
const STOCKFISH_RELEASE =
  "https://github.com/official-stockfish/Stockfish/releases/download/sf_19";

// Stockfish publishes universal builds per OS/arch; Fairy-Stockfish only has
// x86-64 builds for Linux and Windows, so other targets get Stockfish alone.
const stockfishAsset = {
  "linux-x64": "stockfish-linux-x86-64-universal.tar.gz",
  "linux-arm64": "stockfish-linux-arm64-universal.tar.gz",
  "windows-x64": "stockfish-windows-x86-64-universal.zip",
  "windows-arm64": "stockfish-windows-arm64-universal.zip",
  "macos-x64": "stockfish-macos-universal.tar.gz",
  "macos-arm64": "stockfish-macos-universal.tar.gz",
}[`${os}-${arch}`];

const engines = [
  {
    name: "fairy-stockfish",
    url:
      arch === "x64" && os !== "macos"
        ? `${FAIRY_RELEASE}/fairy-stockfish-largeboard_x86-64${bmi2 ? "-bmi2" : ""}${exe}`
        : null,
  },
  {
    name: "stockfish",
    url: stockfishAsset ? `${STOCKFISH_RELEASE}/${stockfishAsset}` : null,
  },
];

async function download(url, path) {
  console.log(`[engines] Downloading ${url}`);
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${res.status} ${res.statusText} for ${url}`);
  writeFileSync(path, Buffer.from(await res.arrayBuffer()));
}

function archiveBinary(archive, extractDir) {
  mkdirSync(extractDir, { recursive: true });
  // Windows 10+ ships bsdtar, which reads both .zip and .tar.gz.
  const tar = spawnSync("tar", ["-xf", archive, "-C", extractDir], { stdio: "inherit" });
  if (tar.status !== 0) {
    // Older Windows shells may lack bsdtar; PowerShell always handles .zip.
    const ps =
      process.platform === "win32" && archive.endsWith(".zip")
        ? spawnSync(
            "powershell",
            [
              "-NoProfile",
              "-Command",
              `Expand-Archive -LiteralPath '${archive}' -DestinationPath '${extractDir}' -Force`,
            ],
            { stdio: "inherit" },
          )
        : null;
    if (ps?.status !== 0) throw new Error(`Failed to extract ${archive}`);
  }
  const stack = [extractDir];
  while (stack.length) {
    const dir = stack.pop();
    for (const entry of readdirSync(dir)) {
      const path = join(dir, entry);
      if (statSync(path).isDirectory()) stack.push(path);
      else if (entry.startsWith("stockfish") && !entry.endsWith(".nnue")) return path;
    }
  }
  throw new Error(`No Stockfish binary found in ${archive}`);
}

for (const engine of engines) {
  const target = join(outDir, `${engine.name}${exe}`);
  if (!engine.url) {
    console.log(`[engines] No ${engine.name} build for ${triple}; skipping.`);
    continue;
  }
  if (existsSync(target)) {
    console.log(`[engines] Keeping existing ${target}`);
    continue;
  }
  const tmp = mkdtempSync(join(tmpdir(), "chess-engines-"));
  try {
    const isArchive = /\.(zip|tar\.gz)$/.test(engine.url);
    const file = join(tmp, isArchive ? engine.url.split("/").pop() : "engine");
    await download(engine.url, file);
    const binary = isArchive ? archiveBinary(file, join(tmp, "extract")) : file;
    copyFileSync(binary, target);
    if (os !== "windows") chmodSync(target, 0o755);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}
