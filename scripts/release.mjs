#!/usr/bin/env node
// Release a new version:  npm run release -- [patch|minor|major|1.2.3]
//
// 1. Bumps the version in package.json, src-tauri/tauri.conf.json, Cargo.toml, Cargo.lock.
// 2. Commits and creates the vX.Y.Z tag.
// 3. Pushes the branch and the tag to the remote (currently GitHub).
//    On the tag, GitHub Actions builds Windows + macOS and publishes a release with auto-update.

import { execSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

const sh = (cmd) => execSync(cmd, { stdio: ["ignore", "pipe", "inherit"] }).toString().trim();
const run = (cmd) => execSync(cmd, { stdio: "inherit" });

/**
 * Run fn as the repository owner (the login taken from the origin URL).
 * gh may have several accounts (e.g. a work one may be active): switch to the owner
 * only for the push and always switch back to the previously active account.
 */
export function asOwner(fn) {
  const url = sh("git remote get-url origin");
  const owner = url.match(/github\.com[/:]([^/]+)\//)?.[1];
  const active = sh("gh api user --jq .login");
  if (!owner || owner === active) return fn();
  console.log(`gh: temporarily ${active} → ${owner}`);
  run(`gh auth switch --hostname github.com --user ${owner}`);
  try {
    return fn();
  } finally {
    run(`gh auth switch --hostname github.com --user ${active}`);
    console.log(`gh: back to ${active}`);
  }
}

// npm run push — just push commits to GitHub as the owner
if (process.argv[2] === "--push-only") {
  asOwner(() => run(`git push origin ${sh("git rev-parse --abbrev-ref HEAD")}`));
  process.exit(0);
}

if (sh("git status --porcelain")) {
  console.error("You have uncommitted changes — commit them first.");
  process.exit(1);
}

const pkg = JSON.parse(readFileSync("package.json", "utf8"));
const [maj, min, pat] = pkg.version.split(".").map(Number);
const arg = process.argv[2] || "patch";
const next =
  arg === "major" ? `${maj + 1}.0.0`
  : arg === "minor" ? `${maj}.${min + 1}.0`
  : arg === "patch" ? `${maj}.${min}.${pat + 1}`
  : /^\d+\.\d+\.\d+$/.test(arg) ? arg
  : null;
if (!next) {
  console.error(`Unrecognized version "${arg}". Use patch, minor, major or X.Y.Z`);
  process.exit(1);
}

pkg.version = next;
writeFileSync("package.json", JSON.stringify(pkg, null, 2) + "\n");

const confPath = "src-tauri/tauri.conf.json";
const conf = JSON.parse(readFileSync(confPath, "utf8"));
conf.version = next;
writeFileSync(confPath, JSON.stringify(conf, null, 2) + "\n");

const cargoPath = "src-tauri/Cargo.toml";
writeFileSync(cargoPath, readFileSync(cargoPath, "utf8").replace(/^version = "[^"]+"/m, `version = "${next}"`));

const lockPath = "src-tauri/Cargo.lock";
writeFileSync(lockPath, readFileSync(lockPath, "utf8").replace(/(name = "ccdeck"\r?\nversion = )"[^"]+"/, `$1"${next}"`));

const lockPkg = "package-lock.json";
try {
  const lock = JSON.parse(readFileSync(lockPkg, "utf8"));
  lock.version = next;
  if (lock.packages?.[""]) lock.packages[""].version = next;
  writeFileSync(lockPkg, JSON.stringify(lock, null, 2) + "\n");
} catch {}

const tag = `v${next}`;
run(`git add -A`);
run(`git commit -m "Release ${tag}"`);
run(`git tag -a ${tag} -m "CC Deck ${tag}"`);

const branch = sh("git rev-parse --abbrev-ref HEAD");
asOwner(() => {
  run(`git push origin ${branch}`);
  run(`git push origin ${tag}`);
});
console.log(`\nDone: ${tag}. GitHub Actions is building it — the release will appear in ~15 minutes, and installed copies will offer to update.`);
