#!/usr/bin/env node
// DMS-030: the root VERSION file is the single source of the release version.
// `sync` copies it into every manifest; `check` fails when any manifest drifts.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export const VERSION_FILES = [
  "Cargo.toml",
  "Cargo.lock",
  "package.json",
  "package-lock.json",
  "apps/desktop/package.json",
  "apps/desktop/src-tauri/tauri.conf.json",
];

const SEMVER = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

export function parseVersion(text) {
  const version = text.trim();
  if (!SEMVER.test(version)) {
    throw new Error(
      `VERSION must contain one MAJOR.MINOR.PATCH version, found ${JSON.stringify(version)}`,
    );
  }
  return version;
}

export function readVersion(root) {
  return parseVersion(readFileSync(join(root, "VERSION"), "utf8"));
}

const WORKSPACE_VERSION =
  /(\[workspace\.package\][^[]*?\nversion = ")([^"]*)(")/;
// Workspace members are the lockfile packages without a `source` (registry/git) line.
const LOCAL_LOCK_PACKAGE =
  /(\[\[package\]\]\nname = "[^"]+"\nversion = ")([^"]*)("\n(?!source = ))/g;

function jsonHandler(paths) {
  const at = (data, path) => path.reduce((node, key) => node?.[key], data);
  return {
    read: (text) => paths.map((path) => at(JSON.parse(text), path)),
    write: (text, version) => {
      const data = JSON.parse(text);
      for (const path of paths) {
        at(data, path.slice(0, -1))[path.at(-1)] = version;
      }
      return `${JSON.stringify(data, null, 2)}\n`;
    },
  };
}

const HANDLERS = {
  "Cargo.toml": {
    read: (text) => [text.match(WORKSPACE_VERSION)?.[2]],
    write: (text, version) => text.replace(WORKSPACE_VERSION, `$1${version}$3`),
  },
  "Cargo.lock": {
    read: (text) =>
      [...text.matchAll(LOCAL_LOCK_PACKAGE)].map((match) => match[2]),
    write: (text, version) =>
      text.replace(LOCAL_LOCK_PACKAGE, `$1${version}$3`),
  },
  "package.json": jsonHandler([["version"]]),
  "package-lock.json": jsonHandler([
    ["version"],
    ["packages", "", "version"],
    ["packages", "apps/desktop", "version"],
  ]),
  "apps/desktop/package.json": jsonHandler([["version"]]),
  "apps/desktop/src-tauri/tauri.conf.json": jsonHandler([["version"]]),
};

export function checkVersions(root) {
  const expected = readVersion(root);
  return VERSION_FILES.flatMap((file) => {
    const found = HANDLERS[file].read(readFileSync(join(root, file), "utf8"));
    const wrong =
      found.length === 0
        ? [undefined]
        : found.filter((version) => version !== expected);
    return wrong.map((actual) => ({ file, expected, actual }));
  });
}

export function syncVersions(root) {
  const version = readVersion(root);
  for (const file of VERSION_FILES) {
    const path = join(root, file);
    const text = readFileSync(path, "utf8");
    const updated = HANDLERS[file].write(text, version);
    if (updated !== text) {
      writeFileSync(path, updated);
    }
  }
  return version;
}

function main([command]) {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  if (command === "print") {
    console.log(readVersion(root));
  } else if (command === "sync") {
    console.log(`synced manifests to ${syncVersions(root)}`);
  } else if (command === "check") {
    const mismatches = checkVersions(root);
    for (const { file, expected, actual } of mismatches) {
      console.error(
        `${file}: expected ${expected}, found ${actual ?? "no version"}`,
      );
    }
    if (mismatches.length > 0) {
      console.error("run `make version-sync` after editing VERSION");
      process.exit(1);
    }
  } else {
    console.error("usage: node scripts/version.mjs <print|sync|check>");
    process.exit(2);
  }
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  main(process.argv.slice(2));
}
