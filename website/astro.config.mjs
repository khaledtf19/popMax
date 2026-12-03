import { defineConfig } from 'astro/config';

// https://astro.build/config
export default defineConfig({
  site: 'https://popmax.khaledtf19.workers.dev',
  // Static output is all a landing page needs.
  output: 'static',
  compressHTML: true,
});
