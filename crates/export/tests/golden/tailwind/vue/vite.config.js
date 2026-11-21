// Written by WebCraft. Builds one HTML file per page: about.html, not about/index.html.
import { defineConfig } from "vite";
import tailwindcss from "@tailwindcss/vite";
import vue from "@vitejs/plugin-vue";

export default defineConfig({
  plugins: [vue({ template: { transformAssetUrls: false } }), tailwindcss()],
  build: {
    rolldownOptions: {
      input: {
        "index": "index.html",
        "about": "about.html",
      },
    },
  },
});
