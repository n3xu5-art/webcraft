// Written by WebCraft. Builds the same pages as its plain export: about.html, not about/index.html.
import { defineConfig } from 'astro/config';

export default defineConfig({
  build: { format: 'file' },
});
