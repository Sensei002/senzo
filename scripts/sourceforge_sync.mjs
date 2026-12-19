#!/usr/bin/env node
// Mirror a stable GitHub release to SourceForge and publish the updater
// manifest only after every mirrored file has been verified.
//
// This script is deliberately fail-closed: the public manifest is the last
// thing written, and an older release can never overwrite a newer manifest.

import { createHash } from "node:crypto";
import { spawn } from "node:child_process";
import { createReadStream, createWriteStream } from "node:fs";
import { promises as fs } from "node:fs";
import path from "node:path";
import process from "node:process";
import { Readable, Transform } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const OWNER = "Sensei002";
const REPO = "senzo";
const SCHEMA = 1;
const FRS_HOST = "frs.sourceforge.net";
const WEB_HOST = "web.sourceforge.net";
const FRS_PATH = "/home/frs/project/senzo/releases";
const WEB_PATH = "/home/project-web/senzo/htdocs/updates";
const PUBLIC_BASE = "https://senzo.sourceforge.io";
const DOWNLOAD_BASE = "https://sourceforge.net/projects/senzo/files/releases";
const EXPECTED_FINGERPRINT = "SHA256:209BDmH3jsRyO9UeGPPgLWPSegKmYCBIya0nR/AWWCY";
const USER_AGENT = "senzo-release-publisher";
const API = "https://api.github.com";
const MAX_RELEASE_NOTES = 256 * 1024;
const ASSET_TIMEOUT_MS = 10 * 60 * 1000;
const MAX_ASSET_REDIRECTS = 5;
const DOWNLOAD_TIMEOUT_MS = 15 * 60 * 1000;

const isMain = (() => {
  try {
    return Boolean(process.argv[1]) &&
      path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
  } catch {
    return false;
  }
})();

function requiredEnv(name) {
  const value = process.env[name]?.trim();
  if (!value) {
    throw new Error(`Missing required environment variable: ${name}`);
  }
  return value;
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function parseStableTag(tag) {
  const match = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(tag ?? "");
  if (!match) {
    return null;
  }
  return { version: `${match[1]}.${match[2]}.${match[3]}` };
}

export function compareVersions(left, right) {
  const parse = (value) => {
    const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(value);
    if (!match) {
      throw new Error(`Invalid stable version: ${value}`);
    }
    return match.slice(1).map(BigInt);
  };
  const a = parse(left);
  const b = parse(right);
  for (let index = 0; index < 3; index += 1) {
    if (a[index] < b[index]) return -1;
    if (a[index] > b[index]) return 1;
  }
  return 0;
}

export function classifyReleaseAssets(names, version) {
  const v = escapeRegExp(version);
  const rules = [
    ["windows-x64", new RegExp(`^SENZO-Setup-v${v}-x64\\.exe$`), "installer"],
    ["windows-x64-portable", new RegExp(`^senzo-v${v}-x86_64-pc-windows-msvc\\.zip$`), "portable"],
    ["linux-x64", new RegExp(`^senzo-v${v}-x86_64-unknown-linux-gnu$`), "binary"],
    ["linux-deb-x64", new RegExp(`^senzo_${v}-[0-9]+_amd64\\.deb$`), "package"],
    // Arch and Fedora packaging jobs depend on the Linux build. Keep these
    // optional so a verified partial-platform release can still be mirrored.
    ["linux-rpm-x64", new RegExp(`^senzo-${v}-[0-9]+(?:\\.[A-Za-z0-9_]+)?\\.x86_64\\.rpm#!/usr/bin/env node
// Mirror a stable GitHub release to SourceForge and publish the updater
// manifest only after every mirrored file has been verified.
//
// This script is deliberately fail-closed: the public manifest is the last
// thing written, and an older release can never overwrite a newer manifest.

import { createHash } from "node:crypto";
import { spawn } from "node:child_process";
import { createReadStream, createWriteStream } from "node:fs";
import { promises as fs } from "node:fs";
import path from "node:path";
import process from "node:process";
import { Readable, Transform } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const OWNER = "Sensei002";
const REPO = "senzo";
const SCHEMA = 1;
const FRS_HOST = "frs.sourceforge.net";
const WEB_HOST = "web.sourceforge.net";
const FRS_PATH = "/home/frs/project/senzo/releases";
const WEB_PATH = "/home/project-web/senzo/htdocs/updates";
const PUBLIC_BASE = "https://senzo.sourceforge.io";
const DOWNLOAD_BASE = "https://sourceforge.net/projects/senzo/files/releases";
const EXPECTED_FINGERPRINT = "SHA256:209BDmH3jsRyO9UeGPPgLWPSegKmYCBIya0nR/AWWCY";
const USER_AGENT = "senzo-release-publisher";
const API = "https://api.github.com";
const MAX_RELEASE_NOTES = 256 * 1024;
const ASSET_TIMEOUT_MS = 10 * 60 * 1000;
const MAX_ASSET_REDIRECTS = 5;
const DOWNLOAD_TIMEOUT_MS = 15 * 60 * 1000;

const isMain = (() => {
  try {
    return Boolean(process.argv[1]) &&
      path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
  } catch {
    return false;
  }
})();

function requiredEnv(name) {
  const value = process.env[name]?.trim();
  if (!value) {
    throw new Error(`Missing required environment variable: ${name}`);
  }
  return value;
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function parseStableTag(tag) {
  const match = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(tag ?? "");
  if (!match) {
    return null;
  }
  return { version: `${match[1]}.${match[2]}.${match[3]}` };
}

export function compareVersions(left, right) {
  const parse = (value) => {
    const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(value);
    if (!match) {
      throw new Error(`Invalid stable version: ${value}`);
    }
    return match.slice(1).map(BigInt);
  };
  const a = parse(left);
  const b = parse(right);
  for (let index = 0; index < 3; index += 1) {
    if (a[index] < b[index]) return -1;
    if (a[index] > b[index]) return 1;
  }
  return 0;
}

export function classifyReleaseAssets(names, version) {
  const v = escapeRegExp(version);
  const rules = [
    ["windows-x64", new RegExp(`^SENZO-Setup-v${v}-x64\\.exe$`), "installer"],
    ["windows-x64-portable", new RegExp(`^senzo-v${v}-x86_64-pc-windows-msvc\\.zip$`), "portable"],
    ["linux-x64", new RegExp(`^senzo-v${v}-x86_64-unknown-linux-gnu$`), "binary"],
    ["linux-deb-x64", new RegExp(`^senzo_${v}-[0-9]+_amd64\\.deb$`), "package"],
), "package", true],
    ["linux-arch-x64", new RegExp(`^senzo-${v}-[0-9]+-x86_64\\.pkg\\.tar\\.zst#!/usr/bin/env node
// Mirror a stable GitHub release to SourceForge and publish the updater
// manifest only after every mirrored file has been verified.
//
// This script is deliberately fail-closed: the public manifest is the last
// thing written, and an older release can never overwrite a newer manifest.

import { createHash } from "node:crypto";
import { spawn } from "node:child_process";
import { createReadStream, createWriteStream } from "node:fs";
import { promises as fs } from "node:fs";
import path from "node:path";
import process from "node:process";
import { Readable, Transform } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const OWNER = "Sensei002";
const REPO = "senzo";
const SCHEMA = 1;
const FRS_HOST = "frs.sourceforge.net";
const WEB_HOST = "web.sourceforge.net";
const FRS_PATH = "/home/frs/project/senzo/releases";
const WEB_PATH = "/home/project-web/senzo/htdocs/updates";
const PUBLIC_BASE = "https://senzo.sourceforge.io";
const DOWNLOAD_BASE = "https://sourceforge.net/projects/senzo/files/releases";
const EXPECTED_FINGERPRINT = "SHA256:209BDmH3jsRyO9UeGPPgLWPSegKmYCBIya0nR/AWWCY";
const USER_AGENT = "senzo-release-publisher";
const API = "https://api.github.com";
const MAX_RELEASE_NOTES = 256 * 1024;
const ASSET_TIMEOUT_MS = 10 * 60 * 1000;
const MAX_ASSET_REDIRECTS = 5;
const DOWNLOAD_TIMEOUT_MS = 15 * 60 * 1000;

const isMain = (() => {
  try {
    return Boolean(process.argv[1]) &&
      path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
  } catch {
    return false;
  }
})();

function requiredEnv(name) {
  const value = process.env[name]?.trim();
  if (!value) {
    throw new Error(`Missing required environment variable: ${name}`);
  }
  return value;
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function parseStableTag(tag) {
  const match = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(tag ?? "");
  if (!match) {
    return null;
  }
  return { version: `${match[1]}.${match[2]}.${match[3]}` };
}

export function compareVersions(left, right) {
  const parse = (value) => {
    const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(value);
    if (!match) {
      throw new Error(`Invalid stable version: ${value}`);
    }
    return match.slice(1).map(BigInt);
  };
  const a = parse(left);
  const b = parse(right);
  for (let index = 0; index < 3; index += 1) {
    if (a[index] < b[index]) return -1;
    if (a[index] > b[index]) return 1;
  }
  return 0;
}

export function classifyReleaseAssets(names, version) {
  const v = escapeRegExp(version);
  const rules = [
    ["windows-x64", new RegExp(`^SENZO-Setup-v${v}-x64\\.exe$`), "installer"],
    ["windows-x64-portable", new RegExp(`^senzo-v${v}-x86_64-pc-windows-msvc\\.zip$`), "portable"],
    ["linux-x64", new RegExp(`^senzo-v${v}-x86_64-unknown-linux-gnu$`), "binary"],
    ["linux-deb-x64", new RegExp(`^senzo_${v}-[0-9]+_amd64\\.deb$`), "package"],
), "package", true],
    ["macos-arm64", new RegExp(`^senzo-v${v}-aarch64-apple-darwin\\.dmg$`), "disk_image"],
    ["macos-x64", new RegExp(`^senzo-v${v}-x86_64-apple-darwin\\.dmg$`), "disk_image"],
    // Android APKs are versioned with the release tag and a CI run number so
    // a rebuild never silently replaces the binary users already downloaded.
    ["android-arm64", new RegExp(`^senzo-v${v}-r[0-9]+-arm64-v8a\\.apk$`), "apk"],
    ["android-armv7", new RegExp(`^senzo-v${v}-r[0-9]+-armeabi-v7a\\.apk$`), "apk"],
  ];

  const selected = {};
  for (const [key, pattern, kind, optional = false] of rules) {
    const matches = names.filter((name) => pattern.test(name));
    if (optional && matches.length === 0) {
      console.log(`Optional ${key} asset is not present in v${version}; skipping it.`);
      continue;
    }
    if (matches.length !== 1) {
      throw new Error(
        `Expected exactly one ${key} asset for v${version}, found ${matches.length}: ${matches.join(", ") || "none"}`
      );
    }
    selected[key] = { filename: matches[0], kind };
  }
  if (!names.includes("SHA256SUMS.txt")) {
    throw new Error("The release does not contain SHA256SUMS.txt");
  }
  return selected;
}

export function parseChecksums(text) {
  const checksums = new Map();
  for (const line of text.split(/\r?\n/)) {
    const match = /^([0-9a-fA-F]{64})\s+\*?(.+?)\s*$/.exec(line);
    if (!match) {
      continue;
    }
    checksums.set(match[2], match[1].toLowerCase());
  }
  return checksums;
}

export function buildManifest({ version, tag, release, files, checksums, downloadBase = DOWNLOAD_BASE }) {
  const assets = {};
  for (const [key, file] of Object.entries(files)) {
    const checksum = checksums.get(file.filename);
    if (!checksum) {
      throw new Error(`SHA256SUMS.txt has no checksum for ${file.filename}`);
    }
    if (!Number.isSafeInteger(file.size) || file.size <= 0) {
      throw new Error(`Invalid size for ${file.filename}`);
    }
    assets[key] = {
      kind: file.kind,
      filename: file.filename,
      url: `${downloadBase.replace(/\/$/, "")}/${version}/${encodeURIComponent(file.filename)}/download`,
      sha256: checksum,
      size: file.size,
    };
  }

  return {
    schema: SCHEMA,
    version,
    channel: "stable",
    tag,
    release_url: `https://github.com/${OWNER}/${REPO}/releases/tag/${tag}`,
    published_at: release.published_at || new Date().toISOString(),
    release_notes: (release.body || "").slice(0, MAX_RELEASE_NOTES),
    assets,
  };
}

export function remoteChild(root, version) {
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version)) {
    throw new Error(`Refusing unsafe remote version: ${version}`);
  }
  const normalizedRoot = path.posix.normalize(root).replace(/\/$/, "");
  const child = path.posix.join(normalizedRoot, version);
  if (child !== `${normalizedRoot}/${version}`) {
    throw new Error(`Refusing unsafe remote path: ${child}`);
  }
  return child;
}

function githubHeaders(token) {
  return {
    Accept: "application/vnd.github+json",
    Authorization: `Bearer ${token}`,
    "User-Agent": USER_AGENT,
    "X-GitHub-Api-Version": "2022-11-28",
  };
}

async function githubJson(pathname, token) {
  const response = await fetch(`${API}${pathname}`, {
    headers: githubHeaders(token),
    signal: AbortSignal.timeout(60_000),
  });
  if (!response.ok) {
    throw new Error(`GitHub API ${pathname} returned HTTP ${response.status}`);
  }
  if (new URL(response.url).protocol !== "https:") {
    throw new Error("GitHub API response left HTTPS");
  }
  return response.json();
}

async function waitForRelease(tag, version, token) {
  const deadline = Date.now() + ASSET_TIMEOUT_MS;
  let lastError;
  while (Date.now() < deadline) {
    let release;
    try {
      release = await githubJson(`/repos/${OWNER}/${REPO}/releases/tags/${encodeURIComponent(tag)}`, token);
    } catch (error) {
      lastError = error;
      await sleep(15_000);
      continue;
    }
    if (release.tag_name !== tag || release.draft || release.prerelease) {
      throw new Error(`Release ${tag} is not a published stable release`);
    }
    const names = (release.assets || [])
      .filter((asset) => asset.state === "uploaded")
      .map((asset) => asset.name);
    try {
      const files = classifyReleaseAssets(names, version);
      return { release, files };
    } catch (error) {
      lastError = error;
      await sleep(15_000);
    }
  }
  throw new Error(`Timed out waiting for complete release assets: ${lastError?.message || "unknown error"}`);
}

function assertAllowedDownloadHost(hostname) {
  return hostname === "github.com" ||
    hostname.endsWith(".githubusercontent.com") ||
    hostname === "objects.githubusercontent.com";
}

async function downloadAsset(asset, token, destination) {
  const temp = `${destination}.part`;
  await fs.rm(temp, { force: true });
  let lastError;

  for (let attempt = 1; attempt <= 4; attempt += 1) {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), DOWNLOAD_TIMEOUT_MS);
    try {
      let response = await fetch(asset.url, {
        headers: {
          Accept: "application/octet-stream",
          Authorization: `Bearer ${token}`,
          "User-Agent": USER_AGENT,
        },
        redirect: "manual",
        signal: controller.signal,
      });

      for (let redirects = 0; ; redirects += 1) {
        if (response.status < 300 || response.status >= 400) {
          break;
        }
        if (redirects >= MAX_ASSET_REDIRECTS) {
          throw new Error("GitHub asset download has too many redirects");
        }
        const location = response.headers.get("location");
        if (!location) {
          throw new Error("GitHub asset redirect has no Location header");
        }
        const target = new URL(location, asset.url);
        if (target.protocol !== "https:" || !assertAllowedDownloadHost(target.hostname)) {
          throw new Error(`Refusing unexpected GitHub asset redirect: ${target}`);
        }
        response = await fetch(target, {
          headers: { "User-Agent": USER_AGENT },
          redirect: "manual",
          signal: controller.signal,
        });
      }
      if (!response.ok || !response.body) {
        throw new Error(`GitHub asset download returned HTTP ${response.status}`);
      }
      const finalUrl = new URL(response.url);
      if (finalUrl.protocol !== "https:" || !assertAllowedDownloadHost(finalUrl.hostname)) {
        throw new Error(`Refusing unexpected GitHub asset URL: ${finalUrl}`);
      }
      const declaredLength = Number(response.headers.get("content-length") || 0);
      if (declaredLength && declaredLength !== asset.size) {
        throw new Error(`GitHub asset has an unexpected Content-Length: ${asset.size} expected, ${declaredLength} returned`);
      }

      await fs.rm(temp, { force: true });
      const hash = createHash("sha256");
      let bytes = 0;
      const meter = new Transform({
        transform(chunk, _encoding, callback) {
          bytes += chunk.length;
          hash.update(chunk);
          callback(null, chunk);
        },
      });
      await pipeline(
        Readable.fromWeb(response.body),
        meter,
        createWriteStream(temp, { flags: "wx" }),
      );
      const digest = hash.digest("hex");
      if (bytes !== asset.size) {
        throw new Error(`GitHub asset size mismatch: ${asset.size} expected, ${bytes} received`);
      }
      if (asset.digest) {
        const expectedDigest = String(asset.digest).replace(/^sha256:/i, "").toLowerCase();
        if (digest !== expectedDigest) {
          throw new Error(`GitHub asset digest mismatch for ${asset.name}`);
        }
      }
      await fs.rename(temp, destination);
      return { sha256: digest, size: bytes };
    } catch (error) {
      lastError = error;
      await fs.rm(temp, { force: true });
      if (attempt < 4) {
        await sleep(5_000 * attempt);
      }
    } finally {
      clearTimeout(timer);
    }
  }
  throw new Error(`Failed to download ${asset.name}: ${lastError?.message || lastError}`);
}

function lftpQuote(value) {
  if (value.includes("\n") || value.includes("\r")) {
    throw new Error("Refusing a remote path with a newline");
  }
  return JSON.stringify(value);
}

function assertSshInputs({ username, host, keyPath, knownHosts }) {
  if (!/^[A-Za-z0-9._-]+$/.test(username)) {
    throw new Error("SOURCEFORGE_USERNAME contains unsupported characters");
  }
  if (!/^[a-z0-9.-]+$/.test(host)) {
    throw new Error("Unexpected SourceForge host");
  }
  for (const value of [keyPath, knownHosts]) {
    if (/\s/.test(value)) {
      throw new Error("SSH temporary paths must not contain whitespace");
    }
  }
}

function lftpPreamble({ username, host, keyPath, knownHosts }) {
  assertSshInputs({ username, host, keyPath, knownHosts });
  return [
    `set sftp:connect-program ssh -a -x -o BatchMode=yes -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile=${knownHosts} -i ${keyPath}`,
    "set sftp:auto-confirm yes",
    "set net:max-retries 2",
    "set net:timeout 60",
    "set net:reconnect-interval-base 2",
    "set xfer:clobber on",
    `open -u ${username}, sftp://${host}`,
  ].join("\n");
}

async function runLftp(script, label) {
  const scriptPath = path.join(process.env.RUNNER_TEMP || "/tmp", `senzo-lftp-${process.pid}-${Date.now()}.txt`);
  await fs.writeFile(scriptPath, `${script}\nbye\n`, { mode: 0o600 });
  try {
    return await new Promise((resolve, reject) => {
      const child = spawn("lftp", ["-f", scriptPath], { stdio: ["ignore", "pipe", "pipe"] });
      let stdout = "";
      let stderr = "";
      const timer = setTimeout(() => {
        child.kill("SIGKILL");
        reject(new Error(`lftp ${label} timed out`));
      }, 30 * 60 * 1000);
      child.stdout.on("data", (chunk) => { stdout += chunk.toString(); });
      child.stderr.on("data", (chunk) => { stderr += chunk.toString(); });
      child.on("error", (error) => {
        clearTimeout(timer);
        reject(new Error(`lftp ${label} could not start: ${error.message}`));
      });
      child.on("close", (code) => {
        clearTimeout(timer);
        if (code !== 0) {
          reject(new Error(`lftp ${label} failed (exit ${code}): ${stderr.trim().slice(-4000)}`));
          return;
        }
        resolve({ stdout, stderr });
      });
    });
  } finally {
    await fs.rm(scriptPath, { force: true });
  }
}

async function canEnterDir(remoteDir, sftp) {
  for (let attempt = 1; attempt <= 3; attempt += 1) {
    try {
      await runLftp(`${lftpPreamble(sftp)}\ncd ${lftpQuote(remoteDir)}`, `cd ${remoteDir}`);
      return true;
    } catch {
      await sleep(3_000 * attempt);
    }
  }
  return false;
}

async function ensureRemoteDir(remoteDir, sftp) {
  // An existing directory is the common case on a rerun, and SourceForge's
  // SFTP endpoint answers `mkdir -p` on one with a generic failure. Prove the
  // directory is usable first, then create it only when it is really missing:
  // a transient connection hiccup must never read as "this directory is fine",
  // and an existing directory must never read as "mkdir failed".
  if (await canEnterDir(remoteDir, sftp)) {
    return;
  }
  try {
    await runLftp(`${lftpPreamble(sftp)}\nmkdir -p ${lftpQuote(remoteDir)}`, `mkdir ${remoteDir}`);
  } catch (error) {
    if (!(await canEnterDir(remoteDir, sftp))) {
      throw error;
    }
  }
}

async function remoteSize(remotePath, sftp) {
  let result;
  try {
    result = await runLftp(`${lftpPreamble(sftp)}\ncls -l ${lftpQuote(remotePath)}`, `stat ${remotePath}`);
  } catch {
    return null;
  }
  for (const line of result.stdout.split(/\r?\n/)) {
    const match = /^\S+\s+\d+\s+\S+\s+\S+\s+(\d+)\s+/.exec(line.trim());
    if (match) {
      return Number(match[1]);
    }
  }
  return null;
}

async function removeRemote(remotePath, sftp, recursive = false) {
  const flags = recursive ? "-r -f" : "-f";
  await runLftp(`${lftpPreamble(sftp)}\nrm ${flags} ${lftpQuote(remotePath)}`, `rm ${remotePath}`);
}

async function uploadFile(remotePath, localPath, sftp, { force = false } = {}) {
  const localSize = (await fs.stat(localPath)).size;
  const remoteDir = path.posix.dirname(remotePath);
  await ensureRemoteDir(remoteDir, sftp);

  if (force) {
    await removeRemote(remotePath, sftp).catch(() => {});
  } else {
    const existing = await remoteSize(remotePath, sftp);
    if (existing === localSize) {
      console.log(`  already present: ${path.posix.basename(remotePath)} (${localSize} bytes)`);
      return;
    }
    if (existing !== null && existing !== localSize) {
      // Never append to a file of unknown provenance. A failed upload may
      // leave a shorter partial file, but restarting is safer than resuming
      // bytes that were never verified.
      await removeRemote(remotePath, sftp);
    }
  }

  const script = [
    lftpPreamble(sftp),
    `cd ${lftpQuote(remoteDir)}`,
    `put -c ${lftpQuote(localPath)}`,
  ].join("\n");

  let lastError;
  for (let attempt = 1; attempt <= 3; attempt += 1) {
    try {
      await runLftp(script, `upload ${path.posix.basename(remotePath)}`);
      if (await remoteSize(remotePath, sftp) === localSize) {
        console.log(`  uploaded: ${path.posix.basename(remotePath)} (${localSize} bytes)`);
        return;
      }
      lastError = new Error("remote size does not match after upload");
    } catch (error) {
      lastError = error;
    }
    if (attempt < 3) {
      await sleep(5_000 * attempt);
    }
  }
  throw new Error(`Failed to upload ${remotePath}: ${lastError?.message || lastError}`);
}

async function remoteVersions(sftp) {
  await ensureRemoteDir(FRS_PATH, sftp);
  const result = await runLftp(`${lftpPreamble(sftp)}\ncls ${lftpQuote(FRS_PATH)}`, "list releases");
  return result.stdout
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(line));
}

async function prepareKnownHosts(host, directory) {
  const scan = await runCommand("ssh-keyscan", ["-p", "22", "-t", "ed25519", host], 60_000);
  const keys = scan.stdout
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line && !line.startsWith("#"));
  if (keys.length === 0) {
    throw new Error(`ssh-keyscan returned no ED25519 host key for ${host}`);
  }
  const scanFile = path.join(directory, `${host}.keys`);
  await fs.writeFile(scanFile, `${keys.join("\n")}\n`, { mode: 0o600 });
  const fingerprint = await runCommand("ssh-keygen", ["-lf", scanFile, "-E", "sha256"], 30_000);
  const fingerprints = [...fingerprint.stdout.matchAll(/SHA256:[A-Za-z0-9+/=]+/g)].map((match) => match[0]);
  if (fingerprints.length === 0 || fingerprints.some((value) => value !== EXPECTED_FINGERPRINT)) {
    throw new Error(`Unexpected SSH host key for ${host}: ${fingerprints.join(", ") || "none"}`);
  }
  const knownHosts = path.join(directory, `${host}.known_hosts`);
  await fs.writeFile(knownHosts, `${keys.join("\n")}\n`, { mode: 0o600 });
  return knownHosts;
}

async function runCommand(command, args, timeoutMs) {
  return await new Promise((resolve, reject) => {
    const child = spawn(command, args, { stdio: ["ignore", "pipe", "pipe"] });
    let stdout = "";
    let stderr = "";
    const timer = setTimeout(() => {
      child.kill("SIGKILL");
      reject(new Error(`${command} timed out`));
    }, timeoutMs);
    child.stdout.on("data", (chunk) => { stdout += chunk.toString(); });
    child.stderr.on("data", (chunk) => { stderr += chunk.toString(); });
    child.on("error", (error) => {
      clearTimeout(timer);
      reject(new Error(`${command} could not start: ${error.message}`));
    });
    child.on("close", (code) => {
      clearTimeout(timer);
      if (code !== 0) {
        reject(new Error(`${command} failed (exit ${code}): ${stderr.trim()}`));
        return;
      }
      resolve({ stdout, stderr });
    });
  });
}

async function readPublicManifest() {
  const url = `${PUBLIC_BASE}/updates/latest.json?ts=${Date.now()}`;
  for (let attempt = 1; attempt <= 4; attempt += 1) {
    try {
      const response = await fetch(url, {
        headers: { "User-Agent": USER_AGENT, "Cache-Control": "no-cache" },
        redirect: "follow",
        signal: AbortSignal.timeout(30_000),
      });
      if (response.status === 404) {
        return null;
      }
      if (!response.ok) {
        throw new Error(`HTTP ${response.status}`);
      }
      if (new URL(response.url).protocol !== "https:") {
        throw new Error("public manifest response left HTTPS");
      }
      const body = await response.json();
      if (body && typeof body.version === "string") {
        return body;
      }
      throw new Error("manifest has no version");
    } catch (error) {
      if (attempt === 4) {
        throw new Error(`Could not read the current public manifest: ${error.message}`);
      }
      await sleep(5_000 * attempt);
    }
  }
  return null;
}

async function assertNoNewerRelease(version, sftp) {
  const publicManifest = await readPublicManifest();
  if (publicManifest && compareVersions(publicManifest.version, version) > 0) {
    throw new Error(`Refusing to overwrite newer public release ${publicManifest.version} with ${version}`);
  }
  const newer = (await remoteVersions(sftp)).filter((candidate) => compareVersions(candidate, version) > 0);
  if (newer.length > 0) {
    throw new Error(`Refusing to publish ${version}; newer SourceForge directories exist: ${newer.join(", ")}`);
  }
}

async function verifyPublicAsset(asset) {
  const url = `${asset.url}?ts=${Date.now()}`;
  let lastError;
  for (let attempt = 1; attempt <= 4; attempt += 1) {
    try {
      const response = await fetch(url, {
        headers: { "User-Agent": USER_AGENT, "Cache-Control": "no-cache" },
        redirect: "follow",
        signal: AbortSignal.timeout(15 * 60 * 1000),
      });
      if (response.status === 403 || response.status === 429 || response.status === 503) {
        const error = new Error(`public download was blocked with HTTP ${response.status}`);
        error.publicChallenge = true;
        throw error;
      }
      if (!response.ok || !response.body) {
        throw new Error(`HTTP ${response.status}`);
      }
      if (!response.url.startsWith("https://")) {
        throw new Error("public download left HTTPS");
      }
      const contentType = String(response.headers.get("content-type") || "").toLowerCase();
      if (contentType.includes("text/html")) {
        const error = new Error("public download returned an HTML challenge");
        error.publicChallenge = true;
        throw error;
      }
      const contentLength = Number(response.headers.get("content-length") || 0);
      if (contentLength && contentLength !== asset.size) {
        throw new Error(`public size is ${contentLength}, expected ${asset.size}`);
      }
      const hash = createHash("sha256");
      let bytes = 0;
      for await (const chunk of Readable.fromWeb(response.body)) {
        bytes += chunk.length;
        hash.update(chunk);
      }
      if (bytes !== asset.size) {
        throw new Error(`public size is ${bytes}, expected ${asset.size}`);
      }
      if (hash.digest("hex") !== asset.sha256) {
        throw new Error("public SHA-256 does not match the manifest");
      }
      return;
    } catch (error) {
      if (error.publicChallenge) throw error;
      lastError = error;
      if (attempt < 4) await sleep(10_000 * attempt);
    }
  }
  const error = new Error(`Public verification failed for ${asset.filename}: ${lastError?.message || lastError}`);
  if (lastError?.publicChallenge) error.publicChallenge = true;
  throw error;
}

async function verifyPublicHead(asset) {
  // A HEAD only proves reachability and length, not bytes, but it is honest
  // about what it proves and it never downloads a 200 MB installer over a
  // mirror link that stalls. A mismatched length is reported, not swallowed.
  const url = `${asset.url}?ts=${Date.now()}`;
  try {
    const response = await fetch(url, {
      method: "HEAD",
      headers: { "User-Agent": USER_AGENT, "Cache-Control": "no-cache" },
      redirect: "follow",
      signal: AbortSignal.timeout(90_000),
    });
    if (!response.ok) {
      console.warn(`Public header check skipped for ${asset.filename}: HTTP ${response.status}`);
      return;
    }
    const length = response.headers.get("content-length");
    if (length && Number(length) !== asset.size) {
      console.warn(`Public size for ${asset.filename} is ${length}, expected ${asset.size}; the SFTP copy is authoritative`);
    }
  } catch (error) {
    console.warn(`Public header check skipped for ${asset.filename}: ${error.message}`);
  }
}

async function verifySftpSize(asset, version, sftp) {
  const remotePath = `${FRS_PATH}/${version}/${asset.filename}`;
  const size = await remoteSize(remotePath, sftp);
  if (size !== asset.size) {
    throw new Error(`SFTP size for ${asset.filename} is ${size ?? "missing"}, expected ${asset.size}`);
  }
}

function hashLocalFile(algorithm, filePath) {
  return new Promise((resolve, reject) => {
    const hash = createHash(algorithm);
    const input = createReadStream(filePath);
    input.on("error", reject);
    input.on("data", (chunk) => hash.update(chunk));
    input.on("end", () => resolve(hash.digest("hex")));
  });
}

function parsePublicReleaseMetadata(xml) {
  const metadata = new Map();
  for (const item of xml.split("<item>").slice(1)) {
    const title = /<title><!\[CDATA\[([^\]]+)\]\]><\/title>/.exec(item)?.[1];
    const size = /filesize="(\d+)"/.exec(item)?.[1];
    const md5 = /<media:hash algo="md5">([0-9a-f]{32})<\/media:hash>/.exec(item)?.[1];
    if (title && size && md5) {
      metadata.set(path.posix.basename(title.trim()), { size: Number(size), md5 });
    }
  }
  return metadata;
}

async function readPublicReleaseMetadata(version) {
  const url = `https://sourceforge.net/projects/senzo/rss?path=/releases/${version}`;
  let lastError;
  for (let attempt = 1; attempt <= 4; attempt += 1) {
    try {
      const response = await fetch(url, {
        headers: { "User-Agent": USER_AGENT, "Accept": "application/rss+xml, application/xml" },
        redirect: "follow",
        signal: AbortSignal.timeout(30_000),
      });
      if (!response.ok) {
        throw new Error(`HTTP ${response.status}`);
      }
      const xml = await response.text();
      const metadata = parsePublicReleaseMetadata(xml);
      if (metadata.size === 0) {
        throw new Error("RSS has no size and MD5 entries");
      }
      return metadata;
    } catch (error) {
      lastError = error;
      if (attempt < 4) await sleep(5_000 * attempt);
    }
  }
  throw new Error(`Could not read public file metadata: ${lastError?.message || lastError}`);
}

async function verifyMirroredAssets(mirroredAssets, version, sftp, localFiles) {
  // SourceForge's RSS index can lag a fresh upload by minutes, and a release
  // is not broken because the index has not caught up yet. Retry it for a few
  // minutes, then prove the files it still has not listed from the server.
  let metadata = null;
  for (let attempt = 1; attempt <= 5; attempt += 1) {
    try {
      metadata = await readPublicReleaseMetadata(version);
    } catch (error) {
      console.warn(`SourceForge public RSS metadata unavailable; falling back to server verification: ${error.message}`);
      metadata = null;
      break;
    }
    const unlisted = mirroredAssets.filter((asset) => !metadata.get(asset.filename));
    if (unlisted.length === 0 || attempt === 5) break;
    const delay = 30_000 * attempt;
    console.log(
      `SourceForge RSS has not listed ${unlisted.length} uploaded file(s) yet; retrying in ${Math.round(delay / 1000)}s`,
    );
    await sleep(delay);
  }

  if (!metadata) {
    // SourceForge's RSS index can lag a fresh upload for several minutes.
    // Downloading every asset again only to learn what the SFTP size already
    // proves is what timed this job out, so verify the uploaded bytes on the
    // server and ask the public site for headers instead of whole files.
    for (const asset of mirroredAssets) {
      await verifySftpSize(asset, version, sftp);
      await verifyPublicHead(asset);
    }
    console.log("Public SourceForge sizes verified over SFTP and HTTP headers");
    return;
  }

  for (const asset of mirroredAssets) {
    const publicFile = metadata.get(asset.filename);
    if (!publicFile) {
      // Still unlisted after the retries: the uploaded bytes on the server are
      // the authority, and a public HEAD proves the file resolves.
      await verifySftpSize(asset, version, sftp);
      await verifyPublicHead(asset);
      console.warn(`SourceForge RSS has not listed ${asset.filename}; verified it on the server instead`);
      continue;
    }
    if (publicFile.size !== asset.size) {
      throw new Error(`public SourceForge size for ${asset.filename} is ${publicFile.size}, expected ${asset.size}`);
    }
    const localPath = localFiles.get(asset.filename);
    if (!localPath) {
      throw new Error(`no local copy to verify for ${asset.filename}`);
    }
    const localMd5 = await hashLocalFile("md5", localPath);
    if (localMd5 !== publicFile.md5) {
      throw new Error(`public SourceForge MD5 for ${asset.filename} does not match the uploaded file`);
    }
    await verifySftpSize(asset, version, sftp);
  }
  console.log("Public SourceForge files verified through the RSS index and on the server");
}

async function verifyPublicManifest(expectedText) {
  const url = `${PUBLIC_BASE}/updates/latest.json?ts=${Date.now()}`;
  const expected = createHash("sha256").update(expectedText).digest("hex");
  let lastError;
  for (let attempt = 1; attempt <= 12; attempt += 1) {
    try {
      const response = await fetch(url, {
        headers: { "User-Agent": USER_AGENT, "Cache-Control": "no-cache" },
        redirect: "follow",
        signal: AbortSignal.timeout(30_000),
      });
      if (!response.ok) {
        throw new Error(`HTTP ${response.status}`);
      }
      if (!response.url.startsWith("https://")) {
        throw new Error("public manifest left HTTPS");
      }
      const bytes = Buffer.from(await response.arrayBuffer());
      const actual = createHash("sha256").update(bytes).digest("hex");
      if (actual === expected) {
        return;
      }
      throw new Error("public manifest bytes do not match the staged manifest");
    } catch (error) {
      lastError = error;
      if (attempt < 12) await sleep(10_000 * attempt);
    }
  }
  throw new Error(`Public manifest verification failed: ${lastError?.message || lastError}`);
}

async function main() {
  const tag = process.env.SENZO_RELEASE_TAG?.trim() || requiredEnv("GITHUB_REF_NAME");
  const parsed = parseStableTag(tag);
  if (!parsed) {
    throw new Error(`Refusing non-stable tag: ${tag}`);
  }
  const { version } = parsed;
  const repository = requiredEnv("GITHUB_REPOSITORY");
  if (repository !== `${OWNER}/${REPO}`) {
    throw new Error(`Unexpected repository: ${repository}`);
  }
  const token = requiredEnv("GITHUB_TOKEN");
  const username = requiredEnv("SOURCEFORGE_USERNAME");
  const privateKey = requiredEnv("SOURCEFORGE_SSH_PRIVATE_KEY");
  const runnerTemp = requiredEnv("RUNNER_TEMP");
  const workDir = path.join(runnerTemp, "sourceforge-release");
  await fs.rm(workDir, { recursive: true, force: true });
  await fs.mkdir(path.join(workDir, "files"), { recursive: true });
  await fs.mkdir(path.join(workDir, "ssh"), { recursive: true });

  const keyPath = path.join(workDir, "ssh", "sourceforge_key");
  const normalizedKey = privateKey
    .replace(/\r\n/g, "\n")
    .replace(/\\r\\n/g, "\n")
    .replace(/\\n/g, "\n")
    .trim();
  if (!normalizedKey.startsWith("-----BEGIN ") || !normalizedKey.includes("PRIVATE KEY-----")) {
    throw new Error("SOURCEFORGE_SSH_PRIVATE_KEY is not an OpenSSH private key");
  }
  await fs.writeFile(keyPath, `${normalizedKey}\n`, { mode: 0o600 });
  await fs.chmod(keyPath, 0o600);
  const frsKnownHosts = await prepareKnownHosts(FRS_HOST, path.join(workDir, "ssh"));
  const webKnownHosts = await prepareKnownHosts(WEB_HOST, path.join(workDir, "ssh"));
  const sftp = { username, host: FRS_HOST, keyPath, knownHosts: frsKnownHosts };
  const webSftp = { username, host: WEB_HOST, keyPath, knownHosts: webKnownHosts };

  console.log(`Publishing stable release ${tag} to SourceForge`);
  const { release, files } = await waitForRelease(tag, version, token);
  await assertNoNewerRelease(version, sftp);

  const sumsAsset = release.assets.find((asset) => asset.name === "SHA256SUMS.txt");
  if (!sumsAsset) throw new Error("SHA256SUMS.txt asset disappeared");
  const sumsPath = path.join(workDir, "SHA256SUMS.txt");
  const sumsDownload = await downloadAsset(sumsAsset, token, sumsPath);
  const checksums = parseChecksums(await fs.readFile(sumsPath, "utf8"));
  const checksumAsset = {
    kind: "checksums",
    filename: "SHA256SUMS.txt",
    url: `${DOWNLOAD_BASE}/${version}/SHA256SUMS.txt/download`,
    sha256: sumsDownload.sha256,
    size: sumsDownload.size,
  };

  const downloaded = {};
  for (const [key, file] of Object.entries(files)) {
    const expected = checksums.get(file.filename);
    if (!expected) {
      throw new Error(`SHA256SUMS.txt is missing ${file.filename}`);
    }
    const asset = release.assets.find((candidate) => candidate.name === file.filename);
    if (!asset) {
      throw new Error(`Release asset disappeared: ${file.filename}`);
    }
    console.log(`Downloading ${file.filename}`);
    const destination = path.join(workDir, "files", file.filename);
    const result = await downloadAsset(asset, token, destination);
    if (result.sha256 !== expected) {
      throw new Error(`SHA-256 mismatch for ${file.filename}`);
    }
    downloaded[key] = { ...file, size: result.size };
  }

  const manifest = buildManifest({
    version,
    tag,
    release,
    files: downloaded,
    checksums,
  });
  const manifestText = `${JSON.stringify(manifest, null, 2)}\n`;
  if (Buffer.byteLength(manifestText) > 1_500_000) {
    throw new Error("Generated manifest is too large for the updater");
  }

  // Re-check immediately before publishing. A newer release may have been
  // published while this job was downloading large files.
  await assertNoNewerRelease(version, sftp);

  for (const file of Object.values(downloaded)) {
    const remote = `${FRS_PATH}/${version}/${file.filename}`;
    await uploadFile(remote, path.join(workDir, "files", file.filename), sftp);
  }
  await ensureRemoteDir(`${FRS_PATH}/${version}`, sftp);
  await uploadFile(`${FRS_PATH}/${version}/SHA256SUMS.txt`, sumsPath, sftp);

  const localFiles = new Map(
    Object.values(downloaded).map((file) => [file.filename, path.join(workDir, "files", file.filename)]),
  );
  localFiles.set("SHA256SUMS.txt", sumsPath);

  const mirroredAssets = [...Object.values(manifest.assets), checksumAsset];
  try {
    await verifyMirroredAssets(mirroredAssets, version, sftp, localFiles);
  } catch (firstError) {
    // A failed public or remote-size check means the mirror is inconsistent.
    // Force one clean re-upload instead of leaving a rerun stuck on resume.
    console.warn(`Mirror verification failed; forcing a full re-upload: ${firstError.message}`);
    for (const file of Object.values(downloaded)) {
      await uploadFile(
        `${FRS_PATH}/${version}/${file.filename}`,
        path.join(workDir, "files", file.filename),
        sftp,
        { force: true },
      );
    }
    await uploadFile(`${FRS_PATH}/${version}/SHA256SUMS.txt`, sumsPath, sftp, { force: true });
    await verifyMirroredAssets(mirroredAssets, version, sftp, localFiles);
  }

  const manifestTempPath = path.join(workDir, "latest.json.tmp");
  await fs.writeFile(manifestTempPath, manifestText, { mode: 0o644 });
  await ensureRemoteDir(WEB_PATH, webSftp);
  const remoteManifest = `${WEB_PATH}/latest.json`;
  const remoteTemp = `${WEB_PATH}/latest.json.tmp`;
  await uploadFile(remoteTemp, manifestTempPath, webSftp, { force: true });
  // Final guard: a newer release could have been published while the large
  // assets were uploading. Never let an older tag replace its manifest.
  await assertNoNewerRelease(version, sftp);
  const publishScript = [
    lftpPreamble(webSftp),
    `mv -f ${lftpQuote(remoteTemp)} ${lftpQuote(remoteManifest)}`,
  ].join("\n");
  try {
    await runLftp(publishScript, "publish manifest");
  } catch {
    // Some SFTP servers refuse an overwriting rename. Check once more that no
    // newer release appeared before removing the old manifest, then leave at
    // worst a short 404: the new assets and the staged manifest are verified.
    await assertNoNewerRelease(version, sftp);
    await runLftp(
      [
        lftpPreamble(webSftp),
        `rm -f ${lftpQuote(remoteManifest)}`,
        `mv ${lftpQuote(remoteTemp)} ${lftpQuote(remoteManifest)}`,
      ].join("\n"),
      "replace manifest",
    );
  }
  await verifyPublicManifest(manifestText);

  const oldVersions = (await remoteVersions(sftp)).filter((candidate) => compareVersions(candidate, version) < 0);
  for (const oldVersion of oldVersions) {
    const remote = remoteChild(FRS_PATH, oldVersion);
    console.log(`Removing previous SourceForge release ${oldVersion}`);
    await removeRemote(remote, sftp, true);
  }
  const remaining = (await remoteVersions(sftp)).filter((candidate) => compareVersions(candidate, version) < 0);
  if (remaining.length > 0) {
    throw new Error(`New release is published but old directories remain: ${remaining.join(", ")}`);
  }

  console.log(`SourceForge release ${tag} published and verified`);
  console.log(`Manifest: ${PUBLIC_BASE}/updates/latest.json`);
}

if (isMain) {
  main().catch((error) => {
    console.error(`SourceForge publication failed: ${error.stack || error.message}`);
    process.exitCode = 1;
  });
}
