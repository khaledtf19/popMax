# popmax-web

Browser shell for the PopMax UI. It builds `popmax-ui` to WebAssembly, injects
`WebPlatform` from `popmax-platform-web`, bundles the fonts GPUI needs, and
exports a `run()` function through `wasm-bindgen`.

## Build

```bash
cargo install wasm-bindgen-cli --version 0.2.121 --locked
bash scripts/build.sh
```

The script builds for `wasm32-unknown-unknown` and writes the generated JS/WASM
into `www/wasm/`. Serve `www/` over HTTP (not `file://`) — for example with
`python -m http.server` — then open `index.html`. Graphics need WebGPU or
WebGL2, and the multithreaded GPUI runtime needs COOP/COEP headers if enabled.
This shell uses the single-threaded web platform, so those headers are not
required.

## Embedding

The generated bundle is plain static JS/WASM, so it can be copied into the
Astro site's `public/` directory and loaded from an iframe or a small loader
script. The interactive HTML replica currently in the landing page remains the
fast, accessible default.
