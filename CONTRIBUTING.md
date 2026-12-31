# Contributing

Start with an issue for a workflow or design change. For a small fix, include the shortest steps that showed the problem, its effect, and how you checked it. For visible changes, attach a screenshot with synthetic files and a clean workspace.

## Development

Use the [short feedback loop](docs/engineering/english.md) for ordinary changes.
Start with `python3 -B tools/dev.py check --plan` and run `python3 -B tools/dev.py check` after preparing dependencies. The local deadline defaults to two minutes. Keep measurement data outside the public source roots until it has been reviewed. See the [research protocol](docs/engineering/research.md) for evidence levels and the [decision log](docs/decisions/README.md) for tradeoffs.


Use Rust 1.100 or newer. The [manual](MANUAL.zh-CN.md#配置和构建) covers native prerequisites. The [maintenance guide](docs/development.md) maps the editing, layout and workspace subsystems to their owners.

```sh
cargo fmt --all -- --check
cargo check --locked -p violet-app
cargo test --locked --workspace
```

Keep edits undoable. Check that a preview or an unapplied change cannot write to disk. Use temporary copies for save and recovery checks. For performance reports, keep the executable hash, hardware, display backend, cache policy, sample counts, and the slow observations. Keep Wine numbers separate from Windows hardware results.

## Submitting

Never attach real agent logs, credentials, private paths, or screenshots containing customer material. Keep generated build output and installation packages out of Git. Check the [license](LICENSE), including section 2, before contributing. Only submit work you may distribute on the project's terms.
