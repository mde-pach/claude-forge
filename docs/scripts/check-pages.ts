// After `astro build`: every capability and rule of the dump has its section on its pack's page,
// and a row in its index page, so a field the site stops rendering fails the build.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { capabilityAnchor, DATA, ROOT, ruleAnchor } from "../src/lib/data";
import type { Pack } from "../src/lib/types";

const dist = join(ROOT, "docs", "dist");
const packs = JSON.parse(readFileSync(join(DATA, "packs.json"), "utf8")) as Pack[];
const page = (path: string): string => {
  const file = join(dist, path, "index.html");
  return existsSync(file) ? readFileSync(file, "utf8") : "";
};
const missing: string[] = [];
const rulesIndex = page("packs/rules");
const capsIndex = page("packs/capabilities");
let rules = 0;
let caps = 0;
for (const p of packs) {
  const html = page(join("packs", p.id));
  if (!html) {
    missing.push(`packs/${p.id}/: no page`);
    continue;
  }
  for (const r of p.rules) {
    rules++;
    if (!html.includes(`id="${ruleAnchor(r.id)}"`)) missing.push(`${r.id}: no section on packs/${p.id}/`);
    if (!rulesIndex.includes(`#${ruleAnchor(r.id)}"`)) missing.push(`${r.id}: not in packs/rules/`);
  }
  for (const c of p.capabilities ?? []) {
    caps++;
    if (!html.includes(`id="${capabilityAnchor(c.id)}"`)) missing.push(`${c.id}: no section on packs/${p.id}/`);
    if (!capsIndex.includes(`#${capabilityAnchor(c.id)}"`)) missing.push(`${c.id}: not in packs/capabilities/`);
  }
}
if (missing.length) {
  console.error(`docs pages: ${missing.length} missing\n${missing.join("\n")}`);
  process.exit(1);
}
console.log(`docs pages: ${packs.length} packs, ${rules} rules, ${caps} capabilities, each on its page`);
