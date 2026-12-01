import { defineConfig } from "astro/config";

// Served from https://codingrule.github.io/wisp/ by GitHub Pages.
export default defineConfig({
  site: "https://codingrule.github.io",
  base: "/wisp",
  trailingSlash: "ignore",
  devToolbar: { enabled: false },
});
