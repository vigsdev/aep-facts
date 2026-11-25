# Changelog

## 0.1.1 (2026-11-25)

- npm package: the repository link in the form npm expects, plus homepage and issue links.
- Published from the Release workflow through npm's trusted publishing, with provenance.

## 0.1.0 (2026-11-24)

First version, split out of [Murre](https://github.com/vigsdev/murre-app).

- Read the After Effects version and build that saved a project, Beta or not, Mac or Windows, and when it was created and saved.
- Read the document ids that link a file to the one it was saved from (`lineage`).
- Comps: id, name, bin, size, frame rate, duration, layer count, and how many other comps use each one.
- Footage items: files, solids and placeholders, with bin, path, size and how many layers use each one.
- Effects (match names), fonts (PostScript names) and the Render Queue (comp, output module, file name, folder).
- `compare` two versions, and `summary` for a project's main format.
- `inspect` example: a readable summary, `--json`, or what changed between two files.
- A browser build (feature `wasm`): `inspect(bytes)`, `compare(older, newer)` and `version()` for JavaScript, through `wasm-pack`, with TypeScript types for what they return.
- A release workflow: a version tag builds the WebAssembly package, creates the GitHub release and publishes to npm.
