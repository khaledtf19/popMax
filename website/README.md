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
│   ├── demo/                    # real app icons used by the interactive demo
│   ├── _headers                 # Cloudflare security and cache headers
│   ├── favicon.ico              # multi-size app icon (ICO)
│   ├── favicon.svg              # vector app icon (SVG)
│   ├── og-image.png             # 1200x630 Open Graph / Twitter social card
│   ├── popmax-icon.png          # 256px PNG app icon
│   ├── popmax-logo.svg          # vector brand mark used in the navbar & footer
│   ├── popmax-screenshot.png    # 680x500 command palette screenshot (no-JS fallback)
│   └── robots.txt               # crawler rules
├── src/
│   ├── components/
│   │   ├── Icon.astro           # inline SVG icon set
│   │   └── LauncherDemo.astro   # HTML/CSS replica of the launcher
│   ├── layouts/
│   │   └── Layout.astro         # document head, fonts, metadata
│   ├── pages/
│   │   ├── 404.astro            # custom dark 404 page
│   │   └── index.astro          # the landing page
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
  `src/styles/global.css`. The palette is a dark Tokyo Night developer theme
  matching PopMax’s default appearance (`#0b0d14` canvas, `#7aa2f7` periwinkle
  and `#7dcfff` cyan accents).
- **Interactive demo** — `src/components/LauncherDemo.astro` recreates the
  launcher in HTML/CSS/JS with real theme palettes and app icons from
  `public/demo/`. Typing fuzzy-filters apps or previews live bang shortcuts
  (`!g`, `!y`, `!gh`, etc.); arrows, Enter, `Ctrl+D`, `Ctrl+1–6`, and Escape
  work, and the gear icon or theme cards switch between real PopMax themes live.
  The static screenshot is kept as a no-JavaScript fallback and for OG metadata.
## Deploying to Cloudflare Workers Static Assets

The static output in `dist/` is deployed to Cloudflare Workers Static Assets
(`https://popmax.khaledtf19.workers.dev`) with `not_found_handling: "404-page"`
and `public/_headers` applied for security headers and immutable `/_astro/*`
caching.

To connect GitHub auto-deploys in Cloudflare Workers Builds:

| Setting | Value |
| --- | --- |
| Root directory | `website` |
| Build command | `pnpm build` |
| Assets directory | `dist` |
| Node version | `22` (`PNPM_VERSION=12.11.2`) |

The GPUI-to-WASM demo is built in `../crates/popmax-web` but is intentionally
not deployed yet. To ship it later, add `src/pages/demo.astro`, copy the
generated bundle into `public/popmax-wasm/` and the gpui-kit icons into
`public/assets/icons/`, then restore the WASM header rules in `public/_headers`.

