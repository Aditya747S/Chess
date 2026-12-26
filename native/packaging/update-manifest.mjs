#!/usr/bin/env node
// Signs self-managed updater artifacts with the existing Tauri signing key and
// builds the Tauri-compatible latest.json + SHA256SUMS.txt release metadata.
//
//   node native/packaging/update-manifest.mjs sign <artifact> --version <ver>
//   node native/packaging/update-manifest.mjs manifest \
//     --dir <dir> --version <ver> --tag <tag> --repo <owner/repo> \
//     --out <latest.json> [--checksums <SHA256SUMS.txt>] --notes <text>
import { createHash, createPublicKey, verify as verifySignature } from "node:crypto";
import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

function parseArgs(argv) {
  const positional = [];
  const args = {};
  for (let i = 0; i < argv.length; i += 1) {
    const item = argv[i];
    if (item.startsWith("--")) {
      const key = item.slice(2);
      const next = argv[i + 1];
      if (next === undefined || next.startsWith("--")) {
        args[key] = true;
      } else {
        args[key] = next;
        i += 1;
      }
    } else {
      positional.push(item);
    }
  }
  return { args, positional };
}

function readPublicKey() {
  const updater = readFileSync(join(root, "native/crates/platform/src/updater.rs"), "utf8");
  const encoded = updater.match(/pub const UPDATE_PUBKEY:\s*&str\s*=\s*"([^"]+)"/)?.[1];
  if (!encoded) throw new Error("UPDATE_PUBKEY not found in platform::updater");
  const text = Buffer.from(encoded, "base64").toString("utf8");
  const lines = text.trim().split("\n");
  if (lines.length < 2 || !lines[0].startsWith("untrusted comment:")) {
    throw new Error("UPDATE_PUBKEY is not a minisign public key");
  }
  const raw = Buffer.from(lines[1], "base64");
  if (raw.length !== 42) throw new Error(`unexpected minisign public key length: ${raw.length}`);
  const algo = raw.subarray(0, 2).toString("utf8");
  if (algo !== "Ed") throw new Error(`unsupported minisign key algorithm: ${algo}`);
  const der = Buffer.concat([
    Buffer.from("302a300506032b6570032100", "hex"),
    raw.subarray(10),
  ]);
  return createPublicKey({ key: der, format: "der", type: "spki" });
}

function validateSignature(signatureB64, artifactPath, version) {
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(signatureB64)) {
    throw new Error(`signature for ${artifactPath} is not base64`);
  }
  const rawText = Buffer.from(signatureB64, "base64").toString("utf8");
  const lines = rawText.trim().split(/\r?\n/);
  if (lines.length < 4 || !lines[0].startsWith("untrusted comment:")) {
    throw new Error(`signature for ${artifactPath} is not a minisign signature`);
  }
  const trusted = lines[2].startsWith("trusted comment: ") ? lines[2].slice(17) : lines[2];
  const fields = new Map(trusted.split("\t").map((part) => {
    const colon = part.indexOf(":");
    return [part.slice(0, colon), part.slice(colon + 1)];
  }));
  const signedVersion = fields.get("version");
  if (!signedVersion || signedVersion.replace(/^v/, "") !== version.replace(/^v/, "")) {
    throw new Error(
      `signature for ${artifactPath} has signed version ${signedVersion ?? "missing"}, expected ${version}`,
    );
  }
  const signedFile = fields.get("file");
  if (signedFile !== artifactPath.split(/[\\/]/).pop()) {
    throw new Error(`signature file field ${signedFile} does not match ${artifactPath}`);
  }
  const signatureBytes = Buffer.from(lines[1], "base64");
  if (signatureBytes.length !== 74) {
    throw new Error(`unexpected minisign signature length for ${artifactPath}`);
  }
  const algo = signatureBytes.subarray(0, 2).toString("utf8");
  const signature = signatureBytes.subarray(10);
  const payload = readFileSync(artifactPath);
  const message =
    algo === "ED" ? createHash("blake2b512").update(payload).digest() : payload;
  if (algo !== "ED" && algo !== "Ed") {
    throw new Error(`unsupported minisign signature algorithm ${algo}`);
  }
  const publicKey = readPublicKey();
  if (!verifySignature(null, message, publicKey, signature)) {
    throw new Error(`minisign verification failed for ${artifactPath}`);
  }
  return signatureB64;
}

function signArtifact(artifactArg, args) {
  const artifact = resolve(root, artifactArg);
  if (!existsSync(artifact) || !statSync(artifact).isFile()) {
    throw new Error(`artifact not found: ${artifact}`);
  }
  const version = args.version;
  if (!version) throw new Error("--version is required");
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY) {
    throw new Error("TAURI_SIGNING_PRIVATE_KEY secret is required to sign updater artifacts");
  }
  const cliVersion = process.env.TAURI_CLI_VERSION || "2.12.4";
  const npxArgs = [
    "--yes",
    `@tauri-apps/cli@${cliVersion}`,
    "signer",
    "sign",
    "--app-version",
    version,
    artifact,
  ];
  const result = spawnSync("npx", npxArgs, {
    stdio: "inherit",
    shell: process.platform === "win32",
    env: process.env,
  });
  if (result.status !== 0) {
    throw new Error(`tauri signer sign failed with exit code ${result.status}`);
  }
  const sigPath = `${artifact}.sig`;
  if (!existsSync(sigPath)) throw new Error(`missing signature output: ${sigPath}`);
  const signature = readFileSync(sigPath, "utf8").trim();
  validateSignature(signature, artifact, version);
  if (readFileSync(sigPath, "utf8").trim() !== signature) {
    writeFileSync(sigPath, signature);
  }
  console.log(`signed ${relative(root, artifact)} -> ${relative(root, sigPath)}`);
}

function listFiles(dir, base = dir, out = []) {
  for (const entry of readdirSync(dir).sort()) {
    const path = join(dir, entry);
    const stats = statSync(path);
    if (stats.isDirectory()) listFiles(path, base, out);
    else out.push(path);
  }
  return out;
}

function buildManifest(args) {
  const version = args.version;
  const tag = args.tag;
  const repo = args.repo || process.env.GITHUB_REPOSITORY;
  if (!version || !tag || !repo) {
    throw new Error("--version, --tag and --repo (or GITHUB_REPOSITORY) are required");
  }
  const dir = resolve(root, args.dir ?? "release-assets");
  const server = args.server || process.env.GITHUB_SERVER_URL || "https://github.com";
  const artifacts = [
    ["linux-x86_64", `Chess_${version}_amd64.AppImage`],
    ["linux-aarch64", `Chess_${version}_aarch64.AppImage`],
    ["windows-x86_64", `Chess_${version}_x64-setup.exe`],
    ["windows-aarch64", `Chess_${version}_arm64-setup.exe`],
    ["darwin-aarch64", "Chess_aarch64.app.tar.gz"],
    ["darwin-x86_64", "Chess_x64.app.tar.gz"],
  ];
  const platforms = {};
  for (const [target, file] of artifacts) {
    const artifactPath = join(dir, file);
    const sigPath = `${artifactPath}.sig`;
    if (!existsSync(artifactPath)) throw new Error(`missing release artifact: ${file}`);
    if (!existsSync(sigPath)) throw new Error(`missing release signature: ${file}.sig`);
    const signature = validateSignature(readFileSync(sigPath, "utf8").trim(), artifactPath, version);
    platforms[target] = {
      signature,
      url: `${server}/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(file)}`,
    };
  }
  const notes = args.notes ?? process.env.RELEASE_NOTES ?? "";
  const manifest = {
    version,
    notes,
    pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    platforms,
  };
  const outPath = resolve(root, args.out ?? join(dir, "latest.json"));
  mkdirSync(dirname(outPath), { recursive: true });
  writeFileSync(outPath, `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(`wrote ${relative(root, outPath)} with ${Object.keys(platforms).length} platforms`);

  if (args.checksums) {
    const checksumPath = resolve(root, args.checksums);
    const files = listFiles(dir).filter((path) => {
      const rel = relative(dir, path).replaceAll("\\", "/");
      return rel !== "latest.json" && rel !== "SHA256SUMS.txt";
    });
    const lines = files.map((path) => {
      const digest = createHash("sha256").update(readFileSync(path)).digest("hex");
      return `${digest}  ${relative(dir, path).replaceAll("\\", "/")}`;
    });
    writeFileSync(checksumPath, `${lines.join("\n")}\n`);
    console.log(`wrote ${relative(root, checksumPath)} with ${lines.length} checksums`);
  }
}

try {
  const { args, positional } = parseArgs(process.argv.slice(2));
  const command = positional[0];
  if (command === "sign") {
    if (!positional[1]) throw new Error("missing artifact path");
    signArtifact(positional[1], args);
  } else if (command === "manifest") {
    buildManifest(args);
  } else if (command === "verify-sig") {
    if (!positional[1] || !positional[2]) {
      throw new Error("usage: verify-sig <artifact> <signature-file> --version <ver>");
    }
    const sig = readFileSync(positional[2], "utf8").trim();
    if (!args.version) throw new Error("--version is required");
    validateSignature(sig, positional[1], args.version);
    console.log("signature verification passed");
  } else {
    throw new Error("usage: update-manifest.mjs sign <artifact> --version <ver> | manifest --dir ...");
  }
} catch (error) {
  console.error(error.message);
  process.exit(1);
}
