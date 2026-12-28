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
  roles: Record<string, Entry<{ description: string }>>;
  tools: Record<string, Entry<ToolFile>>;
  commands: Record<string, Entry<Record<string, unknown>>>;
}

/** A condition (spec 03, `when:`), shown as written. */
export type Condition = unknown;

export interface Norm {
  text: string;
  when?: Condition;
  tools?: string[];
}

/** A move to what Forge prefers (05.107). */
export interface Migration {
  from: string;
  to: string;
  when: Condition;
  guide: string;
  sources: string[];
}

export interface Manifest {
  description: string;
  when?: Condition;
  norms?: Norm[];
  /** By kind, then name. */
  code?: Record<string, Record<string, { description: string }>>;
  settings?: unknown;
  /** By tool, then code: the reason. */
  tool_off?: Record<string, Record<string, string>>;
  migrations?: Record<string, Migration>;
}

/** An enforcement entry: a map holding exactly one check (04.4). */
export type Enforcement = Record<string, unknown>;

/** A file of a test case: its text, or the text of one git marks executable. */
export type CaseFile = string | { text: string; executable: true };

/** A rule test case: a fixture, or a string where the scope is one literal path (04.83); `says` on a `fails` case. */
export type RuleCase = string | { files: Record<string, CaseFile>; head?: Record<string, CaseFile>; says?: string };

export interface RuleFile {
  description: string;
  when?: Condition;
  severity?: "error" | "advice" | "advice-in-turn";
  enforce: Enforcement[];
  tests?: { match?: RuleCase[]; no_match?: RuleCase[]; fails?: RuleCase[]; deps?: string[] };
}

/** A policy test case: a call as a text, `{command, files}` or `{calls}` (04.126). */
export type PolicyCase = string | Record<string, unknown>;

/** What a policy refuses or asks about: a command, or keys (04 Formats). */
export type PolicyEntry = string | Record<string, unknown>;

export interface PolicyFile {
  description: string;
  when?: Condition;
  deny?: PolicyEntry | PolicyEntry[];
  ask?: PolicyEntry | PolicyEntry[];
  sandbox?: Record<string, unknown>;
  tests?: { match?: PolicyCase[]; no_match?: PolicyCase[] };
}

export interface CapabilityFile {
  description: string;
  relevant: string[];
  deliver: "inject" | "on-demand";
  text: string;
  when?: Condition;
  threshold?: number;
  yields_to?: string[];
}

export interface CatalogueFile {
  description: string;
  scope: Record<string, unknown>;
  reach: "project" | "inherited";
  tests: { files: Record<string, string>; at: string; lists: string[] }[];
}

export interface SetupFile {
  label: string;
  when?: Condition;
  actions: { what: string }[];
}

export interface ToolFile {
  description: string;
}

/** An item of a pack, with its id, its pack and its file. */
export type Item<T> = T & { id: string; pack: string; file: string };
export type Rule = Item<RuleFile>;
export type Policy = Item<PolicyFile>;
export type Capability = Item<CapabilityFile>;
export type Catalogue = Item<CatalogueFile>;
export type Setup = Item<SetupFile>;
export type Tool = Item<ToolFile>;
export type Role = Item<{ description: string }>;
export type Command = Item<object>;

export interface Pack extends Manifest {
  id: string;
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
  roles: Role[];
  commands: Command[];
}

export interface CliHelp {
  /** "" for the top level, else the command path ("apply", "pack test"). */
  command: string;
  help: string;
}
