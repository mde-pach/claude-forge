// Everything the reference shows comes from here: the packs (docs/.data/packs.json, in `claude-forge pack dump`'s
// shape), the CLI's --help (docs/.data/cli.json), the JSON Schemas (the committed schemas/) and the spec (spec/*.md).
// scripts/data.ts writes docs/.data/ before every dev or build run. Functions re-read on every call so the dev
// server follows a new dump.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { marked } from "marked";
import { stringify } from "yaml";
import type { Capability, Catalogue, CliHelp, Command, DumpPack, Entry, Pack, Policy, PolicyEntry, Role, Rule, Setup, Tool } from "./types";

/** The repository root: the closest directory up from the working directory with packs/ and Cargo.toml (bundled pages cannot use import.meta.url). */
function findRoot(): string {
  for (let d = process.cwd(); ; d = dirname(d)) {
    if (existsSync(join(d, "packs")) && existsSync(join(d, "Cargo.toml"))) return d;
    if (dirname(d) === d) throw new Error("forge docs: run from inside the repository");
  }
}
export const ROOT = findRoot();
export const DATA = join(ROOT, "docs", ".data");
export const REPO_URL = "https://github.com/mde-pach/claude-forge";
export const blobUrl = (path: string) => `${REPO_URL}/blob/main/${path}`;

function readData<T>(name: string): T {
  const file = join(DATA, name);
  if (!existsSync(file)) throw new Error(`forge docs: ${file} is missing; run \`bun run data\` in docs/`);
  return JSON.parse(readFileSync(file, "utf8")) as T;
}

const items = <T>(pack: string, entries: Record<string, Entry<T>>) => Object.entries(entries).map(([id, e]) => ({ ...e.value, id, pack, file: e.file }));

/** Every pack by id, parents before their children. */
export function packs(): Map<string, Pack> {
  const dump = readData<{ packs: Record<string, DumpPack> }>("packs.json").packs;
  const ids = Object.keys(dump).sort();
  const parentOf = (id: string) => (id.includes("/") ? id.slice(0, id.lastIndexOf("/")) : undefined);
  const out = new Map<string, Pack>();
  for (const id of ids) {
    const d = dump[id]!;
    const m = d.manifest.value;
    out.set(id, {
      ...m,
      id,
      norms: m.norms ?? [],
      dir: dirname(d.manifest.file),
      parent: parentOf(id),
      children: ids.filter((c) => parentOf(c) === id),
      rules: items(id, d.rules) as Rule[],
      policies: items(id, d.policies) as Policy[],
      capabilities: items(id, d.capabilities) as Capability[],
      catalogues: items(id, d.catalogues) as Catalogue[],
      setups: items(id, d.setups) as Setup[],
      tools: items(id, d.tools) as Tool[],
      roles: items(id, d.roles) as Role[],
      commands: items(id, d.commands) as Command[],
    });
  }
  return out;
}

export const cliHelp = (): CliHelp[] => readData<CliHelp[]>("cli.json");

/** The published schemas (02.50): file kinds first, then engine data names (`data/<name>`). */
export function schemas(): { name: string; schema: unknown }[] {
  const dir = join(ROOT, "schemas");
  const read = (sub: string) =>
    readdirSync(join(dir, sub))
      .filter((f) => f.endsWith(".schema.json"))
      .sort()
      .map((f) => ({ name: join(sub, f.replace(/\.schema\.json$/, "")), schema: JSON.parse(readFileSync(join(dir, sub, f), "utf8")) }));
  return [...read(""), ...(existsSync(join(dir, "data")) ? read("data") : [])];
}

/** A site URL under the configured base. */
export function url(path: string): string {
  const base = import.meta.env.BASE_URL.replace(/\/$/, "");
  return `${base}/${path.replace(/^\//, "")}`;
}

export const packUrl = (id: string) => url(`packs/${id}/`);
export const ruleUrl = (id: string) => url(`packs/rules/${id}/`);
export const policyUrl = (id: string) => url(`packs/policies/${id}/`);
export const capabilityUrl = (id: string) => url(`packs/capabilities/${id}/`);
export const catalogueUrl = (id: string) => url(`packs/catalogues/${id}/`);

export function markdown(md: string): string {
  return marked.parse(md, { async: false });
}

/** A file's text, from the repository root. */
export const source = (file: string): string => readFileSync(join(ROOT, file), "utf8");

/** A rule's or policy's file without its `tests`, which the page shows as cases. */
export const definition = (file: string): string => source(file).replace(/^tests:.*\n?(?:(?:[ \t].*)?\n)*(?:[ \t].+$)?/m, "");

/** A value as one line of YAML flow style (conditions, matchers). */
export const inlineYaml = (v: unknown): string => stringify(v, { collectionStyle: "flow", lineWidth: 0 }).trim();
export const blockYaml = (v: unknown): string => stringify(v, { lineWidth: 0 }).trimEnd();

export function lineage(all: Map<string, Pack>, id: string): Pack[] {
  const out: Pack[] = [];
  for (let p = all.get(id); p; p = p.parent ? all.get(p.parent) : undefined) out.unshift(p);
  return out;
}

export function leaf(id: string): string {
  return id.split("/").pop()!;
}

/** The first sentence of a description, for one-line lists. */
export const firstSentence = (s: string) => s.match(/^(.+?[.!?])(\s|$)/)?.[1] ?? s;

/** The checks an enforcement entry can hold, exactly one of them (04.4). */
const CHECKS = ["ast-grep", "grep", "installs", "tool", "run", "shell", "format", "check", "forbidden", "needs", "beside"];

export const enforcementKinds = (r: Rule): string[] => [...new Set(r.enforce.map((e) => CHECKS.find((c) => c in e)!))];

/** The entries of a policy's `deny` or `ask`. */
export const entries = (e: PolicyEntry | PolicyEntry[] | undefined): PolicyEntry[] => (e === undefined ? [] : [e].flat());

const entryKind = (e: PolicyEntry): string => {
  if (typeof e === "string" || "command" in e) return "commands";
  if ("run" in e) return "a decider";
  if ("repeated" in e) return "repeated calls";
  return "tool" in e ? "tools" : "files";
};

/** What a policy is about: commands, files, tools, a decider, repeated calls, the sandbox. */
export const policyKinds = (p: Policy): string[] => [...new Set([...[...entries(p.deny), ...entries(p.ask)].map(entryKind), ...(p.sandbox ? ["sandbox"] : [])])];

// ---- the spec ---------------------------------------------------------------------------------------------------

export interface Chapter {
  /** The file stem, `02-packs`. */
  slug: string;
  /** `02. Packs`. */
  title: string;
  html: string;
  headings: { depth: number; slug: string; text: string }[];
}

const slugify = (s: string) =>
  s
    .toLowerCase()
    .replace(/<[^>]+>/g, "")
    .replace(/[`*]/g, "")
    .replace(/[^a-z0-9 -]/g, "")
    .trim()
    .replace(/\s+/g, "-");

/** A link of a spec file, as the site serves it: chapters to their pages, other repository files to GitHub. */
function specLink(href: string): string {
  if (/^[a-z]+:|^#/.test(href)) return href;
  const [path, hash] = href.split("#");
  const anchor = hash ? `#${hash}` : "";
  const m = path!.match(/^(?:\.\/)?(\d\d-[a-z0-9-]+)\.md$/);
  if (m) return url(`reference/spec/${m[1]}/`) + anchor;
  if (path === "README.md" || path === "./README.md") return url("reference/spec/") + anchor;
  return blobUrl(join("spec", path!)) + anchor;
}

const chapterFiles = () =>
  readdirSync(join(ROOT, "spec"))
    .filter((f) => /^\d\d-.*\.md$/.test(f))
    .sort();

/** Every chapter's slug and title, in order (for the sidebar). */
export const specChapters = (): { slug: string; title: string }[] =>
  chapterFiles().map((f) => ({ slug: f.replace(/\.md$/, ""), title: readFileSync(join(ROOT, "spec", f), "utf8").match(/^# (.+)$/m)?.[1] ?? f }));

/** Every chapter of spec/, in order, rendered; each behaviour `NN.M` gets the anchor `#NN.M`. */
export const spec = (): Chapter[] => chapterFiles().map((f) => renderSpec(f.replace(/\.md$/, ""), readFileSync(join(ROOT, "spec", f), "utf8")));

export function specReadme(): string {
  return renderSpec("README", readFileSync(join(ROOT, "spec", "README.md"), "utf8")).html;
}

function renderSpec(slug: string, text: string): Chapter {
  const title = text.match(/^# (.+)$/m)?.[1] ?? slug;
  const body = text.replace(/^# .+\n/, "");
  const headings: Chapter["headings"] = [];
  const seen = new Map<string, number>();
  const renderer = new marked.Renderer();
  renderer.heading = function ({ tokens, depth, text: raw }) {
    const inner = this.parser.parseInline(tokens);
    let s = slugify(raw);
    const n = seen.get(s) ?? 0;
    seen.set(s, n + 1);
    if (n) s = `${s}-${n}`;
    if (depth <= 3) headings.push({ depth, slug: s, text: raw.replace(/[`*]/g, "") });
    return `<h${depth} id="${s}">${inner}</h${depth}>\n`;
  };
  renderer.link = function ({ href, tokens }) {
    return `<a href="${specLink(href)}">${this.parser.parseInline(tokens)}</a>`;
  };
  const html = (marked.parse(body, { async: false, renderer }) as string).replace(/<strong>(\d\d\.\d+)<\/strong>/g, (_, b) => `<strong id="${b}"><a href="#${b}">${b}</a></strong>`);
  return { slug, title, html, headings };
}
