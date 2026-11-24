# aep-facts

Read facts from an Adobe After Effects project file (`.aep`), without After Effects.

You get a project from someone. Will your After Effects open it? Which fonts and plugins does it need? Is any footage missing? Which comp is the final render? Which of these four `.aep` files was saved from which?

`aep-facts` answers that from the file itself, in a few milliseconds. It only reads bytes: nothing is written, run, opened or sent anywhere.

```text
$ cargo run --example inspect -- "Brand Film_v3.aep"
Brand Film_v3.aep
Saved with    After Effects 27.1 (build 52) Beta, Mac, 2026-11-23 14:51
Main format   1920×1080 · 30 fps · 144 comps
Final renders 01 Render - PostTime (120 s), 00 Main (110 s), 02 Split-Cliq-UI (110 s)…
Footage       182 files, 78 solids · 39 imported but unused
Fonts         Arial-BoldMT, ArialMT, Inter-Medium, Lato-Bold…
Effects       51, all built in
Render Queue  01 Render - PostTime → HQ-Start.mp4 (H.264 - Match Render Settings - 40 Mbps)
```

## What it reads

| | |
|---|---|
| **Saved with** | The After Effects version and build ("27.1", build 45), Beta or not, Mac or Windows |
| **When** | Created and last saved, as written inside the file. Copying the file doesn't change them |
| **Family** | Document ids that link a file to the one it was saved from, through renames, copies and auto-saves |
| **Comps** | Id, name, bin, width, height, frame rate, duration, number of layers, and how many other comps use it (top-level or precomp) |
| **Footage** | Every file, solid and placeholder: name, bin, full path, width and height, and how many layers use it |
| **Effects** | Match names of every effect, including third-party plugins |
| **Fonts** | PostScript names of the fonts text layers use |
| **Render Queue** | Each queued comp, with its output module template, file name and folder |

And from those:

- **What changed between two versions:** comps added, removed, renamed or resized, footage added or dropped, new effects, fonts in and out.
- **The project's main format**, like "1920×1080 · 30 fps · 155 comps". It comes from the longest top-level comp, since final renders are rarely inside another comp.
- **Which file was saved from which**, and whether two files started as the same project.

## Install

For JavaScript (browser or Node), from npm:

```sh
npm install aep-facts
```

For Rust, it's not on crates.io yet. Add it from Git:

```toml
[dependencies]
aep-facts = { git = "https://github.com/vigsdev/aep-facts" }
```

Rust 1.88 or newer. Dependencies: `serde` and `serde_json` (plus `wasm-bindgen` and `serde-wasm-bindgen` with the `wasm` feature).

## Use

```rust
fn main() -> Result<(), aep_facts::Error> {
    let info = aep_facts::read_file("Brand Film_v3.aep")?;

    println!("Saved in After Effects {}", info.saved_with.as_deref().unwrap_or("?"));

    // Top-level comps, longest first: the likely final renders.
    let mut finals: Vec<_> = info.comps.iter().filter(|c| c.is_top_level()).collect();
    finals.sort_by(|a, b| b.duration.total_cmp(&a.duration));
    for c in finals {
        println!("{} · {}×{} · {:.0} s", c.name, c.width, c.height, c.duration);
    }

    // Files that are imported but not used in any comp.
    for f in info.footage_items.iter().filter(|f| f.path.is_some() && f.used_in == 0) {
        println!("unused: {}", f.name.as_deref().unwrap_or("?"));
    }
    Ok(())
}
```

Comparing two versions:

```rust
let v1 = aep_facts::read_file("Brand Film_v1.aep")?;
let v2 = aep_facts::read_file("Brand Film_v2.aep")?;

let changes = aep_facts::compare(&v1, &v2);           // comps, footage, effects, fonts
let same = aep_facts::lineage::same_family(&v1, &v2); // started as the same project?
let from_v1 = aep_facts::lineage::saved_from(&v2, &[&v1]).is_some();
```

`aep_facts::parse(&bytes)` does the same as `read_file` for bytes already in memory. Every type serializes to JSON with `serde`, with camelCase field names.

### From the command line

```sh
cargo run --example inspect -- project.aep            # a readable summary
cargo run --example inspect -- --json project.aep     # everything, as JSON
cargo run --example inspect -- v1.aep v2.aep          # what changed from v1 to v2
```

### In the browser (WebAssembly)

The npm package is the same reader built for the browser, at about 130 KB (58 KB compressed). A file of 27 MB reads in about 40 ms. It comes with TypeScript types for everything it returns (`Inspected`, `AepInfo`, `Compared`…).

```js
import init, { inspect, compare } from "aep-facts"
```

To build it yourself:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
wasm-pack build --target web --release --features wasm
```

That writes a `pkg/` folder (the `.wasm`, its JavaScript and TypeScript types). Using it:

```js
import init, { inspect, compare } from "aep-facts"   // or "./pkg/aep_facts.js"

await init()
const bytes = new Uint8Array(await file.arrayBuffer())   // a File from a drop or <input type="file">
const { info, summary } = inspect(bytes)                 // throws if it isn't an .aep
console.log(info.savedWith, summary?.width, summary?.height)

const { changes, sameProject, savedFromOlder } = compare(olderBytes, newerBytes)
```

Nothing leaves the browser: the page reads the file and passes its bytes in. Fields are camelCase, missing values are `null`. Use `--target nodejs` for Node.

## What's in the API

| | |
|---|---|
| `parse(&[u8])`, `read_file(path)` | Read a project. Returns `AepInfo` |
| `AepInfo` | Everything in the table above |
| `AepComp` | A composition. `is_top_level()` is true when no other comp uses it |
| `AepFootage`, `FootageKind` | A footage item: `File`, `Solid` or `Other` |
| `RenderQueueItem` | One item in the Render Queue |
| `compare(&old, &new)` → `VersionDiff` | What changed between two versions |
| `summary(&info, main_ids)` → `ProjectSummary` | The main format, and how many comps |
| `lineage::family`, `same_family`, `saved_from` | Which files belong together, and which came from which |
| `version_of(&head)` | The version bits in a `head` chunk |
| `Error` | `NotAnAep`, `TooBig`, `Io` |

## How sure is it?

The `.aep` format isn't documented by Adobe. What's read here was worked out from real projects, After Effects CS5.5 to 27 Beta, and checked against what After Effects itself reports through scripting. On projects with 150+ comps and 180+ footage files, these all matched:
- every comp's id, name, size, frame rate and duration
- which comps are top-level
- every footage path
- every font

Read with care:

- **Unknown is skipped, not guessed.** If something doesn't look as expected, that part is left out. A future After Effects that moves things gives back less, never something wrong.
- **Damaged files don't stop it.** A cut-off file returns whatever could be read. Limits on depth and list size keep a malformed file from using unbounded memory.
- **Version bits** are checked against files saved by After Effects 23 to 27. Patch numbers (the `.1` in 25.6.1) aren't read.
- **Render Queue output details** are only matched to queue items when every item has an output module. Projects with several queued items have been checked less than single ones.
- **Solids have no name here.** The Project panel shows names like "Black Solid 1"; where those are stored hasn't been found yet.
- **Three fonts are left out:** AdobeInvisFont, Myriad-Roman and MyriadPro-Regular. The text engine lists them in every project. A project that really uses Myriad Pro won't show it.

## What it doesn't do

- No writing. It never changes a project.
- No `.aepx` (XML) projects.
- No layer details, keyframes, expressions, masks or effect settings, and nothing that needs After Effects to evaluate. For that depth, look at [aep-reader](https://github.com/yueli-fx/aep-reader).
- No checking of the files a project points at. Paths are returned as saved; whether they exist on this computer is up to you.

## Safety

`aep-facts` reads bytes and returns data. It doesn't run scripts or expressions, follow links, load plugins, touch the network or write files. `read_file` opens the file read-only and refuses files over 1 GB.

## Contributing

Issues and pull requests are welcome, especially `.aep` layouts that read wrong.

Please **don't attach or commit real project files**: they hold other people's work and file paths. Tests build small projects in code (`src/sample.rs`). To check a real file locally, use a copy:

```sh
AEP=/path/to/a/copy.aep cargo test real_file -- --ignored --nocapture
```

Before sending a change:

```sh
cargo test
cargo clippy --all-targets
```

## Releasing

1. Set the new version in `Cargo.toml`, and move the changes under a `## <version> (<date>)` heading in `CHANGELOG.md`.
2. Commit, tag and push:

   ```sh
   git tag v0.2.0 && git push --follow-tags
   ```

The **Release** workflow then checks the tag matches `Cargo.toml` and runs the tests and Clippy. It builds the WebAssembly package and creates the GitHub release, with the npm package (`.tgz`) and the `.wasm` attached and that version's changelog as the notes. Last, it publishes to npm.

Publishing to npm uses npm's **trusted publishing**: npm trusts this repository's Release workflow, so there's no token to keep and no one-time code to type. It's set up once on npmjs.com (aep-facts → Settings → Trusted Publisher → GitHub Actions: repository `vigsdev/aep-facts`, workflow `release.yml`). Running the workflow by hand ("Run workflow" on the Actions tab) builds and checks without releasing; the package is kept as a download on the run.

## Where it came from

Split out of [Murre](https://github.com/vigsdev/murre-app), a local-first desktop app for After Effects projects. Murre uses it to show which After Effects saved each version, what changed between versions, and what an unscanned project needs.

## License

[MIT](LICENSE).

After Effects and Adobe are trademarks of Adobe. This project isn't affiliated with or endorsed by Adobe.
