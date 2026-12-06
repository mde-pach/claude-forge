// Writes what the site's reference reads into docs/.data/:
//   packs.json  the bundled packs, in the shape of `claude-forge pack dump` (spec 11.38): each pack's manifest and
//               every item of every kind, as {file, value}. The packs are first loaded by the binary
//               (`claude-forge pack validate`), so the site builds only from packs Forge accepts.
//   cli.json    `claude-forge --help` and the --help of every command and subcommand clap lists.
//   schemas/    the JSON Schemas of every file kind and engine data name (02.50), from forge-packs' wire types.
// The spec chapters are read from spec/ when the pages render. The binary is $FORGE_BIN when set, else this
// checkout's, built with cargo.
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { parse } from "yaml";

const root = join(import.meta.dir, "..", "..");
const out = join(root, "docs", ".data");
const cargo = (args: string[]) => execFileSync("cargo", args, { cwd: root, stdio: "inherit" });

function binary(): string {
  if (process.env.FORGE_BIN) return process.env.FORGE_BIN;
  cargo(["build", "--quiet", "--locked", "-p", "forge-cli", "--bin", "claude-forge"]);
  const meta = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 }));
  return join(meta.target_directory, "debug", "claude-forge");
}

const bin = binary();
const run = (args: string[]) => execFileSync(bin, args, { cwd: root, encoding: "utf8", maxBuffer: 256 << 20 });

const validate = spawnSync(bin, ["pack", "validate"], { cwd: root, encoding: "utf8" });
if (validate.status !== 0) {
  console.error(`docs data: the packs do not load (claude-forge pack validate)\n${validate.stdout}${validate.stderr}`);
  process.exit(1);
}

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

// ---- packs.json -------------------------------------------------------------------------------------------------

const packsDir = join(root, "packs");
type Entry = { file: string; value: unknown };
const entry = (abs: string): Entry => ({ file: relative(root, abs), value: parse(readFileSync(abs, "utf8")) ?? {} });
const isDir = (p: string) => existsSync(p) && statSync(p).isDirectory();
const yamls = (dir: string) =>
  isDir(dir)
    ? readdirSync(dir)
        .filter((f) => f.endsWith(".yaml"))
        .sort()
    : [];
const stem = (f: string) => f.replace(/\.yaml$/, "");

const packs: Record<string, Record<string, unknown>> = {};
function walk(dir: string) {
  if (existsSync(join(dir, "pack.yaml"))) {
    const id = relative(packsDir, dir);
    const items = (kind: string, idOf: (s: string) => string) => Object.fromEntries(yamls(join(dir, kind)).map((f) => [idOf(stem(f)), entry(join(dir, kind, f))]));
    const setupsDir = join(dir, "setups");
    packs[id] = {
      manifest: entry(join(dir, "pack.yaml")),
      rules: items("rules", (s) => `${id}/${s}`),
      policies: items("policies", (s) => `${id}/${s}`),
      capabilities: items("capabilities", (s) => `${id}/${s}`),
      setups: Object.fromEntries(
        (isDir(setupsDir) ? readdirSync(setupsDir).sort() : []).filter((s) => existsSync(join(setupsDir, s, "setup.yaml"))).map((s) => [`${id}/${s}`, entry(join(setupsDir, s, "setup.yaml"))]),
      ),
      roles: items("roles", (s) => s),
      tools: items("tools", (s) => s),
      commands: items("commands", (s) => s),
    };
  }
  // a child pack is a directory with a pack.yaml directly inside its parent's (02 Definitions)
  for (const f of readdirSync(dir).sort()) {
    const p = join(dir, f);
    if (isDir(p) && existsSync(join(p, "pack.yaml"))) walk(p);
  }
}
for (const f of readdirSync(packsDir).sort()) if (existsSync(join(packsDir, f, "pack.yaml"))) walk(join(packsDir, f));
writeFileSync(join(out, "packs.json"), JSON.stringify({ packs }, null, 2));

// ---- cli.json ---------------------------------------------------------------------------------------------------

/** The subcommands clap lists under "Commands:" (hidden ones are not listed, so not documented). */
const subcommands = (help: string): string[] => {
  const section = help.split(/\nCommands:\n/)[1]?.split(/\n\n/)[0] ?? "";
  return section
    .split("\n")
    .map((l) => l.trim().split(/\s+/)[0] ?? "")
    .filter((c) => c && c !== "help");
};
const cli: { command: string; help: string }[] = [];
const visit = (path: string[]) => {
  const help = run([...path, "--help"]);
  cli.push({ command: path.join(" "), help });
  for (const c of subcommands(help)) visit([...path, c]);
};
visit([]);
writeFileSync(join(out, "cli.json"), JSON.stringify(cli, null, 2));

// ---- schemas/ ---------------------------------------------------------------------------------------------------

cargo(["run", "--quiet", "--locked", "-p", "forge-packs", "--example", "schemas", "--", join(out, "schemas")]);

console.log(`docs data: ${out} (${Object.keys(packs).length} packs, ${cli.length} commands, from ${bin})`);
