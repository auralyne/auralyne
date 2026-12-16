# Model family logos

Drop one logo per model family here as `<slug>.png`
(recommended 256x256, transparent background). The app
resolves `media/families/<slug>` to the first available
extension in this order: png, webp, svg, jpg.

The `.svg` files are auto-generated placeholders — replace
them with real artwork; add the filename to
`catalog-index.json` → `media` when adding new files.

Detection is automatic from the model name/repo
(see `src-tauri/src/marketplace/family.rs`).
