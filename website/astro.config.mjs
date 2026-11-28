import { defineConfig } from 'astro/config';

// https://astro.build/config
export default defineConfig({
  // Static output is all a landing page needs.
  output: 'static',
  compressHTML: true,
});
