# PopMax website

The landing page for [PopMax](../README.md), built with [Astro](https://astro.build).

## Commands

Run these from the `website/` directory:

```bash
pnpm install     # install dependencies
pnpm dev         # start the dev server at http://localhost:4321
pnpm build       # build the static site into dist/
pnpm preview     # preview the production build
```

The project uses pnpm. `pnpm-workspace.yaml` approves the `esbuild` and `sharp`
build scripts, so no extra setup is needed after cloning.

## Structure

```
website/
├── public/
│   ├── assets/icons/            # gpui-kit icons for the WASM demo
│   ├── demo/                    # real app icons used by the interactive demo
│   ├── favicon.ico              # app icon
│   ├── popmax-icon.png          # app icon used in the brand
│   ├── popmax-screenshot.png    # real screenshot, used as a no-JS fallback
│   └── popmax-wasm/             # generated WASM demo bundle + loader
├── src/
│   ├── components/
│   │   ├── Icon.astro           # inline SVG icon set
│   │   └── LauncherDemo.astro   # HTML/CSS replica of the launcher

│   ├── layouts/
│   │   └── Layout.astro         # document head, fonts, metadata
│   ├── pages/
│   │   ├── index.astro          # the landing page
│   │   └── demo.astro           # page hosting the real WASM launcher
│   └── styles/
│       └── global.css           # design tokens and all page styles
├── astro.config.mjs
├── pnpm-lock.yaml
├── pnpm-workspace.yaml
└── preview.png                  # screenshot of the finished page
```

## Editing

- **Copy and links** live in the frontmatter of `src/pages/index.astro`
  (`repo`, `releases`, `features`, `bangs`, `shortcuts`).
- **Colors and spacing** are CSS custom properties at the top of
  `src/styles/global.css`. The palette is a warm paper-and-ink scheme with a
  single violet accent.
- **Interactive demo** — `src/components/LauncherDemo.astro` recreates the
  launcher in HTML/CSS/JS with the real Tokyo Night colors and app icons from
  `public/demo/`. Typing filters the list; arrows, Enter and Escape work, and
  the results scroll when there are more apps than fit. Click a star to add or
  remove any app from the favorites row (up to six); starred apps are highlighted.
- **Real WASM demo** — `src/pages/demo.astro` loads the GPUI app compiled to
  WebAssembly from `public/popmax-wasm/`. It needs a browser with WebGPU or
  WebGL2. Rebuild that bundle from `../crates/popmax-web` with `scripts/build.sh`
  after changing the Rust UI.
  The static screenshot is kept as a no-JavaScript fallback and for OG metadata.
