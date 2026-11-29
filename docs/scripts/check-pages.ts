// After `astro build`: every capability and rule of the dump has its own page, a row on its pack's page,
// and a row in its index page, so a field the site stops rendering fails the build.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { DATA, ROOT } from "../src/lib/data";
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
    const link = `/packs/rules/${r.id}/"`;
    if (!page(join("packs", "rules", r.id)).includes('id="when-it-acts"')) missing.push(`${r.id}: no page at packs/rules/${r.id}/`);
    if (!html.includes(link)) missing.push(`${r.id}: no row on packs/${p.id}/`);
    if (!rulesIndex.includes(link)) missing.push(`${r.id}: not in packs/rules/`);
  }
  for (const c of p.capabilities ?? []) {
    caps++;
    const link = `/packs/capabilities/${c.id}/"`;
    if (!page(join("packs", "capabilities", c.id))) missing.push(`${c.id}: no page at packs/capabilities/${c.id}/`);
    if (!html.includes(link)) missing.push(`${c.id}: no row on packs/${p.id}/`);
    if (!capsIndex.includes(link)) missing.push(`${c.id}: not in packs/capabilities/`);
  }
}
if (missing.length) {
  console.error(`docs pages: ${missing.length} missing\n${missing.join("\n")}`);
  process.exit(1);
}
console.log(`docs pages: ${packs.length} packs, ${rules} rules, ${caps} capabilities, each on its own page and its pack's`);
