// Written by WebCraft. Builds one HTML file per page: about.html, not about/index.html.
import { defineConfig } from "vite";
import tailwindcss from "@tailwindcss/vite";
import solid from "@solidjs/vite-plugin";

export default defineConfig({
  plugins: [solid(), tailwindcss()],
  build: {
    rolldownOptions: {
      input: {
        "index": "index.html",
        "about": "about.html",
      },
    },
  },
});
