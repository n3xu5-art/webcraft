// Written by WebCraft. Builds one HTML file per page: about.html, not about/index.html.
import { defineConfig } from "vite";
import solid from "@solidjs/vite-plugin";

export default defineConfig({
  plugins: [solid()],
  build: {
    rolldownOptions: {
      input: {
        "index": "index.html",
        "about": "about.html",
      },
    },
  },
});
