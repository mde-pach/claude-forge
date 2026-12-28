// After `astro build`:
//  1. every rule, policy, capability and catalogue of the dump has its own page and a row on its pack's page and its index;
//  2. every internal link of every page resolves to a built page, and its #fragment to an id on that page;
//  3. every pack, item, packs/ file and command-line flag the prose pages name in code exists;
//  4. every example that begins with `# packs/<file>` says only what that file says.
// Any of them failing fails the build.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, posix, relative } from "node:path";
import { parse } from "yaml";
import { DATA, ROOT } from "../src/lib/data";
import type { CliHelp, DumpPack } from "../src/lib/types";

const dist = join(ROOT, "docs", "dist");
const BASE = (process.env.DOCS_BASE ?? "/claude-forge").replace(/\/$/, "");
const page = (path: string): string => {
  const file = join(dist, path, "index.html");
  return existsSync(file) ? readFileSync(file, "utf8") : "";
};
const problems: string[] = [];

// ---- 1. every item has its pages ---------------------------------------------------------------------------------

const dump = JSON.parse(readFileSync(join(DATA, "packs.json"), "utf8")) as { packs: Record<string, DumpPack> };
const kinds = ["rules", "policies", "capabilities", "catalogues"] as const;
const indexes = Object.fromEntries(kinds.map((k) => [k, page(join("packs", k))]));

/** What an item of `pack` (whose page is `html`) misses: its own page, its row on the pack's page, its index entry. */
const itemProblems = (pack: string, html: string, kind: (typeof kinds)[number], item: string): string[] => {
  const link = `/packs/${kind}/${item}/"`;
  const checks: [boolean, string][] = [
    [page(join("packs", kind, item)) !== "", `no page at packs/${kind}/${item}/`],
    [html.includes(link), `no row on packs/${pack}/`],
    [indexes[kind]!.includes(link), `not in packs/${kind}/`],
  ];
  return checks.filter(([ok]) => !ok).map(([, what]) => `${item}: ${what}`);
};

let items = 0;
for (const [id, p] of Object.entries(dump.packs)) {
  const html = page(join("packs", id));
  if (!html) {
    problems.push(`packs/${id}/: no page`);
    continue;
  }
  for (const kind of kinds) {
    for (const item of Object.keys(p[kind])) {
      items++;
      problems.push(...itemProblems(id, html, kind, item));
    }
  }
}

// ---- 2. internal links ---------------------------------------------------------------------------------------------

const htmlFiles = (dir: string): string[] =>
  readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return htmlFiles(path);
    return entry.name.endsWith(".html") ? [path] : [];
  });
const ids = new Map<string, Set<string>>();
const idsOf = (file: string): Set<string> => {
  if (!ids.has(file)) ids.set(file, new Set([...readFileSync(file, "utf8").matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]!)));
  return ids.get(file)!;
};

/** The site path a link's path points to from the page at `from`, or null when it leaves the site base. */
const sitePath = (from: string, rawPath: string): string | null => {
  if (rawPath === "") return from;
  if (!rawPath.startsWith("/")) return posix.join(from, rawPath);
  if (rawPath !== BASE && !rawPath.startsWith(BASE + "/")) return null;
  return rawPath.slice(BASE.length) || "/";
};

let links = 0;
/** What is wrong with the internal link `href` of the page at `from`, or "" when it resolves. */
const linkProblem = (from: string, href: string): string => {
  const [rawPath, frag] = href.split("#") as [string, string | undefined];
  const path = sitePath(from, rawPath);
  if (path === null) return `${href} is outside the site base ${BASE}`;
  links++;
  const target = /\.[a-z0-9]+$/i.test(path) ? join(dist, path) : join(dist, path, "index.html");
  if (!existsSync(target)) return `broken link ${href}`;
  if (frag && target.endsWith(".html") && !idsOf(target).has(decodeURIComponent(frag))) return `no #${frag} on ${href}`;
  return "";
};

for (const file of htmlFiles(dist)) {
  const from = "/" + relative(dist, dirname(file)).split("\\").join("/");
  for (const m of readFileSync(file, "utf8").matchAll(/<a\s[^>]*?href="([^"]*)"/g)) {
    const href = m[1]!.replaceAll("&amp;", "&");
    if (href === "" || /^[a-z]+:|^\/\//i.test(href)) continue;
    const problem = linkProblem(from, href);
    if (problem) problems.push(`${relative(dist, file)}: ${problem}`);
  }
}

// ---- 3. what the prose pages name in code ------------------------------------------------------------------------------

const roots = Object.keys(dump.packs).filter((id) => !id.includes("/"));
const itemKinds = [...kinds, "setups"] as const;
const known = new Set(Object.entries(dump.packs).flatMap(([id, p]) => [id, ...itemKinds.flatMap((kind) => Object.keys(p[kind]))]));
const flags = new Map((JSON.parse(readFileSync(join(DATA, "cli.json"), "utf8")) as CliHelp[]).map((c) => [c.command, new Set(c.help.match(/(?<![\w-])--?[a-z][a-z-]*/g))]));

/** The flags a command line gives `forge` or `claude-forge` that its command does not take. */
const flagProblems = (line: string): string[] => {
  const words =
    line
      .match(/(?:^|\s)(?:claude-)?forge\s+([^#|;&]*)/)?.[1]
      ?.trim()
      .split(/\s+/) ?? [];
  const command = [words.slice(0, 2).join(" "), words[0] ?? ""].find((c) => flags.has(c)) ?? "";
  return words
    .map((w) => w.replace(/=.*/, ""))
    .filter((w) => /^--?[a-z]/.test(w) && !flags.get(command)!.has(w))
    .map((w) => `forge ${command || words[0]} takes no ${w}`);
};
/** The pack and item ids (from a root pack's name) and the packs/ paths in a text that name nothing. */
const nameProblems = (text: string): string[] => {
  const root = `(?:${roots.join("|")})`;
  const ids = text.match(new RegExp(`(?<![\\w./@~<>{}*-])${root}(?:/[a-z0-9-]+)+(?![\\w./<>{}*-])`, "g")) ?? [];
  const paths = text.match(new RegExp(`(?<![\\w./-])packs/${root}(?:/[\\w.-]+)*/?(?![\\w/<>{}*-])`, "g")) ?? [];
  return [...ids.filter((id) => !known.has(id)).map((id) => `no pack or item ${id}`), ...paths.filter((path) => !existsSync(join(ROOT, path))).map((path) => `no file ${path}`)];
};

const isMap = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
/** Whether an example leaves things out of what a file says, and changes nothing: a text may stop at `…`. */
const within = (example: unknown, file: unknown): boolean => {
  if (typeof example === "string" && typeof file === "string") {
    const text = example.trimEnd();
    return example === file || (text.endsWith("…") && file.startsWith(text.slice(0, -1).trimEnd()));
  }
  if (Array.isArray(example) && Array.isArray(file)) return example.every((e) => file.some((f) => within(e, f)));
  if (!isMap(example) || !isMap(file)) return example === file;
  return Object.entries(example).every(([k, v]) => k in file && within(v, file[k]));
};
/** What is wrong with a page's example of a packs/ file, named on its first line. */
const exampleProblems = (code: string): string[] => {
  const file = code.match(/^# (packs\/\S+\.yaml)/)?.[1];
  if (!file || !existsSync(join(ROOT, file))) return [];
  examples++;
  return within(parse(code), parse(readFileSync(join(ROOT, file), "utf8"))) ? [] : [`the example of ${file} says what the file does not`];
};

const prose = join(ROOT, "docs", "src", "content", "docs");
let codes = 0;
let examples = 0;
for (const name of readdirSync(prose, { recursive: true, encoding: "utf8" }).filter((f) => f.endsWith(".mdx"))) {
  const text = readFileSync(join(prose, name), "utf8");
  const fence = /^```.*\n([\s\S]*?)^```/gm;
  const fences = [...text.matchAll(fence)].map((m) => m[1]!);
  const code = [...fences.flatMap((c) => c.split("\n")), ...[...text.replace(fence, "").matchAll(/`([^`]+)`/g)].map((m) => m[1]!)];
  codes += code.length;
  problems.push(...fences.flatMap(exampleProblems).map((problem) => `${name}: ${problem}`));
  problems.push(...code.flatMap((c) => [...nameProblems(c), ...flagProblems(c)]).map((problem) => `${name}: ${problem}`));
}

if (problems.length) {
  console.error(`docs pages: ${problems.length} problems\n${problems.join("\n")}`);
  process.exit(1);
}
console.log(
  `docs pages: ${Object.keys(dump.packs).length} packs and ${items} rules, policies, capabilities and catalogues on their pages; ${links} internal links resolve; ${codes} pieces of code name what exists; ${examples} examples say what their packs/ file says`,
);
