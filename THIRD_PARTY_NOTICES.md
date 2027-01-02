# License scope and third-party material

VioletStrelitzia distributes its own contributions to this project under the [MIT + No Capture License, MITNC-1.1](LICENSE). The text follows the [MITNC-1.1 at the upstream release commit](https://github.com/the-shop/mitnc/blob/8dea197056e82416279401cd7223d6ff8ad0f198/LICENSE) with the project's copyright line. The identifier is `LicenseRef-MITNC-1.1`.

Third-party material keeps its original terms, including any code shown as context in patches. The project license does not override or replace those terms.

- [Cargo.lock](Cargo.lock) identifies the Rust packages. The platform archives carry dependency details and applicable notices in `ThirdPartyNotices.txt`. Source distributions and local patches are also identified by the build scripts in [tools](tools/).
- [GPUI](tools/gray-image.patch) and its [WGPU](tools/gray-wgpu.patch) and [D3D11](tools/windows/gray-d3d.patch) renderer patches target the 0.3.0 sources pinned in the lockfile. The builds apply these patches to private copies and retain the packages' original notices.
- [Linux shaping changes](tools/shaping.patch) adapt cosmic-text 0.19.0 and usvg 0.49.0 to versions already present in the workspace. The [font profile](tools/font_profile.py) records each substitution.
- [In-memory JPEG adapters](tools/jpeg.patch) modify private build copies of image 0.25.10, resvg 0.49.0, tiff 0.11.3 and zune-jpeg 0.5.17. [Queued uploads](tools/upload.patch) adapt GPUI and its WGPU backend 0.3.0. The corresponding upstream notices remain applicable.
- [Noto Sans CJK SC subsets](assets/fonts/OFL.txt) ship under the SIL Open Font License. System fonts used when rendering screenshots are not distributed with the project.
- Credits for imported icon designs and additional dependencies can be found in [the supplementary notices](tools/windows/extra-licenses.txt). Earlier releases use the Lucide icon font. The interface symbols in 0.2.4 are drawn for Strelitzia.
- The application includes [entity and Unicode tables](crates/violet-markdown-native/tables/README.md) for rendering, case folding and grapheme boundaries. The Unicode notice also covers the derived official test data.
- Test inputs adapted from unicase 2.10.0 and unicode-segmentation 1.14.0 retain the [unicase MIT notice](crates/violet-markdown-native/tests/data/unicase-LICENSE.txt) and [unicode-segmentation MIT notice](crates/violet-core/tests/data/segmentation-LICENSE.txt).
- [Formula surface code](crates/violet-document/src/math/raster.rs) and its submodules adapt the drawing conventions, lines, rectangles and test fixtures of [ratex-render 0.1.16](https://docs.rs/crate/ratex-render/0.1.16/source/src/renderer.rs). Copyright (c) erweixin. The full MIT notice is in the [supplementary notices](tools/windows/extra-licenses.txt). The source crate checksum is recorded in [Cargo.lock](Cargo.lock). Tests also run that locked renderer independently.
- Third-party product names identify file formats and interoperability. A fork should clearly distinguish itself from the project.

When redistributing a package, include the project license and all accompanying notices.
