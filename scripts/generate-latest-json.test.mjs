import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { buildLatestManifest, readReleaseVersion, releaseAssetNames } from "./generate-latest-json.mjs";

const version = readReleaseVersion();
const tag = `v${version}`;
const repository = "eyotang/Metra";
const pubDate = "2026-01-01T00:00:00Z";
const names = releaseAssetNames(version);
const embeddedOnly = [names.macDmg, names.linuxDeb, names.windowsPortable];

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), "metra-feed-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const assetsDir = join(dir, "release-assets");
  const signaturesDir = join(dir, "signatures");
  mkdirSync(assetsDir);
  mkdirSync(signaturesDir);
  for (const file of Object.values(names)) {
    const packageName = file.replace(/\.sha256$/, "");
    const contents = file.endsWith(".sha256")
      ? `${createHash("sha256").update(packageName).digest("hex")}  ${packageName}\n`
      : file;
    writeFileSync(join(assetsDir, file), contents);
  }
  for (const file of embeddedOnly) {
    writeFileSync(join(signaturesDir, `${file}.sig`), `${file}.sig\n`);
  }
  return { assetsDir, signaturesDir, repository, tag, pubDate, version };
}

test("the release command embeds four signatures while publishing just the Windows installer signature", (t) => {
  const { assetsDir, signaturesDir } = fixture(t);
  const output = join(assetsDir, "latest.json");
  execFileSync(process.execPath, [
    join(import.meta.dirname, "generate-latest-json.mjs"),
    "--assets-dir", assetsDir, "--signatures-dir", signaturesDir, "--output", output,
    "--repository", repository, "--tag", tag, "--pub-date", pubDate,
  ]);
  const entry = (file) => ({
    url: `https://github.com/${repository}/releases/download/${tag}/${file}`,
    signature: `${file}.sig`,
  });
  assert.deepEqual(JSON.parse(readFileSync(output, "utf8")).platforms, {
    "windows-x86_64": entry(names.windowsInstaller),
    "windows-x86_64-portable": entry(names.windowsPortable),
    "darwin-universal": entry(names.macDmg),
    "linux-x86_64": entry(names.linuxDeb),
  });
  assert.deepEqual(readdirSync(assetsDir).sort(), [...Object.values(names), "latest.json"].sort());
});

test("legacy assets work without a signatures directory, but release generation requires every signature", (t) => {
  const options = fixture(t);
  const legacy = buildLatestManifest({ ...options, signaturesDir: undefined });
  assert.deepEqual(Object.keys(legacy.platforms), ["windows-x86_64"]);
  for (const file of embeddedOnly) {
    const path = join(options.signaturesDir, `${file}.sig`);
    rmSync(path);
    assert.throws(() => buildLatestManifest(options), { code: "ENOENT" });
    writeFileSync(path, " \n");
    assert.throws(() => buildLatestManifest(options), /Updater signature is empty/);
    writeFileSync(path, `${file}.sig`);
  }
});
