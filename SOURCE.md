# Strelitzia · Source record

## 0.2.6 source preview

The current development line starts from [v0.2.5](https://github.com/VioletStrelitzia/Strelitzia/tree/v0.2.5). [Commit 4240f6d](https://github.com/VioletStrelitzia/Strelitzia/commit/4240f6dd03669513b0905da2919c21525d72a158) contains the application changes, bundled examples and screenshots. The [published downloads](DISTRIBUTION.md) are for 0.2.5. To try the changes, [build the current source](https://github.com/VioletStrelitzia/Strelitzia#build-from-source).

| Preview build | Full executable | Lite executable |
| --- | ---: | ---: |
| Linux x64 | 48.71 MiB | 47.89 MiB |
| Windows x64 | 37.59 MiB | 36.98 MiB |

The figures are local executable sizes, measured before archive compression. Startup latency and process memory were not benchmarked for this version.

- **Reading** · [Classic MOBI and PalmDOC](crates/violet-document/src/book/palm.rs), [PDF text selection](crates/violet-app/src/tex/text.rs) and [local annotations](crates/violet-app/src/reading/notes.rs).
- **Data** · [Read-only sheets and arrays](crates/violet-document/src/sheets.rs) feed the existing virtual grid. The [optional Python reader](crates/violet-app/src/sheets/preview.py) runs only after confirmation. The app does not install the interpreter or data libraries.
- **Code** · [Offline package checks](crates/violet-app/src/modules/packages.rs) and [local execution](crates/violet-app/src/run.rs) use the same runner definitions in Full and Lite.

Local checks covered 60 document tests, two module tests and 16 selected application tests. The environment-dependent TeX round trip was skipped. The Linux walkthrough checked output from all ten language runners. Wine checks covered both installers, module handling and opening XLSX, MOBI, EPUB and NPZ files. Native Windows graphics, PDF rendering and input methods still need hardware validation. See the [walkthrough and screenshots](docs/experience.md).

## 0.2.5

Development continues from [the bilingual 0.2.4 tree](https://github.com/VioletStrelitzia/Strelitzia/commit/6bcf54fb5196e729d4b09e3cd1be84277b5af940). The [language modules](crates/violet-modules/runners/) are small, platform-independent data files. Runtime and compiler binaries are supplied by the user. Book reading and local annotations are part of the application in both editions.

`tools/source-snapshot.py` records source files and packages in the versioned manifest. It also exports the language modules with their license. `tools/verify-release.py` checks the four desktop builds against those bytes and verifies the packaged EPUB example. These packages use [MITNC-1.1](LICENSE) for the project's own work.

The [verification record](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-verification.json) refers to the [commit used for compilation](https://github.com/VioletStrelitzia/Strelitzia/commit/b6c160a2a23e74ccd9b99f965260a16060d7ea8e). The public tag adds the landing pages, English examples and screenshots, release guides and the brand kit export list. The [release manifest](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-manifest.json) identifies that tag's source tree. The application code, language recipes and pinned dependencies are identical.

## 0.2.4 public import

The input archive was verified against its inventory of 536 files. Input archive SHA-256 `c7c542d70e80bb0898735fb05ee0a82bc0bff087dbf6651ed2c8f1cda6f82546`. This identifies the original archive used to prepare the public tree. It differs from the checksum of a public source download.

The Linux and Windows application executables and offline module files retain their original bytes. Packaging adds the project license.

This public import omits local-only illustrations and adjusts related links. License notices and packaging instructions were added without changing editor behavior. The [release](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.4) provides platform downloads and hashes. Older development reports may refer to internal package checksums. Use the public release's checksum file to verify the download.

**License of this copy** · [MITNC-1.1](LICENSE). For this license use the explicitly marked files in [the release](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.4). The original tag and previously issued downloads retain their original terms.
