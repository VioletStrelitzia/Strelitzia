# Public distributions

The project started as **Violet**. The name became **Strelitzia** in 0.2.1. The executable, application ID, settings and draft locations keep the original name.

## Choosing a build

The current downloads are **0.2.7 r2**. The app still reports 0.2.7. Check the `-r2-` filename or the bundled README to identify the rebuild. The original assets and tag remain available for verification. GitHub’s automatic source archives follow the original tag. Use the [r2 source archive](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-source.tar.gz) for the updated artwork and packaging tools.

| You want to… | Start here |
| --- | --- |
| Install Strelitzia | [Download 0.2.7](https://github.com/VioletStrelitzia/Strelitzia#download) for Linux or Windows. The Windows installer and portable ZIP contain the same executable for each edition. |
| Add SSH or agent trajectories to Lite | Use the native module from the same build and platform. Open the module panel with `Ctrl+Shift+M` and choose the file. Full includes both. |
| Run a local program | Enable its language in the module panel. Install the interpreter or compiler separately. Both editions carry the runner definitions. |
| Try the new reading and data tools | Choose **Open an example** or download an [EPUB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Golden-angle-en.epub), [PDF](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Spiral-study.pdf) or [workbook](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Angles.xlsx). |
| Build from source | [Build the r2 sources](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-source.tar.gz). Pair Lite with the native modules from the same build. |

## Which license applies?

New copies on `main` use [MIT + No Capture, MITNC-1.1](LICENSE) for the project's own contributions. The [original tags](https://github.com/VioletStrelitzia/Strelitzia/tags) and original packages remain available under their original terms. GitHub’s automatic “Source code” links follow each tag and so contain the historical version of the license.

The 0.2.5 through 0.2.7 source and release packages use MITNC-1.1 with ordinary versioned names. The separately packaged `-runners.zip` carries the same pinned language modules as both editions. No interpreters or compilers are distributed.

For the 0.1.0 through 0.2.4 reissues, select downloads with `-MITNC-1.1-` in the file name, including the separately attached `-MITNC-1.1-source.tar.gz`. The application executable and optional module bytes match the original public downloads for the same platform and edition. License and explanatory files change, so archive and installer checksums change. Keep the notices and use the checksum file with the matching label.

[0.2.7 downloads](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.7) · [SHA-256](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-SHA256SUMS.txt) · [License](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-LICENSE.txt) · [Release manifest](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-manifest.json) · [Verification record](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-verification.json)

## Download verification

For the original 0.2.5 through 0.2.7 files, download the consolidated `Strelitzia-<version>-SHA256SUMS.txt` to the same directory as the packages you want to check. For r2, use the r2 checksum list in the example below. For an earlier reissue, choose its `-MITNC-1.1-SHA256SUMS.txt`. On Linux, run the following in your download directory.

```sh
sha256sum --check --ignore-missing Strelitzia-0.2.7-r2-SHA256SUMS.txt
```

On Windows, run `Get-FileHash .\Strelitzia-0.2.7-r2-windows-x64-setup.exe -Algorithm SHA256` in PowerShell and compare the result with the matching line in the checksum list. Use the exact filename of your download.

For 0.2.5 and later, `-manifest.json` lists source and distribution files, and `-verification.json` identifies the tested executables. Earlier releases use `-release.json`.

## What a tag contains

The tags from 0.1.0 through 0.2.4 were imported in release order. They record recovered versions and reviewed public files. Every historical tag has its own [source note](SOURCE.md). GitHub's source archives reflect those tags.

| Version | Origins |
|---|---|
| 0.1.0 | Recovered application, tools and lockfile from the development backup. Shared assets were checked against the historical programs. |
| 0.1.1 | Recovered the workspace, application and lockfile using pre-change copies and the adjacent 0.1.2 snapshot. |
| 0.1.2 | Verified the archived source inventory of 313 files. |
| 0.2.0–0.2.4 | Verified the individual source inventories of 452, 495, 515, 521 and 536 files, respectively. |
| 0.2.5 | The release tag adds bilingual screenshots, examples, updated download links and brand kit packaging to the [tested application source](https://github.com/VioletStrelitzia/Strelitzia/commit/b6c160a2a23e74ccd9b99f965260a16060d7ea8e). |
| 0.2.6 | [The tested build](https://github.com/VioletStrelitzia/Strelitzia/commit/4240f6dd03669513b0905da2919c21525d72a158) includes the reading, data and runner updates. The tag also contains eight new screenshots and updated distribution guides. |
| 0.2.7 | [Application source](https://github.com/VioletStrelitzia/Strelitzia/commit/39b1a47f1b19f918fe69421adde067ff655f687a) for continuous PDF reading. The tag adds screenshots, packaging notes and bilingual guides. |
| 0.2.7 r2 | [Rebuild inputs](https://github.com/VioletStrelitzia/Strelitzia/commit/055cd5857c61909694daa7737461a86c02ff8b8c) for K1-A, B3+ and the paper crane. Published under the original release, without moving its tag. |

The 0.1.0 and 0.1.1 source trees are archival reconstructions. They compile, but byte-for-byte equivalence to the original sources has not been established. In the public history we excluded local-only illustrations, added licensing and distribution notes, and updated the packaging templates. The 0.2.4 public tree also adds the bilingual landing page and the Spiral example.

## Programs and evidence

Windows `Violet.exe` files and Linux 0.2.x application binaries retain their original bytes. Windows installers and portable archives include the project license. The Linux 0.1.x executables were rebuilt with local build paths remapped. Measurements for those three versions refer to the original executables, identified separately in the release records. Keep the performance report's hash when quoting results.

Only versions with measurements have performance sections. Reports separate application callbacks from visible content, local cache conditions from cold program copies, and Wine from native Linux. An input timing or a filtered trace sample is not a measure of the entire application.

The earlier verification and reproduction tools, measurement paths and package digests in development reports describe the original local distribution. Use the public release checksum list for downloads. Original machine-local caches, confidential test inputs, private build paths and debugging sidecars are not distributed.
