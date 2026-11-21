// Written by WebCraft. Builds one HTML file per page: about.html, not about/index.html.
import { defineConfig } from "vite";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  build: {
    rolldownOptions: {
      input: {
        "index": "index.html",
        "about": "about.html",
      },
    },
  },
});
