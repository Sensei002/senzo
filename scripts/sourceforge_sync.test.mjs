import assert from "node:assert/strict";
import test from "node:test";

import {
  buildManifest,
  classifyReleaseAssets,
  compareVersions,
  parseChecksums,
  parseStableTag,
  remoteChild,
} from "./sourceforge_sync.mjs";

const VERSION = "0.1.9";
const TAG = `v${VERSION}`;
const names = [
  "SENZO-Setup-v0.1.9-x64.exe",
  "senzo-v0.1.9-x86_64-pc-windows-msvc.zip",
  "senzo-v0.1.9-x86_64-unknown-linux-gnu",
  "senzo_0.1.9-1_amd64.deb",
  "senzo-0.1.9-1.fc44.x86_64.rpm",
  "senzo-0.1.9-1-x86_64.pkg.tar.zst",
  "senzo-v0.1.9-aarch64-apple-darwin.dmg",
  "senzo-v0.1.9-x86_64-apple-darwin.dmg",
  "SHA256SUMS.txt",
  "senzo-v0.1.9-r68-arm64-v8a.apk",
  "senzo-v0.1.9-r68-armeabi-v7a.apk",
];

test("accepts only canonical stable tags", () => {
  assert.deepEqual(parseStableTag("v0.1.9"), { version: "0.1.9" });
  for (const tag of ["0.1.9", "v0.1.9-beta", "v01.2.3", "v1.2", "v1.2.3.4"]) {
    assert.equal(parseStableTag(tag), null, tag);
  }
});

test("orders versions numerically", () => {
  assert.equal(compareVersions("0.1.10", "0.1.9"), 1);
  assert.equal(compareVersions("0.1.9", "0.1.10"), -1);
  assert.equal(compareVersions("0.1.9", "0.1.9"), 0);
});

test("classifies every desktop and Android release asset", () => {
  const files = classifyReleaseAssets(names, VERSION);
  assert.equal(files["windows-x64"].filename, "SENZO-Setup-v0.1.9-x64.exe");
  assert.equal(files["linux-x64"].kind, "binary");
  assert.equal(files["macos-arm64"].kind, "disk_image");
  assert.equal(files["linux-arch-x64"].filename, "senzo-0.1.9-1-x86_64.pkg.tar.zst");
  assert.equal(files["android-arm64"].kind, "apk");
  assert.equal(files["android-arm64"].filename, "senzo-v0.1.9-r68-arm64-v8a.apk");
  assert.equal(files["android-armv7"].kind, "apk");
  assert.equal(files["android-armv7"].filename, "senzo-v0.1.9-r68-armeabi-v7a.apk");
  assert.deepEqual(Object.keys(files), [
    "windows-x64",
    "windows-x64-portable",
    "linux-x64",
    "linux-deb-x64",
    "linux-rpm-x64",
    "linux-arch-x64",
    "macos-arm64",
    "macos-x64",
    "android-arm64",
    "android-armv7",
  ]);
});

test("rejects a release with a missing asset", () => {
  assert.throws(
    () => classifyReleaseAssets(names.filter((name) => name !== "SHA256SUMS.txt"), VERSION),
    /SHA256SUMS\.txt/,
  );
});

test("parses GNU sha256sum output", () => {
  const sum = "a".repeat(64);
  const checksums = parseChecksums(`${sum}  SENZO-Setup-v0.1.9-x64.exe\n${"b".repeat(64)} *senzo.zip\n`);
  assert.equal(checksums.get("SENZO-Setup-v0.1.9-x64.exe"), sum);
  assert.equal(checksums.get("senzo.zip"), "b".repeat(64));
});

test("builds deterministic SourceForge URLs and keeps the GitHub notes URL", () => {
  const files = classifyReleaseAssets(names, VERSION);
  const checksums = new Map(
    Object.values(files).map((file, index) => [file.filename, (index + 1).toString(16).padStart(64, "0")]),
  );
  const sized = Object.fromEntries(
    Object.entries(files).map(([key, file], index) => [key, { ...file, size: 100 + index }]),
  );
  const manifest = buildManifest({
    version: VERSION,
    tag: TAG,
    release: {
      published_at: "2026-08-01T00:00:00Z",
      body: "Release notes",
    },
    files: sized,
    checksums,
  });

  assert.equal(manifest.channel, "stable");
  assert.equal(manifest.release_url, "https://github.com/Sensei002/senzo/releases/tag/v0.1.9");
  assert.equal(manifest.assets["windows-x64"].size, 100);
  assert.equal(
    manifest.assets["windows-x64"].url,
    "https://sourceforge.net/projects/senzo/files/releases/0.1.9/SENZO-Setup-v0.1.9-x64.exe/download",
  );
  assert.equal(manifest.assets["android-arm64"].kind, "apk");
  assert.equal(
    manifest.assets["android-arm64"].url,
    "https://sourceforge.net/projects/senzo/files/releases/0.1.9/senzo-v0.1.9-r68-arm64-v8a.apk/download",
  );
  assert.equal(manifest.release_notes, "Release notes");
});

test("refuses a path outside the release root", () => {
  assert.equal(remoteChild("/home/frs/project/senzo/releases", "0.1.9"), "/home/frs/project/senzo/releases/0.1.9");
  assert.throws(() => remoteChild("/home/frs/project/senzo/releases", "../0.1.9"), /unsafe/i);
});
