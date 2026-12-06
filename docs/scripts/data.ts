// Writes what the site's reference reads into docs/.data/:
//   packs.json  `claude-forge pack dump` (spec 11.38): the loaded packs, each with its manifest and every item of
//               every kind, as {file, value}. The dump fails when the packs do not load.
//   cli.json    `claude-forge --help` and the --help of every command and subcommand clap lists.
// The JSON Schemas are read from the committed schemas/ (02.50) and the spec chapters from spec/ when the pages
// render. The binary is $FORGE_BIN when set, else this checkout's, built with cargo.
import { execFileSync } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dir, "..", "..");
const out = join(root, "docs", ".data");

function binary(): string {
  if (process.env.FORGE_BIN) return process.env.FORGE_BIN;
  execFileSync("cargo", ["build", "--quiet", "--locked", "-p", "forge-cli", "--bin", "claude-forge"], { cwd: root, stdio: "inherit" });
  const meta = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 }));
  return join(meta.target_directory, "debug", "claude-forge");
}

const bin = binary();
const run = (args: string[]) => execFileSync(bin, args, { cwd: root, encoding: "utf8", maxBuffer: 256 << 20 });

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
writeFileSync(join(out, "packs.json"), run(["pack", "dump"]));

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

console.log(`docs data: ${out} (${cli.length} commands, from ${bin})`);
