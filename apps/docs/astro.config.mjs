// @ts-check
import { defineConfig } from "astro/config";
import tailwindcss from "@tailwindcss/vite";
import fumadocs from "@fumadocs/astro";

const base = "/simaster";

export default defineConfig({
  site: "https://pendopo-dev.github.io",
  base,
  // Redirect targets don't get the base path added.
  redirects: { "/": `${base}/docs` },
  integrations: [
    fumadocs({
      components: "./src/components/mdx.tsx",
    }),
  ],
  vite: {
    plugins: [tailwindcss()],
  },
});
