# Attribution

The Board kit is Kition's own code (Apache-2.0, [LICENSE](../LICENSE)).
The engine links these libraries; every one is shipped inside the kit's WebAssembly module and the
headless `kition-board` executable.

| Library | License | Through |
|---|---|---|
| Kition SDK: `kition-kit`, `kition-headless`, `kition-kit-server` | Apache-2.0 | direct, pinned by commit in `Cargo.toml` |
| Kition SDK: `kition-kdm`, `kition-kit-process-protocol` | Apache-2.0 | the Kition SDK crates above |
| serde, serde_json | MIT OR Apache-2.0 | direct |
| zip | MIT | direct (the `.kboard` container) |
| sha2 | MIT OR Apache-2.0 | direct (parameter digests) |
| thiserror | MIT OR Apache-2.0 | direct |
| ttf-parser | MIT OR Apache-2.0 | direct (text metrics) |
| resvg, usvg | Apache-2.0 OR MIT | direct (the raster and the PNG and SVG exports) |
| tiny-skia | BSD-3-Clause | `resvg` |
| krilla, krilla-svg | MIT OR Apache-2.0 | direct (the PDF export) |
| base64 | MIT OR Apache-2.0 | direct (exported files in command answers) |

Fonts come from [KitionAI/kition-resources](https://github.com/KitionAI/kition-resources) (per-file author,
source and SHA-256 in its ATTRIBUTION.md), not from this repository. Neither the WebAssembly module nor
the `kition-board` executable has one compiled in, and neither package holds one: `resources.lock.json`
lists them, each with its SHA-256, its license file and the npm package it comes in, and the host lends
the ones a board's text needs. [NOTICE](../NOTICE) carries their copyright lines and the OFL text.

| Font | License | Use |
|---|---|---|
| Inter (`Inter-Variable.ttf`) | OFL-1.1 | Latin text, measured and drawn |
| Droid Sans Fallback (`DroidSansFallbackFull.ttf`) | Apache-2.0 | Chinese and Japanese text |
| Nanum Gothic (`NanumGothic-Regular.ttf`) | OFL-1.1 | Korean text |
| Lora (`Lora-Variable.ttf`) | OFL-1.1 | Text set in serif |
| JetBrains Mono (`JetBrainsMono-Variable.ttf`) | OFL-1.1 | Text set in monospace, and code in Markdown |

The full dependency list with versions is `Cargo.lock`; `cargo tree -e normal` shows which crate
brings in which. When a dependency is added, add its row here in the same change.

The editor in `web/` is built on `@kition/base` (kition-base, Apache-2.0) and draws Kition Tessera's
icons from `@kition/tessera` (Apache-2.0); its npm dependencies are listed in `web/package.json`
under their own licenses.
