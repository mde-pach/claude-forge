// The pack index and the rule pages: how a rule is grouped, how it differs from the pack's usual rule,
// and its lifecycle events as lines a reader scans. Everything comes from ruleLifecycle().
import { type Effect, type LifecycleEvent, ruleLifecycle, STEPS, type StepId } from "./lifecycle";
import type { Example, Rule } from "./types";

export const EFFECT: Record<Effect, string> = {
  blocks: "Blocks",
  asks: "Asks you",
  feedback: "Tells Claude",
  wakes: "Wakes Claude",
  fixes: "Fixes",
  audits: "Checks your config",
  informs: "Tells Claude",
  inactive: "Not checked",
};

const TOOL_NAME: Record<string, string> = {
  biome: "Biome",
  tsc: "tsc",
  ruff: "ruff",
  ty: "ty",
  eslint: "ESLint",
  oxlint: "Oxlint",
  mypy: "mypy",
  pyright: "Pyright",
  hadolint: "hadolint",
  shellcheck: "ShellCheck",
};
export const toolName = (t: string) => TOOL_NAME[t] ?? t;

export type GroupId = "before" | "tool" | "pattern" | "check";
export interface Group {
  id: GroupId;
  title: string;
  about: string;
}

/** Who checks the rule: Claude Code before a tool call, your own linter, Forge's pattern, or a project command. */
export function groupOf(rule: Rule): GroupId {
  const t = new Set(rule.enforce.map((x) => x.target));
  if (t.has("guard") || t.has("permission") || t.has("sandbox")) return "before";
  if (t.has("tool")) return "tool";
  if (t.has("ast-grep") || t.has("grep")) return "pattern";
  return "check";
}

/** The groups a pack's rules fall in, in reading order, titled with the pack's own tools. */
export function groups(rules: Rule[]): (Group & { rules: Rule[] })[] {
  const tools = [...new Set(rules.flatMap((r) => r.enforce.flatMap((t) => (t.target === "tool" ? [toolName(t.tool)] : []))))];
  const all: Group[] = [
    { id: "before", title: "Before Claude acts", about: "Checked before a command runs or a file is read or edited: the only rules that stop Claude in the middle of a step." },
    {
      id: "tool",
      title: `Reported by your ${tools.length > 1 ? `${tools.slice(0, -1).join(", ")} or ${tools.at(-1)}` : (tools[0] ?? "linter")}`,
      about: "Your own tool reports the problem; forge apply checks that your config reports it as an error, and gives you the snippet to add when it doesn't.",
    },
    { id: "pattern", title: "Forge's own pattern checks", about: "An ast-grep or grep pattern, run on what Claude changed." },
    { id: "check", title: "Project checks", about: "A command run over the project or the files that changed." },
  ];
  return all.map((g) => ({ ...g, rules: rules.filter((r) => groupOf(r) === g.id) })).filter((g) => g.rules.length > 0);
}

/** The usual rule: Claude hears about a problem right after the edit, and the same problem blocks Stop, the commit and CI. */
const USUAL = ["edit:feedback", "stop:blocks", "commit:blocks", "ci:blocks"];
const shape = (events: LifecycleEvent[]) => new Set(events.filter((e) => e.step !== "apply").map((e) => `${e.step}:${e.effect === "wakes" || e.effect === "informs" ? "feedback" : e.effect}`));
export const isUsual = (rule: Rule) => {
  const s = shape(ruleLifecycle(rule));
  return s.size === USUAL.length && USUAL.every((x) => s.has(x));
};

export const stepLabel = (s: StepId) => STEPS.find((x) => x.id === s)!.label;
const list = (xs: string[]) => (xs.length > 1 ? `${xs.slice(0, -1).join(", ")} and ${xs.at(-1)}` : (xs[0] ?? ""));

/** How the rule differs from the usual one, in a few words, or nothing when it doesn't. */
export function difference(rule: Rule): { effect: Effect; text: string } | undefined {
  const ev = ruleLifecycle(rule);
  if (ev.some((e) => e.step === "tool" && e.effect === "blocks")) return { effect: "blocks", text: "blocks before it runs" };
  if (ev.some((e) => e.step === "tool" && e.effect === "asks")) return { effect: "asks", text: "asks you first" };
  if (!ev.some((e) => e.effect === "blocks" || e.effect === "asks")) return { effect: "feedback", text: "advice only" };
  if (isUsual(rule)) return undefined;
  const steps = STEPS.filter((s) => s.id !== "apply" && ev.some((e) => e.step === s.id)).map((s) => s.label);
  return { effect: "blocks", text: `${list(steps)} only` };
}

/** The conditions the rule's events depend on ("with biome", "without biome"), the one its session shows first. */
export function conditions(rule: Rule, first?: string): string[] {
  const cs = [...new Set(ruleLifecycle(rule).flatMap((e) => (e.condition ? [e.condition] : [])))];
  return first && cs.includes(first) ? [first, ...cs.filter((c) => c !== first)] : cs;
}

/** The events that hold under one condition; steps with the same sentence share one line. */
export function lines(rule: Rule, condition?: string): { steps: StepId[]; effect: Effect; text: string }[] {
  const out: { steps: StepId[]; effect: Effect; text: string }[] = [];
  for (const e of ruleLifecycle(rule).filter((x) => !x.condition || x.condition === condition)) {
    const same = out.find((x) => x.text === e.text && x.effect === e.effect);
    if (same) same.steps.push(e.step);
    else out.push({ steps: [e.step], effect: e.effect, text: e.text });
  }
  return out;
}

/** The first sentence of a description, for one-line lists. */
export const firstSentence = (s: string) => s.match(/^(.+?[.!?])(\s|$)/)?.[1] ?? s;

/** A command or a one-line snippet: shown as a short line rather than a code block. */
export const isShort = (x: Example) => (typeof x === "string" ? x !== "" && !x.trimEnd().includes("\n") : "command" in x);
