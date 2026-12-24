// @ts-check
import { defineConfig, fontProviders } from "astro/config";
import tailwindcss from "@tailwindcss/vite";
import fumadocs from "@fumadocs/astro";

export default defineConfig({
  site: "https://pendopo-dev.github.io",
  base: "/simaster",
  integrations: [
    fumadocs({
      components: "./src/components/mdx.tsx",
      rehypeCodeOptions: {
        themes: { light: "gruvbox-light-hard", dark: "gruvbox-dark-medium" },
      },
    }),
  ],
  fonts: [
    {
      provider: fontProviders.fontsource(),
      name: "Host Grotesk",
      cssVariable: "--font-host-grotesk",
      weights: ["500 600"],
      styles: ["normal"],
      subsets: ["latin"],
    },
    {
      provider: fontProviders.fontsource(),
      name: "Inter",
      cssVariable: "--font-inter",
      weights: ["400 700"],
      subsets: ["latin"],
    },
    {
      provider: fontProviders.fontsource(),
      name: "DM Mono",
      cssVariable: "--font-dm-mono",
      weights: [400, 500],
      styles: ["normal"],
      subsets: ["latin"],
    },
  ],
  vite: {
    plugins: [tailwindcss()],
  },
});
