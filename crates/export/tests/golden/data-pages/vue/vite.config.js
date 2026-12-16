// Written by WebCraft. Builds one HTML file per page: about.html, not about/index.html.
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

export default defineConfig({
  plugins: [vue({ template: { transformAssetUrls: false } })],
  build: {
    rolldownOptions: {
      input: {
        "index": "index.html",
        "post": "post.html",
        "inbox": "inbox.html",
        "thanks": "thanks.html",
      },
    },
  },
});
