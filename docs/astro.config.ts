import { utimesSync } from "node:fs";
import { join } from "node:path";
import react from "@astrojs/react";
import starlight from "@astrojs/starlight";
import { defineConfig } from "astro/config";
import type { AstroIntegration } from "astro";
import { DATA, leaf, packs, REPO_URL, ROOT, specChapters } from "./src/lib/data";
import type { Pack } from "./src/lib/types";

type SidebarItem = { label: string; link: string } | { label: string; collapsed?: boolean; items: SidebarItem[] };

/** The pack tree as nested sidebar groups: a pack with children is a group whose first link is the pack itself. */
function packItems(all: Map<string, Pack>, ids: string[]): SidebarItem[] {
  return ids.map((id) => {
    const p = all.get(id)!;
    const link = { label: leaf(id), link: `/packs/${id}/` };
    if (!p.children.length) return link;
    return { label: leaf(id), collapsed: p.parent !== undefined, items: [{ label: `${leaf(id)} · overview`, link: link.link }, ...packItems(all, p.children)] };
  });
}

function sidebar(): SidebarItem[] {
  const all = packs();
  const roots = [...all.values()].filter((p) => !p.parent);
  return [
    {
      label: "Guide",
      items: [
        { label: "Introduction", link: "/guide/introduction/" },
        { label: "Getting started", link: "/guide/getting-started/" },
        { label: "Configuration", link: "/guide/configuration/" },
        { label: "User level", link: "/guide/user-level/" },
        { label: "Capabilities", link: "/guide/capabilities/" },
      ],
    },
    {
      label: "Lifecycle",
      items: [
        { label: "Overview", link: "/lifecycle/" },
        { label: "forge apply", link: "/lifecycle/apply/" },
        { label: "During a session", link: "/lifecycle/session/" },
        { label: "When the agent stops", link: "/lifecycle/stop/" },
        { label: "Commit and CI", link: "/lifecycle/commit-ci/" },
        { label: "Status, diff and remove", link: "/lifecycle/maintenance/" },
      ],
    },
    {
      label: "Writing packs",
      items: [
        { label: "Packs", link: "/contributing/writing-packs/" },
        { label: "Rules", link: "/contributing/rules/" },
        { label: "Policies", link: "/contributing/policies/" },
        { label: "Tools", link: "/contributing/tools/" },
        { label: "Ecosystems and languages", link: "/contributing/ecosystems-and-languages/" },
        { label: "Setups and extensions", link: "/contributing/setups-and-extensions/" },
        { label: "Internals", link: "/contributing/internals/" },
      ],
    },
    {
      label: "Packs",
      collapsed: true,
      items: [
        { label: "All rules", link: "/packs/rules/" },
        { label: "All policies", link: "/packs/policies/" },
        { label: "All capabilities", link: "/packs/capabilities/" },
        { label: "All catalogues", link: "/packs/catalogues/" },
        ...packItems(
          all,
          roots.filter((p) => p.level === "project").map((p) => p.id),
        ),
        ...packItems(
          all,
          roots.filter((p) => p.level === "user").map((p) => p.id),
        ),
      ],
    },
    {
      label: "Reference",
      items: [
        { label: "CLI", link: "/reference/cli/" },
        { label: "Schemas", link: "/reference/schemas/" },
        { label: "Specification", items: [{ label: "Overview", link: "/reference/spec/" }, ...specChapters().map((c) => ({ label: c.title, link: `/reference/spec/${c.slug}/` }))] },
      ],
    },
  ];
}

/** Dev: pages re-read docs/.data/ and packs/ on each request; a new dump (bun run data) restarts the server so the sidebar follows. */
const forgeWatch: AstroIntegration = {
  name: "forge-watch",
  hooks: {
    "astro:server:setup": ({ server }) => {
      server.watcher.add([join(ROOT, "packs"), join(ROOT, "spec"), DATA]);
      const restart = (file: string) => {
        if (file.startsWith(DATA)) utimesSync(join(ROOT, "docs", "astro.config.ts"), new Date(), new Date());
      };
      server.watcher.on("add", restart);
      server.watcher.on("change", restart);
    },
  },
};

export default defineConfig({
  site: process.env.DOCS_SITE ?? "https://mde-pach.github.io",
  base: process.env.DOCS_BASE ?? "/claude-forge",
  trailingSlash: "always",
  integrations: [
    starlight({
      title: "Forge",
      description: "The rules, policies and capabilities of a repository, for Claude Code.",
      logo: { src: "./public/logo.svg" },
      favicon: "/favicon.svg",
      social: [{ icon: "github", label: "GitHub", href: REPO_URL }],
      editLink: { baseUrl: `${REPO_URL}/edit/main/docs/` },
      customCss: ["./src/styles/custom.css"],
      sidebar: sidebar(),
      lastUpdated: true,
    }),
    react(),
    forgeWatch,
  ],
});
