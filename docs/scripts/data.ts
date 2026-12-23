// Writes what the site's reference reads into docs/.data/:
//   packs.json  `claude-forge pack dump` (spec 11.38): the loaded packs, each with its manifest and every item of
//               every kind, as {file, value}. The dump fails when the packs do not load.
//   cli.json    `claude-forge --help` and the --help of every command and subcommand clap lists.
// The JSON Schemas are read from the committed schemas/ (02.50) and the spec chapters from spec/ when the pages
// render. The binary is $FORGE_BIN when set, else this checkout's, built with cargo.
import { execFileSync } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { DATA, ROOT } from "../src/lib/data";

function binary(): string {
  if (process.env.FORGE_BIN) return process.env.FORGE_BIN;
  execFileSync("cargo", ["build", "--quiet", "--locked", "-p", "forge-cli", "--bin", "claude-forge"], { cwd: ROOT, stdio: "inherit" });
  const meta = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], { cwd: ROOT, encoding: "utf8", maxBuffer: 64 << 20 }));
  return join(meta.target_directory, "debug", "claude-forge");
}

const bin = binary();
const run = (args: string[]) => execFileSync(bin, args, { cwd: ROOT, encoding: "utf8", maxBuffer: 256 << 20 });

rmSync(DATA, { recursive: true, force: true });
mkdirSync(DATA, { recursive: true });
writeFileSync(join(DATA, "packs.json"), run(["pack", "dump"]));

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
writeFileSync(join(DATA, "cli.json"), JSON.stringify(cli, null, 2));

console.log(`docs data: ${DATA} (${cli.length} commands, from ${bin})`);
