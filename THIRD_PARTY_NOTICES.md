# License scope and third-party material

VioletStrelitzia distributes its own contributions to this project under the [MIT + No Capture License, MITNC-1.1](LICENSE). The text follows the [MITNC-1.1 at the upstream release commit](https://github.com/the-shop/mitnc/blob/8dea197056e82416279401cd7223d6ff8ad0f198/LICENSE) with the project's copyright line. The identifier is `LicenseRef-MITNC-1.1`.

Third-party material keeps its original terms, including any code shown as context in patches. The project license does not override or replace those terms.

- [Cargo.lock](Cargo.lock) identifies the Rust packages. The platform archives carry dependency details and applicable notices in `ThirdPartyNotices.txt`. Source distributions and local patches are also identified by the build scripts in [tools](tools/).
- [Noto Sans CJK SC subsets](assets/fonts/OFL.txt) ship under the SIL Open Font License. System fonts used when rendering screenshots are not distributed with the project.
- Credits for imported icon designs and additional dependencies can be found in [the supplementary notices](tools/windows/extra-licenses.txt). Earlier releases use the Lucide icon font. The interface symbols in 0.2.4 are drawn for Strelitzia.
- The application includes [entity and Unicode tables](crates/violet-markdown-native/tables/README.md) for rendering, case folding and grapheme boundaries. The Unicode notice also covers the derived official test data.
- Test inputs adapted from unicase 2.10.0 and unicode-segmentation 1.14.0 retain the [unicase MIT notice](crates/violet-markdown-native/tests/data/unicase-LICENSE.txt) and [unicode-segmentation MIT notice](crates/violet-core/tests/data/segmentation-LICENSE.txt).
- Third-party product names identify file formats and interoperability. A fork should clearly distinguish itself from the project.

When redistributing a package, include the project license and all accompanying notices.
