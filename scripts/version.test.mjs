// DMS-030: the root VERSION file drives every manifest version.
import assert from "node:assert/strict";
import {
  mkdtempSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
  cpSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import {
  checkVersions,
  parseVersion,
  readVersion,
  syncVersions,
  VERSION_FILES,
} from "./version.mjs";

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), "..");

function copyRepoManifests() {
  const root = mkdtempSync(join(tmpdir(), "dms-version-"));
  for (const file of ["VERSION", ...VERSION_FILES]) {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    cpSync(join(repoRoot, file), join(root, file));
  }
  return root;
}

test("parseVersion accepts plain semantic versions only", () => {
  assert.equal(parseVersion("1.2.3\n"), "1.2.3");
  assert.equal(parseVersion("  0.10.0  "), "0.10.0");
  for (const bad of [
    "",
    "1.2",
    "v1.2.3",
    "1.2.3-beta",
    "01.2.3",
    "1.2.3\n4.5.6",
  ]) {
    assert.throws(() => parseVersion(bad), /VERSION/, bad);
  }
});

test("the checked-in manifests match the VERSION file", () => {
  assert.deepEqual(checkVersions(repoRoot), []);
});

test("sync is a no-op when every manifest already matches", () => {
  const root = copyRepoManifests();
  const before = VERSION_FILES.map((file) =>
    readFileSync(join(root, file), "utf8"),
  );
  syncVersions(root);
  const after = VERSION_FILES.map((file) =>
    readFileSync(join(root, file), "utf8"),
  );
  assert.deepEqual(after, before);
});

test("a VERSION bump is reported until sync updates every manifest", () => {
  const root = copyRepoManifests();
  writeFileSync(join(root, "VERSION"), "9.8.7\n");

  const mismatches = checkVersions(root);
  assert.deepEqual(
    new Set(mismatches.map((entry) => entry.file)),
    new Set(VERSION_FILES),
  );
  assert.ok(mismatches.every((entry) => entry.expected === "9.8.7"));

  syncVersions(root);
  assert.equal(readVersion(root), "9.8.7");
  assert.deepEqual(checkVersions(root), []);

  const lock = readFileSync(join(root, "Cargo.lock"), "utf8");
  assert.match(lock, /name = "dmstudio-worker"\nversion = "9\.8\.7"/);
  assert.match(
    lock,
    /name = "serde"\nversion = "(?!9\.8\.7)/,
    "registry packages keep their versions",
  );
  const npmLock = JSON.parse(
    readFileSync(join(root, "package-lock.json"), "utf8"),
  );
  assert.equal(npmLock.version, "9.8.7");
  assert.equal(npmLock.packages[""].version, "9.8.7");
  assert.equal(npmLock.packages["apps/desktop"].version, "9.8.7");
  assert.notEqual(npmLock.packages["node_modules/react"].version, "9.8.7");
});

test("an invalid VERSION file is rejected before any manifest is written", () => {
  const root = copyRepoManifests();
  writeFileSync(join(root, "VERSION"), "next\n");
  const before = readFileSync(join(root, "Cargo.toml"), "utf8");
  assert.throws(() => syncVersions(root), /VERSION/);
  assert.equal(readFileSync(join(root, "Cargo.toml"), "utf8"), before);
});
