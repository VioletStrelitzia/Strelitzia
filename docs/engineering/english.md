# Inside Strelitzia

[User guide](../../README.md#english) · [Architecture and lifecycle diagrams](../architecture.md) · [Research atlas](../research/README.md) · [Offline dashboard](../performance/dashboard.html)

The public downloads still point to 0.2.7 r2. This guide describes development on main. The native host owns the window, platform APIs, process boundaries and asynchronous delivery. Two small libraries let a contributor test reading and navigation without a GPU.

~~~mermaid
flowchart LR
    Host["GPUI host"] --> Shell["Workbench / tab and view state"]
    Shell --> Text["Core / ropes and history"]
    Shell --> Reader["Reader / pixels and passages"]
    Host --> Editor["Editor / layout and hit maps"]
    Editor --> Document["Document / projections"]
    Document --> Schema["violet-markdown / events, block index"]
    Document --> Trial["violet-markdown-native"]
    Trial --> Schema
    Schema --> Text
    Host --> Services["Workspace / storage and search"]
    Services --> Text
~~~

A revision tracks content. A view ID tracks who requested a navigation. A save acknowledgement also requires the correct document instance and save serial. Generated projections can be discarded while unsaved text and undo history remain live.

## Try the workflow

Open a PDF or EPUB and select a passage. Press **Ctrl+Alt+U** to cite it in the opposite Markdown pane. If needed, Strelitzia creates an unsaved note. A single undo removes the insertion. To target an existing note, find it with Ctrl+P and press Alt+Enter. Ctrl-click the citation in the editor, or click it in reading mode.

A local library alias such as `@books` keeps absolute paths out of shared notes. Rebind the alias in the local `[libraries]` table of `settings.toml` on the other machine. An unavailable annotation falls back to the location embedded in the link. A changed document requires confirmation.

## Reproduce

Use Rust 1.100.1, Python 3.12+ and Node 24. The [Linux prerequisites](../../README.md#build-from-source) apply. Use a private X server for GUI checks. The default developer loop is offline after the initial fetch.

~~~sh
cargo fetch --locked
python3 -B tools/dev.py doctor
python3 -B tools/dev.py quick reader
python3 -B tools/dev.py prepare reader
python3 -B tools/dev.py check reader
python3 -B tools/dev.py reading-flow
python3 -B tools/dev.py replay --history
python3 -B tools/dev.py replay --budget-mib 8
python3 -B tools/dev.py docs-check
~~~

`reading-flow` is an optional longer interaction. It selects a PDF title, saves a comment, inserts a link, undoes and redoes the edit, then moves the synthetic library and follows the same link in a new process. It also checks an EPUB chapter in a new draft and compares both book files byte for byte. All input goes to a private X server.

A missing baseline produces a single observation. Short pairs screen for large changes. Only the explicit release series can support release performance claims. The dashboard compares byte accounting, first-page delivery, paired delivery and five offline cache policies. E0 is a hypothesis, E1 a source audit, E2 an isolated test, E3 desktop verification and E4 a verified distribution.

See the [developer workflow](development.md), [research protocol](research.md), [decision log](../decisions/README.md) and [Windows build notes](../windows.md).

## Markdown and wide code blocks

In Live or Reading mode, drag the scrollbar under a wide code block, use a horizontal trackpad gesture, or hold Shift while scrolling over it. Every line in the block moves together. Adjacent blocks keep their own offsets. In Chinese prose the editor also recognizes unpaired double asterisks around a phrase ending in Chinese punctuation immediately before a Han character. This display extension leaves the original bytes intact.

The [parser study](../research/text-editing.md#五重写-markdown-解析器能省多少) separates parsing, projection construction and local edits. Use `cargo run --release --locked -p violet-document --example markdown_cost` for the synthetic timing probe. Run it again with `-- --heap` to measure requested Rust heap bytes separately.

## Native checks and their limits

The [first successful run on both systems](https://github.com/VioletStrelitzia/Strelitzia/actions/runs/52992013891) covers Full and Lite, native module installation and document safety. Linux also exercised a desktop session, rotated PDF tiles and Vulkan sampling. Windows Server exercised D3D11 WARP, including a 256-value texture round trip and a PDF page drawn directly into a 400 × 483 surface. Those checks establish that the interfaces work on software adapters. Physical GPU performance, input methods and display scaling require separate tests. See the [measured inputs and observations](../measurements/2026-12-31-iteration.json).

## Markdown engines

Main uses `violet-markdown-native` for development, Full, Lite and release packaging. Only `md-trial` separates the 0.3 development profile (`violet-md-native`) from installed data. Check `--markdown-engine` and `--profile-name` before using a copy. Manual saves still modify the opened file.

The [first dual-engine build](https://github.com/VioletStrelitzia/Strelitzia/tree/fb1c10f52399060ce5918793bc887608ed2ab259) provided independent executables. [Frozen expectations](../../benchmarks/fixtures/markdown.sha256) now preserve the agreed syntax, navigation, document and projection signatures for 1,619 fixtures and edit histories. CI checks flat input against the Rope, and incremental against rebuilt views. The upstream archive supplies test strings only. Current binaries cannot select the former engine.

~~~mermaid
flowchart LR
    Input["Buffer transaction"] --> Range["Pending changes"]
    Range --> Local["Validate dependencies and complete block boundaries"]
    Local --> Snapshot["Splice immutable pages"]
    Local -->|uncertain| Background["Cancellable rebuild"]
    Background --> Snapshot
    Snapshot --> View["Visible projection and hit map"]
    View -->|large native file| Region["Find nearest trusted checkpoint"]
    Region --> View
~~~

Each page covers 128 logical lines. The block index stores subtree byte and line counts. A local change can splice an entire container while keeping suffix positions relative. Idle work repacks expanded rows, skips visible pages and checks its budget between pages. A revision or document instance change invalidates pending results. The viewport requests fence highlighting on demand in long notes.

For local Markdown above 20 MiB and through 100 MiB, the native parser retains the complete Rope and builds a sparse index. The viewport gets the first confirmed region before global definitions. Uncertain links stay literal. Complex regions may remain source-only. Larger files use the existing paged read-only path. The limit for SSH, compressed trajectories and structured data is unchanged.

### Results at the trial commit

| Observation | Reference | Native |
|---|---:|---:|
| 1 MiB mixed Markdown, parse only | 6.230 ms | 6.195 ms |
| 1 MiB mixed Markdown, build and drop document | 13.499 ms | 14.351 ms |
| Parser peak requested Rust heap | 6.81 MiB | 0.537 MiB |
| Retained document heap | 2.61 MiB | 2.61 MiB |
| 256 KiB table construction | 5.658 ms | 4.724 ms |
| Linux input / scroll P95 | 11.036 / 16.079 ms | 11.078 / 16.349 ms |
| Linux x64 executable | 48.37 MiB | 48.63 MiB |
| Windows x64 executable | 40.65 MiB | 40.64 MiB |

The kernel timings use four alternating pairs with six warm samples per process. The allocation probe excludes the input, C allocations, allocator metadata and GPU memory. The desktop probe recorded 128 events per engine and action on Linux Xvfb with software Vulkan, ending at the viewport paint callback. It does not measure external pixels. A 100 MiB in-memory fixture delivered its first trusted region in 0.102 ms and completed indexing in 111.332 ms in one run. A separate desktop fixture verified a manual save, undo, redo and reopening.

The [two-platform run](https://github.com/VioletStrelitzia/Strelitzia/actions/runs/53122629740) found zero differences on 1,218 public cases and 16,384 edit steps per platform. The corpus includes 1,018 upstream test strings. Its repository subset grows as documentation changes. Frozen pre-refactor projections guard shared code. Twelve pairs of content viewports matched across three modes and four scales. At that revision, mixed document builds still took longer despite a lower parser peak and a shorter cancellation delay.

### Following the same events through the editor

[The follow-up](../research/markdown-engine.md#为什么纯解析相近完整构建却更慢) changes one input at a time. A flat string benchmark counts event ranges. A second probe supplies a Rope to the same consumer. Document construction then adds source positions, compact rows, links and folds. The original native implementation repeatedly stitched a line at a leaf boundary, copied its tokens, and looked up the line again in the document layer.

The native projector now borrows the parser's physical line boundaries when they agree with the Rope. Unicode separators can force the original lookup. Both engines stage single-line containers and commit their marks directly to the page. Separate bitmaps track which rows are packed and which edits are independent of external definitions.

| Linux x64, same-run median | Earlier native | Updated reference | Updated native | Native goal |
|---|---:|---:|---:|---:|
| 1 MiB mixed, flat input | 6.633 ms | 6.758 ms | 3.955 ms | 5 ms |
| 1 MiB mixed, build and drop | 15.660 ms | 10.482 ms | 8.553 ms | 11 ms |
| 256 KiB table, build and drop | 4.894 ms | 4.414 ms | 2.872 ms | 4.5 ms |

The [four-program record](../measurements/2027-01-01-markdown-profile.json) contains all 24 observations per metric. One native parsing sample reached 5.093 ms. The other 23 met the goal. Both construction goals held for all 24 samples. Requested native heap peaked at 1.40 MiB during mixed document construction, down from 3.50 MiB. The returned document retained 0.98 MiB with either engine. The new Linux native Full executable is 205.25 KiB smaller. The previous and updated native applications matched across 12 Linux viewport comparisons. These are kernel timings and rendering checks. End-to-end latency on consumer Windows devices remains unmeasured.

### Testing edits in local copies

[A follow-up comparison](../research/markdown-validation.md#一次回车如何改变默认选择) found a case where a table inside a quote absorbed the next unprefixed line during editing. The container scanner now follows the table until its actual end. A quoted paragraph bounded by explicit blank quote lines can update independently after checking its structure and links. Switching tabs can retain numeric column widths with weak table identities. Links, samples and hit maps remain local to the active view.

The [anonymous results](../measurements/2027-01-01-markdown-default.json) cover 64 UTF-8 notes, 110 cases and 352 edit steps. Every original digest matched after checking. Whole-corpus build and drop took a median 13.46 ms with native and 14.10 ms with reference after input preparation. The largest temporary parser heap request total was 56.9 KiB versus 988.9 KiB. Both engines retained the same estimated document weight. With 128 fast input events each, viewport callback P95 was 5.15 ms for native and 4.85 ms for reference. Fixed-cadence switching with clipboard checks was slower for native. Standalone switching without clipboard traffic had similar medians, 4.80 and 5.11 ms. These are Xvfb measurements. See [the follow-up](#from-an-edit-to-a-visible-frame) for compositor and IME observations.

Set `STRELITZIA_VAULT` explicitly for the optional local commands. The differential and cost probes use in-memory copies. The Xvfb check edits disposable copies and verifies byte-exact restoration. No private logs or notes belong in the public tree.

~~~sh
python3 -B tools/dev.py md-diff --local-vault --boundaries
python3 -B tools/dev.py md-profile --local-vault
python3 -B tools/dev.py md-vault --current "$NATIVE" --baseline "$BASELINE"
~~~

### Reproduce the study

Run these commands from a checkout with the locked dependencies available. The routine checks use a two-minute warm budget.

~~~sh
python3 -B tools/dev.py quick markdown
python3 -B tools/dev.py check markdown
python3 -B tools/dev.py md-replay
python3 -B tools/dev.py md-profile
python3 -B tools/dev.py md-diff --fetch-inputs
python3 -B tools/dev.py md-diff --ci --optimized
python3 -B tools/dev.py md-report --archived
~~~

`md-profile` runs two short rounds by default and stores the results under `target/lab/markdown/profile`. On Linux, `--cpu 2` pins the probe to an available logical CPU. The optional `--pairs 4` runs four rounds. The archived report is read-only.

The last command regenerates the [offline report](../performance/markdown-engine.html) from [reviewed data](../measurements/2027-01-01-markdown-engine.json). Open it locally. To run a new experiment, build on a clean Linux x64 or Windows x64 checkout first. Windows requires the MSVC C++ tools and Windows SDK. [Windows trial workflow](../../.github/workflows/markdown-trial.yml).

~~~sh
python3 -B tools/dev.py md-build
python3 -B tools/dev.py md-build --verify
python3 -B tools/dev.py md-report --measure
python3 -B tools/dev.py md-large
~~~

Linux desktop checks also need Xvfb, xdotool, xclip, Pillow and ImageMagick. They use disposable profiles on a private display.

~~~sh
python3 -B tools/dev.py md-large --desktop dist/0.3-dev/markdown-native/linux-x64/native/violet
python3 -B tools/dev.py md-report --desktop
python3 -B tools/dev.py md-report
~~~

Results go to `dist/0.3-dev/markdown-native`. Private vault sampling is a separate local opt-in. It reads selected UTF-8 notes, edits in-memory copies and rechecks the original digests. No repository job requests private notes. The [Chinese series](../README.md#文档内核) describes failed shortcuts, counterexamples, resource limits and the conditions for revisiting the default.

<a id="frame-latency"></a>
### From an edit to a visible frame

An input callback can replace text and paint before the background syntax job even starts. In the tuned Linux build, X11 drains the event batch before waking a visible window with pending work. A successful early submission adjusts the next timer deadline. Normal refresh ticks keep their phase. Wayland still follows the compositor callback. Both Linux paths stop resubmitting a retained scene merely because a recent burst crossed GPUI's input-rate threshold. A separate fix measures the parser's quiet period from the last edit, even if the async task starts after a frame.

| Median, 24 events per cell | X11 control | X11 paced | Nested Wayland control | Nested Wayland paced |
|---|---:|---:|---:|---:|
| Key down to viewport paint | 5.86 ms | 1.72 ms | 1.68 ms | 1.88 ms |
| Key down to external pixels | 16.49 ms | 9.76 ms | 18.19 ms | 18.49 ms |
| Wheel to external pixels | 18.00 ms | 8.48 ms | 18.52 ms | 18.30 ms |
| Unchanged submissions, 100–1,100 ms after a burst | 56 | 0 | 54 | 0 |

[Raw synthetic samples and anonymous aggregates](../measurements/2027-01-02-markdown-latency.json) include both orders, sample gaps and feedback tickets. X11 used software Vulkan. The nested Weston client used Intel Vulkan. The two backends have different presentation paths. Wayland changes were below the pixel sampling interval. Physical scanout remains unmeasured. A separate GNOME session produced no confirmed presentation and was excluded. Fcitx5 and Rime passed cancellation, correction, second choice, punctuation, save and undo in both external and inline modes.

Use the [isolated recipes](testing.md#隔离的帧延迟短测) after staging a tuned build. An untuned Cargo checkout uses upstream GPUI. The optional diagnostic executable targets only its own synthetic document.

~~~sh
BIN="$PWD/dist/0.3-dev/markdown-native/linux-x64/native/violet"
xvfb-run -a -s "-screen 0 1440x1000x24 -noreset -nolisten tcp" python3 -B tools/lab/md_latency.py "$BIN" --platform x11
~~~

### Specialized native kernels

The editor uses a shared extended-grapheme boundary for cursor movement, word selection and emergency wrapping. ICU still supplies line-break opportunities. The old segmentation library remains a development oracle in the core and an indirect dependency of the graphics stack. The Markdown parser folds reference keys with a 2,973-byte Unicode 18 table. Excel serial dates are formatted into a caller-owned 19-byte buffer.

~~~mermaid
flowchart LR
    Input["Immutable source"] --> Full["Complete semantic stream"]
    Input --> Narrow["Source-backed projection events"]
    Full --> Checks["Frozen examples and differential checks"]
    Narrow --> Rows["Document pages"]
    Rows --> View["Projected rows"]
    View --> Breaks["Grapheme starts and ICU opportunities"]
    Input --> Motion["Cursor and word navigation"]
    Data["3,840 B boundary data"] --> Breaks
    Data --> Motion
~~~

The projector can skip ordinary text already held by the Rope. Structural events and literal single stars needed for Chinese emphasis remain visible. Batching requires a known paragraph and resolved inline scopes. Unclosed syntax can still accumulate a large queue. See the [Markdown study](../research/markdown-engine.md) and [Unicode provenance](../../crates/violet-markdown-native/tables/README.md).

~~~sh
python3 -B tools/dev.py quick markdown
python3 -B tools/dev.py text-kernel --extended
cargo test --locked -p violet-document --lib exhaust_calendar_against_previous_date_arithmetic -- --ignored
~~~

[Raw measurements](../measurements/2027-01-02-text-kernel.json) include two paired rounds for the new fixtures, the earlier unsuccessful variants, four rounds on the familiar input groups and aggregate timings on disposable copies. Full construction of the 1 MiB mixed fixture moved from 8.21 to 7.53 ms. Parsing alone remained close to 3.8 ms. After a warm scrolling pass with the application pinned to the same four cores, the median dispatch-to-paint callback went from 0.918 to 0.978 ms. Both runs reused all shaped rows. There is no demonstrated scrolling speedup.

The Linux Full image went from 50,754,208 to 50,115,232 bytes. The main size saving came from sharing expensive traversal, syntax and scheduler routines across callers. The image size excludes the debug link and does not measure process residency.

## Local redraws, long scopes and workspace scans

A completed single-row edit can supply a proven invalidation interval. Each pane checks the document epoch, the pending line identities and the absence of preedit before reusing projections. A late edit can reuse a shaped prefix only at a confirmed overflow with the same glyphs, coordinates and segmentation context.

~~~mermaid
flowchart LR
    Change["Edit and pending rows"] --> Check["Same identities and epoch?"]
    Check -->|Yes| Rows["Replace affected projections"]
    Check -->|No| Full["Rebuild visible projection"]
    Rows --> Wrap["Validate shaping and prior breaks"]
    Wrap --> Hit["Rebind current hit regions"]
    Full --> Hit
~~~

The native scanner keeps unresolved inline positions in compact slots. A far closing delimiter can still require linear storage and additional replay time. A trajectory edit composes shifts only after the whole record and field boundaries agree. A Han subsequence can reject impossible path candidates. Remaining paths use the original ranker. Open text and disk blocks share a line scanner.

~~~sh
cargo test --locked -p violet-editor --lib viewport::
cargo run --locked --release -p violet-document --example markdown_cost -- --scopes
cargo run --locked --release -p violet-document --example markdown_cost -- --records
cargo run --locked --release -p violet-workspace --no-default-features --example review_cost
~~~

[Paired readings and rejected trade-offs](../measurements/2027-01-02-layout-search.json) include the higher cost of a link closing at the end of a long paragraph. The two private desktop runs changed direction across pairs. They establish correctness and work counts only.

## Formula surfaces and PDF residency

~~~mermaid
flowchart LR
    TeX["RaTeX display list"] --> Grid["Device transform"]
    Grid --> Mask["Coverage or RGBA"]
    Mask --> Pixels["Transparent pixels"]
    File["System PDF renderer"] --> Ready["Visible page"]
    File --> Cold["Lossless packets"]
    Cold --> Ready
    Pixels --> GPU["On-demand GPUI upload"]
    Ready --> GPU
    Ready --> Coordinates["Selection and annotation coordinates"]
~~~

The native raster path draws the existing math geometry without a PNG round trip. The old renderer remains a dev-only pixel oracle. A window shares immutable plans across sizes and has separate entries for display mode and palette. The runtime graph has one tiny-skia and one PNG version. The glyph and emoji caches retain up to 2 MiB and 1 MiB of pixel data respectively, with separate count caps.

PDF prefetch classifies 64 pixels at a time. A white group stores only its tag. A sparse group keeps a mask and the original nonwhite values. Dense gray, opaque color and alpha-bearing groups remain lossless. In a nine-page local check, six grayscale bodies dropped from 5.89 to 1.50 MiB and three covers from 11.12 to 7.00 MiB. These are aggregate CPU pixel payloads. Actual process and display latency require separate observations. Search refinement uses completed misses and live word boxes. Rotated pages check the actual device aspect before interpreting word coordinates.

~~~sh
cargo test --locked -p violet-document --lib math::
cargo test --locked -p violet-reader --lib
cargo run --locked --release -p violet-document --example markdown_cost -- --formula
cargo run --locked --release -p violet-reader --example pixel_cost
python3 -B benchmarks/pdf_pages.py --mask-overlap
python3 -B tools/dev.py reading-flow
~~~

[Measurements](../measurements/2027-01-02-reader-raster.json) include the alternate timing orders and a failed cropping experiment. Identical page coordinates produced different pixels in overlapping Poppler crops of a synthetic one-bit stencil. The renderer keeps a complete crop until its replacement is ready.

## Delivering a paragraph with a late delimiter

The native scanner can commit an isolated opener if its unique matching end is proven. The pending close runs after scanning the interior. Ambiguous markup still uses the compact spool. The document builder now binds a scratch row lazily and only seals it at an actual break event or paragraph end. This keeps cross-line math and grouped rows intact and grants no new edit independence.

~~~sh
cargo run --release --locked -p violet-document --example markdown_cost -- --scopes --delivery
cargo test --locked -p violet-markdown-native --lib inline::
~~~

[Paired evidence](../measurements/2027-01-02-scope-streaming.json) separates iterator setup, the next interval to the first inline event and remaining consumption. The 4,096-line terminal strong case went from 1.70 to 0.97 ms for the full build. Peak temporary plus retained output allocations dropped from 2.30 to 0.39 MB. A closer competing with markers inside code remains a conservative case. These times exclude window rendering.

## Opaque grayscale pages in the image atlas

The tuned application now accepts an opaque, single-channel image in the color draw pass. The shader replicates the red sample to RGB and sets alpha to one before applying the ordinary clip and opacity. A gray page uses a distinct image key and its own lifetime, even though the format is shared with glyph masks. A single tinted pixel or a nonopaque alpha value keeps full color. Stock Cargo builds and unknown precompiled Windows shaders keep the BGRA path.

~~~sh
python3 -B tools/test-page-profile.py
~~~

Run after fetching the locked dependencies. Linux uses Xvfb, Mesa Vulkan and Poppler. Windows uses the SDK shader compiler and D3D11 WARP. The [application study](../measurements/2027-01-02-page-surface.json) pairs the same executable with and without `VIOLET_PDF_BGRA=1`. All twenty synthetic Linux crops agreed exactly. The first gray payload fell from 4,377,600 to 1,094,400 bytes. Mixed pages retain color. These counters do not measure committed video memory or frame latency.

## One Linux shaping stack

The tuned Linux build shares HarfRust 0.12, Skrifa 0.44, read-fonts 0.41 and fontdb 0.23 across the editor, SVG and raster consumers. An offline graph check restricts the four substitutions. Windows keeps its existing system text backend.

~~~sh
python3 -B tools/test-font-profile.py
~~~

[Full and Lite checks](../../tools/test-font-profile.py) include a changed-checksum rejection. The [paired Full builds](../measurements/2027-01-02-font-stack.json) differed by 989,184 bytes. All 24 synthetic desktop crops and 12 diagram pairs agreed. Short input and scroll comparisons were mixed. See the [build and replay commands](testing.md#共享字体栈).

## Raster previews and queued uploads

An RGB preview decodes into the suffix of a BGRA allocation. The converter fills disjoint regions first, then handles the overlapping tail one pixel at a time. Compatible single-frame WGPU uploads retain an immutable frame until submission or cancellation. Multi-frame and swizzled data keep the existing path. Standalone photos and book images survive palette changes without duplicate uploads.

~~~sh
cargo test --locked -p violet-editor --lib media::raster
python3 -B tools/test-page-profile.py
~~~

The [study](../measurements/2027-01-02-image-storage.json) includes a failed attempt to merge generic JPEG reader types, corrected by using three concrete entry points inside the pinned library. Full CPU copy counts and process residency are separate measurements. See the [desktop commands](testing.md#图片预览与上传).

## Sharing dense grammar actions

The tuned build groups symbol columns only when they agree in every dense state. Each state points to a byte template and a separate action array. The iterator visits original symbols in their original order and skips zero slots. Tiny tables keep direct lookup.

~~~sh
python3 -B tools/test-tables.py
python3 -B tools/test-parsers.py
~~~

The [paired measurements](../measurements/2027-01-02-action-tables.json) cover all nine grammars. Dense tables shrink from 1,421,880 to 578,992 bytes. The Linux Full executable is 46,863,264 bytes (44.69 MiB), including its Chinese fonts. Full and incremental parsing timings stayed close. The improvement in exhaustive lookahead enumeration is specific to that operation. See [commands for the previous generator and timing inputs](testing.md#语法动作表验证).
