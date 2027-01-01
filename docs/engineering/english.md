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
