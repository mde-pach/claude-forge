// The shape of docs/.data/packs.json (that of `claude-forge pack dump`, spec 11.38) and of the models the pages
// build from it. The field lists are spec chapters 02, 04, 05 and 06 (Formats); the schemas in schemas/
// are the authority on the YAML. Only the fields the site reads are typed.

/** One file of a pack: its path from the repository root and its parsed YAML. */
export interface Entry<T> {
  file: string;
  value: T;
}

export interface DumpPack {
  manifest: Entry<Manifest>;
  rules: Record<string, Entry<RuleFile>>;
  policies: Record<string, Entry<PolicyFile>>;
  capabilities: Record<string, Entry<CapabilityFile>>;
  catalogues: Record<string, Entry<CatalogueFile>>;
  setups: Record<string, Entry<SetupFile>>;
  roles: Record<string, Entry<Record<string, unknown>>>;
  tools: Record<string, Entry<ToolFile>>;
  commands: Record<string, Entry<Record<string, unknown>>>;
}

/** A condition (spec 03, `when:`), shown as written. */
export type Condition = unknown;

export interface Norm {
  text: string;
  when?: Condition;
}

export interface Manifest {
  description: string;
  when?: Condition;
  norms?: Norm[];
  code?: { kind: string; name: string; description?: string }[];
}

/** An enforcement entry: a map with exactly one kind key; `settings` has its other fields beside it (04.4). */
export type Enforcement = Record<string, unknown>;

/** A rule test case: a fixture, or a string where the scope is one literal path (04.83). */
export type RuleCase = string | { files?: Record<string, string>; head?: Record<string, string>; code?: string; text?: string };

export interface RuleFile {
  description: string;
  scope?: { language?: string; files?: string[]; scratch?: boolean };
  when?: Condition;
  severity?: "error" | "advice" | "advice-in-turn";
  enforce: Enforcement[];
  fix?: unknown;
  replaces?: string[];
  tests?: { match?: RuleCase[]; no_match?: RuleCase[] };
}

/** A policy test case: a call as a text, `{command, files}` or `{calls}` (04.126). */
export type PolicyCase = string | Record<string, unknown>;

/** What a policy refuses or asks about: a command, or keys (04 Formats). */
export type PolicyEntry = string | Record<string, unknown>;

export interface PolicyFile {
  description: string;
  when?: Condition;
  review?: string;
  let?: Record<string, string>;
  deny?: PolicyEntry | PolicyEntry[];
  ask?: PolicyEntry | PolicyEntry[];
  sandbox?: { key: string; value: unknown; os?: string }[];
  note?: { macos?: string; linux?: string };
  replaces?: string[];
  tests?: { match?: PolicyCase[]; no_match?: PolicyCase[] };
}

export interface CapabilityFile {
  description: string;
  relevant: string[];
  deliver: "inject" | "on-demand";
  text: string;
  when?: Condition;
  threshold?: number;
}

export interface CatalogueFile {
  description: string;
  scope: { language: string; files?: string[] };
  entry: { rule: unknown; name: string; constraints?: unknown };
  reach: "project" | "inherited";
  when?: Condition;
  tests: { files: Record<string, string>; at: string; lists: string[] }[];
}

export interface SetupFile {
  title: string;
  why?: string;
  when?: Condition;
  actions: unknown[];
}

export interface ToolFile {
  description: string;
  source: unknown;
}

/** An item of a pack, with its id, its pack and its file. */
export type Item<T> = T & { id: string; pack: string; file: string };
export type Rule = Item<RuleFile>;
export type Policy = Item<PolicyFile>;
export type Capability = Item<CapabilityFile>;
export type Catalogue = Item<CatalogueFile>;
export type Setup = Item<SetupFile>;
export type Tool = Item<ToolFile>;

export interface Pack {
  id: string;
  description: string;
  when?: Condition;
  norms: Norm[];
  /** The pack's directory, from the repository root (`packs/python/django`). */
  dir: string;
  parent?: string;
  children: string[];
  rules: Rule[];
  policies: Policy[];
  capabilities: Capability[];
  catalogues: Catalogue[];
  setups: Setup[];
  tools: Tool[];
  roles: string[];
  commands: string[];
}

export interface CliHelp {
  /** "" for the top level, else the command path ("apply", "pack test"). */
  command: string;
  help: string;
}
