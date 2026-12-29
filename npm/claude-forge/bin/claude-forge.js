#!/usr/bin/env node
// Runs the claude-forge binary of this platform's package (an optional dependency, the
// one npm installs for this OS and CPU), passing arguments, stdio and the exit status on.
"use strict";

const { spawn } = require("node:child_process");

const PACKAGES = {
  "darwin arm64": "@maximedepachtere/claude-forge-darwin-arm64",
  "darwin x64": "@maximedepachtere/claude-forge-darwin-x64",
  "linux arm64": "@maximedepachtere/claude-forge-linux-arm64",
  "linux x64": "@maximedepachtere/claude-forge-linux-x64",
};
const INSTALL = "curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh";

function fail(message) {
  process.stderr.write(`claude-forge: ${message}\n`);
  process.exit(1);
}

const pkg = PACKAGES[`${process.platform} ${process.arch}`];
if (!pkg) fail(`no prebuilt binary for ${process.platform} ${process.arch}; install from source: cargo install --git https://github.com/mde-pach/claude-forge forge-cli`);

let bin;
try {
  bin = require.resolve(`${pkg}/bin/claude-forge`);
} catch {
  fail(`${pkg} is not installed (were optional dependencies omitted?). Reinstall claude-forge with optional dependencies, or install with: ${INSTALL}`);
}

// A signal sent to this process alone is the binary's to answer: this one ends as the binary does. It listens before
// the binary starts, so that no signal ends it alone; a listener runs once this script has, when `child` is set.
const SIGNALS = ["SIGINT", "SIGTERM", "SIGHUP"];
for (const signal of SIGNALS) process.on(signal, () => child.kill(signal));
const child = spawn(bin, process.argv.slice(2), { stdio: "inherit" });
child.on("error", (error) => fail(`cannot run ${bin}: ${error.message}`));
child.on("exit", (code, signal) => {
  if (!signal) process.exit(code);
  for (const held of SIGNALS) process.removeAllListeners(held);
  process.kill(process.pid, signal);
});
