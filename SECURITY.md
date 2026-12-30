# Security

Do not post passwords, private keys, session cookies, unredacted agent histories, recovery files or private repository contents in issues.

For a sensitive finding, use **Report a vulnerability** in the repository's Security tab if available. If it is unavailable, open an issue requesting a private contact channel without disclosing technical details or affected data. Include the version, platform and reproduction with synthetic data in the private report.

- Download builds and matching offline modules from the [project releases](https://github.com/VioletStrelitzia/Strelitzia/releases). Verify the downloaded file against the version's checksum list. Checksums check file integrity. Windows packages are unsigned.
- Run only trusted code and toolchains. A manually confirmed program runs with your user permissions. Language modules are pinned data files. Opening a file never runs it.
- Book annotations can contain clear-text excerpts and comments. Keep the local `reading-v1` directory private.
- Treat native modules as code running with your account's permissions. Only use the modules matching your exact version and platform.
- Verify unexpected SSH host key changes independently. Use copies when inspecting logs or agent sessions. Local recovery drafts may contain clear text.
- Prefer the latest version for everyday work. Historical releases are provided for reference.
