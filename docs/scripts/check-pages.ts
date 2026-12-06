// After `astro build`:
//  1. every rule, policy and capability of the dump has its own page and a row on its pack's page and its index;
//  2. every internal link of every page resolves to a built page, and its #fragment to an id on that page.
// Either failing fails the build.
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, posix, relative } from "node:path";
import { DATA, ROOT } from "../src/lib/data";
import type { DumpPack } from "../src/lib/types";

const dist = join(ROOT, "docs", "dist");
const BASE = (process.env.DOCS_BASE ?? "/claude-forge").replace(/\/$/, "");
const page = (path: string): string => {
  const file = join(dist, path, "index.html");
  return existsSync(file) ? readFileSync(file, "utf8") : "";
};
const problems: string[] = [];

// ---- 1. every item has its pages ---------------------------------------------------------------------------------

const dump = JSON.parse(readFileSync(join(DATA, "packs.json"), "utf8")) as { packs: Record<string, DumpPack> };
const kinds = [
  ["rules", "rules"],
  ["policies", "policies"],
  ["capabilities", "capabilities"],
] as const;
const indexes = Object.fromEntries(kinds.map(([k, dir]) => [k, page(join("packs", dir))]));
let items = 0;
for (const [id, p] of Object.entries(dump.packs)) {
  const html = page(join("packs", id));
  if (!html) {
    problems.push(`packs/${id}/: no page`);
    continue;
  }
  for (const [k, dir] of kinds) {
    for (const item of Object.keys(p[k])) {
      items++;
      const link = `/packs/${dir}/${item}/"`;
      if (!page(join("packs", dir, item))) problems.push(`${item}: no page at packs/${dir}/${item}/`);
      if (!html.includes(link)) problems.push(`${item}: no row on packs/${id}/`);
      if (!indexes[k]!.includes(link)) problems.push(`${item}: not in packs/${dir}/`);
    }
  }
}

// ---- 2. internal links ---------------------------------------------------------------------------------------------

const htmlFiles = (dir: string): string[] => readdirSync(dir).flatMap((f) => (statSync(join(dir, f)).isDirectory() ? htmlFiles(join(dir, f)) : f.endsWith(".html") ? [join(dir, f)] : []));
const files = htmlFiles(dist);
const ids = new Map<string, Set<string>>();
const idsOf = (file: string): Set<string> => {
  let s = ids.get(file);
  if (!s) {
    s = new Set([...readFileSync(file, "utf8").matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]!));
    ids.set(file, s);
  }
  return s;
};
let links = 0;
for (const file of files) {
  const from = "/" + relative(dist, dirname(file)).split("\\").join("/");
  const html = readFileSync(file, "utf8");
  for (const m of html.matchAll(/<a\s[^>]*?href="([^"]*)"/g)) {
    const href = m[1]!.replaceAll("&amp;", "&");
    if (/^[a-z]+:|^\/\//i.test(href) || href === "") continue;
    const [rawPath, frag] = href.split("#") as [string, string | undefined];
    let path: string;
    if (rawPath === "") path = from;
    else if (rawPath.startsWith("/")) {
      if (!rawPath.startsWith(BASE + "/") && rawPath !== BASE) {
        problems.push(`${relative(dist, file)}: ${href} is outside the site base ${BASE}`);
        continue;
      }
      path = rawPath.slice(BASE.length) || "/";
    } else path = posix.join(from, rawPath);
    links++;
    const target = path.endsWith(".html") || /\.[a-z0-9]+$/i.test(path) ? join(dist, path) : join(dist, path, "index.html");
    if (!existsSync(target)) {
      problems.push(`${relative(dist, file)}: broken link ${href}`);
      continue;
    }
    if (frag && target.endsWith(".html") && !idsOf(target).has(decodeURIComponent(frag))) problems.push(`${relative(dist, file)}: no #${frag} on ${href}`);
  }
}

if (problems.length) {
  console.error(`docs pages: ${problems.length} problems\n${problems.join("\n")}`);
  process.exit(1);
}
console.log(`docs pages: ${Object.keys(dump.packs).length} packs and ${items} rules, policies and capabilities on their pages; ${links} internal links resolve`);
