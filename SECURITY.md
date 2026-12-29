# Security

## Report a vulnerability

Report it privately: [Security > Report a vulnerability](https://github.com/SimplementJohn/LUCID-TEXT/security/advisories/new).

Do not open a public issue or pull request for it before a fix is released.

| Include | Example |
|---|---|
| Version and system | `0.1.0 on Windows 11 25H2` |
| What an attacker can do | Run a command, reach the network, read or change another file |
| Who can trigger it | Somebody who sends a crafted file, or someone on the network |
| Steps or proof | `file:line`, a crafted file |

Leave out your own texts, names, addresses and file paths.

## Supported versions

Only the latest release gets security fixes.

## What to expect

- A file is read, never run. The Markdown preview runs no script and loads nothing from the web: a remote picture is not shown. A drive that you mapped to a server counts as local. The same holds for SVG and draw.io files. A PDF is drawn by a library in safe Rust that knows no scripts, forms or links.
- A link opens only when you click it, in your browser, and only `http` and `https` addresses go there.
- Texts that are not saved are kept in the folder of the settings so that they come back, **not encrypted**. Any program that runs under your account can read them there. "Do not keep tabs" in the bar of the tabs erases them. With automatic saving, texts without a place are files in the folder `drafts` there, also not encrypted: to leave nothing, turn the disk off and empty that folder. Windows itself may still list files you chose in its Open and Save dialogs.
- One program holds every tab: a second start gives it the names of its files. Only programs of the same user can do that.

## Updates

LUCID-TEXT installs a new version only when its Ed25519 signature is valid for that version, that architecture and those exact bytes. The key is its own, in a GitHub environment that only version tags can use, and the public key is in the source.

The `.deb` belongs to the system: LUCID-TEXT reports new versions there and installs none. A build made from source updates itself only once you installed it from the Help menu, and on Linux only as an AppImage.

## Verify a download

Every release file is built by `.github/workflows/build.yml` from the tagged commit. The release job signs a build provenance attestation for each file and lists all files in `SHA256SUMS`. The `.exe` files have no Authenticode signature, so Windows SmartScreen may warn.

Check that a file came from this repository's workflow, unchanged:

```sh
gh attestation verify lucid-text-<version>-windows-x64.exe --repo SimplementJohn/LUCID-TEXT
```

Or compare its checksum with the line in `SHA256SUMS`:

```powershell
Get-FileHash lucid-text-<version>-windows-x64.exe
```
