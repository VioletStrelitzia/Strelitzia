# Public distributions

The project started as **Violet**. The name became **Strelitzia** in 0.2.1. The executable, application ID, settings and draft locations keep the original name.

## Choosing a build

| You want to… | Start here |
| --- | --- |
| Install Strelitzia | [Download 0.2.5](https://github.com/VioletStrelitzia/Strelitzia#download) for Linux or Windows. The Windows installer and portable ZIP contain the same executable for each edition. |
| Add SSH or agent trajectories to Lite | Use the native module from the same build and platform. Open the module panel with `Ctrl+Shift+M` and choose the file. Full includes both. |
| Run a local program | Enable its language in the module panel. Install the interpreter or compiler separately. Both editions carry the runner definitions. |
| Try the 0.2.6 preview | [Build `main`](https://github.com/VioletStrelitzia/Strelitzia#build-from-source). Pair any Lite build with its own SSH and trajectory modules. |

## Which license applies?

New copies on `main` use [MIT + No Capture, MITNC-1.1](LICENSE) for the project's own contributions. The [original tags](https://github.com/VioletStrelitzia/Strelitzia/tags) and original packages remain available under their original terms. GitHub’s automatic “Source code” links follow each tag and so contain the historical version of the license.

The 0.2.5 source and release packages use MITNC-1.1 with ordinary versioned names. The separately packaged `-runners.zip` carries the same pinned language modules as both editions. No interpreters or compilers are distributed.

For the 0.1.0 through 0.2.4 reissues, select downloads with `-MITNC-1.1-` in the file name, including the separately attached `-MITNC-1.1-source.tar.gz`. The application executable and optional module bytes match the original public downloads for the same platform and edition. License and explanatory files change, so archive and installer checksums change. Keep the notices and use the checksum file with the matching label.

[0.2.5 downloads](https://github.com/VioletStrelitzia/Strelitzia/releases/tag/v0.2.5) · [SHA-256](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-SHA256SUMS.txt) · [License](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-LICENSE.txt) · [Release manifest](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-manifest.json) · [Verification record](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.5/Strelitzia-0.2.5-verification.json)

## Download verification

Use the consolidated `{project}-{version}-SHA256SUMS.txt` for 0.2.5 or `{project}-{version}-MITNC-1.1-SHA256SUMS.txt` for the reissues. Download it and the files you need to one directory.

```sh
sha256sum --check --ignore-missing Strelitzia-0.2.5-SHA256SUMS.txt
```

On Windows use `Get-FileHash .\Strelitzia-0.2.5-windows-x64-setup.exe -Algorithm SHA256` and compare the result with the matching line. Download the SHA-256 list from the same release. Use the `-manifest.json` for the 0.2.5 source and asset inventory and `-verification.json` for the tested executables. Older releases use `-release.json`.

## What a tag contains

The tags from 0.1.0 through 0.2.4 were imported in release order. They record recovered versions and reviewed public files. Every historical tag has its own [source note](SOURCE.md). GitHub's source archives reflect those tags.

| Version | Origins |
|---|---|
| 0.1.0 | Recovered application, tools and lockfile from the development backup. Shared assets were checked against the historical programs. |
| 0.1.1 | Recovered the workspace, application and lockfile using pre-change copies and the adjacent 0.1.2 snapshot. |
| 0.1.2 | Verified the archived source inventory of 313 files. |
| 0.2.0–0.2.4 | Verified the individual source inventories of 452, 495, 515, 521 and 536 files, respectively. |
| 0.2.5 | The release tag adds bilingual screenshots, examples, updated download links and brand kit packaging to the [tested application source](https://github.com/VioletStrelitzia/Strelitzia/commit/b6c160a2a23e74ccd9b99f965260a16060d7ea8e). |

The 0.1.0 and 0.1.1 source trees are archival reconstructions. They compile, but byte-for-byte equivalence to the original sources has not been established. In the public history we excluded local-only illustrations, added licensing and distribution notes, and updated the packaging templates. The 0.2.4 public tree also adds the bilingual landing page and the Spiral example.

## Programs and evidence

Windows `Violet.exe` files and Linux 0.2.x application binaries retain their original bytes. Windows installers and portable archives include the project license. The Linux 0.1.x executables were rebuilt with local build paths remapped. Measurements for those three versions refer to the original executables, identified separately in the release records. Keep the performance report's hash when quoting results.

Only versions with measurements have performance sections. Reports separate application callbacks from visible content, local cache conditions from cold program copies, and Wine from native Linux. An input timing or a filtered trace sample is not a measure of the entire application.

The earlier verification and reproduction tools, measurement paths and package digests in development reports describe the original local distribution. Use the public release checksum list for downloads. Original machine-local caches, confidential test inputs, private build paths and debugging sidecars are not distributed.
