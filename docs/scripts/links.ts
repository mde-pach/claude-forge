// The internal links of the built pages: each resolves to a built page, and its #fragment to an id on that page.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, posix, relative } from "node:path";

const BASE = (process.env.DOCS_BASE ?? "/claude-forge").replace(/\/$/, "");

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

/** What is wrong with the internal link `href` of the page at `from` under `dist`, or "" when it resolves. */
const linkProblem = (dist: string, from: string, href: string): string => {
  const [rawPath, frag] = href.split("#") as [string, string | undefined];
  const path = sitePath(from, rawPath);
  if (path === null) return `${href} is outside the site base ${BASE}`;
  const target = /\.[a-z0-9]+$/i.test(path) ? join(dist, path) : join(dist, path, "index.html");
  if (!existsSync(target)) return `broken link ${href}`;
  if (frag && target.endsWith(".html") && !idsOf(target).has(decodeURIComponent(frag))) return `no #${frag} on ${href}`;
  return "";
};

/** The internal links of the page `file`. */
const linksOf = (file: string): string[] =>
  [...readFileSync(file, "utf8").matchAll(/<a\s[^>]*?href="([^"]*)"/g)].map((m) => m[1]!.replaceAll("&amp;", "&")).filter((href) => href !== "" && !/^[a-z]+:|^\/\//i.test(href));

/** How many internal links the pages under `dist` have, and what is wrong with them. */
export const checkLinks = (dist: string): { links: number; problems: string[] } => {
  const problems: string[] = [];
  let links = 0;
  for (const file of htmlFiles(dist)) {
    const from = "/" + relative(dist, dirname(file)).split("\\").join("/");
    for (const href of linksOf(file)) {
      links++;
      const problem = linkProblem(dist, from, href);
      if (problem) problems.push(`${relative(dist, file)}: ${problem}`);
    }
  }
  return { links, problems };
};
