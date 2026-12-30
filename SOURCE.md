# Strelitzia · Source record

## 0.2.5

Development continues from [the bilingual 0.2.4 tree](https://github.com/VioletStrelitzia/Strelitzia/commit/6bcf54fb5196e729d4b09e3cd1be84277b5af940). The [language modules](crates/violet-modules/runners/) are small, platform-independent data files. Runtime and compiler binaries are supplied by the user. Book reading and local annotations are part of the application in both editions.

`tools/source-snapshot.py` records source files and packages in the versioned manifest. It also exports the language modules with their license. `tools/verify-release.py` checks the four desktop builds against those bytes and verifies the packaged EPUB example. These packages use [MITNC-1.1](LICENSE) for the project's own work.

The [verification record](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-verification.json) refers to the [commit used for compilation](https://github.com/VioletStrelitzia/Strelitzia/commit/b6c160a2a23e74ccd9b99f965260a16060d7ea8e). The public tag adds the landing pages, English examples and screenshots, release guides and the brand kit export list. The [release manifest](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-manifest.json) identifies that tag's source tree. The application code, language recipes and pinned dependencies are identical.

## 0.2.4 public import

The input archive was verified against its inventory of 536 files. Input archive SHA-256 `c7c542d70e80bb0898735fb05ee0a82bc0bff087dbf6651ed2c8f1cda6f82546`. This identifies the original archive used to prepare the public tree. It differs from the checksum of a public source download.

The Linux and Windows application executables and offline module files retain their original bytes. Packaging adds the project license.

This public import omits local-only illustrations and adjusts related links. License notices and packaging instructions were added without changing editor behavior. The [release](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.4) provides platform downloads and hashes. Older development reports may refer to internal package checksums. Use the public release's checksum file to verify the download.

**License of this copy** · [MITNC-1.1](LICENSE). For this license use the explicitly marked files in [the release](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.4). The original tag and previously issued downloads retain their original terms.
