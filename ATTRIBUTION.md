# Attribution

Every asset gets a row here (file, author, source with version or commit, licence, use) in the same
change that adds it.

| File | Author | Source | Licence | Use |
|---|---|---|---|---|
| `assets/icon/webcraft-512.png` | Rebolon (https://github.com/Rebolon), made with Google Gemini | The image in Rebolon's comment of 2026-12-09 on storytold/artcraft#3029 (https://github.com/storytold/artcraft/issues/3029#issuecomment-7553969188), taken from that page | CC-BY-4.0. Rebolon gave permission for WebCraft to use the icon, with credit, on 2026-12-23 (https://github.com/storytold/artcraft/issues/3029#issuecomment-8010470146), and agreed to CC-BY-4.0 on 2026-12-24 (https://github.com/storytold/artcraft/issues/3029#issuecomment-8024759562). Not covered by WebCraft's MIT OR Apache-2.0. | The app icon: an engraved tarantula on indigo, with its web, in a rounded square. Cropped to the square from the posted JPEG (shown at 876 px), the white surround made transparent with a rounded-corner mask, and resized with Lanczos. |
| `assets/icon/webcraft-{256,128,64,48}.png` | as above | Resized from the same 876 px crop | as above | The icon at the sizes Linux desktops look up in the hicolor theme. |
| `assets/icon/webcraft-32.svg`, `assets/icon/webcraft-32.png` | WebCraft contributors, simplified from Rebolon's icon above (2026-12-24) | Drawn in this repository: the same tarantula and web, redrawn as a bold shape with less detail, in tones sampled from Rebolon's icon; the PNG is rendered from the SVG with cairosvg | CC-BY-4.0, as Rebolon's icon above: a derivative of it | The icon at 32 px, where the full drawing turns to a grey shape. |
| `assets/icon/webcraft-16.svg`, `assets/icon/webcraft-16.png` | as the 32 px row | Drawn in this repository on a 16 unit grid, without the web, in the same tones; rendered with cairosvg | CC-BY-4.0, as Rebolon's icon above: a derivative of it | The icon at 16 px. |
| `assets/icon/webcraft.ico` | as the rows above | The 16, 32, 48, 64, 128 and 256 px pictures above, unchanged, in one file | CC-BY-4.0, as the rows above | The icon of `webcraft.exe` on Windows. |
| `samples/zine/art/*.svg` | WebCraft contributors (2026-12-24) | Drawn in this repository for the sample zine, from plain shapes | MIT OR Apache-2.0, as the repository | The zine's cover and four of its pages. |

The sample sites in `samples/` are contributor-original: their pages, words, people and businesses were made up for this repository
(2026-12-24), and they hold no image, font or file from elsewhere.

The test site in `crates/export/tests/` is contributor-original text. Its image paths
(`hero.png`, `rule.png`) are names only; no image files are committed.
