// Written by WebCraft. Builds one HTML file per page: about.html, not about/index.html.
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

export default defineConfig({
  plugins: [svelte()],
  build: {
    rolldownOptions: {
      input: {
        "index": "index.html",
        "about": "about.html",
      },
    },
  },
});
