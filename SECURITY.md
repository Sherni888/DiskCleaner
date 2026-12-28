# Security Policy

## Supported Versions

| Version | Supported |
| ------- | --------- |
| 1.0.x   | Yes       |

## Safety Guarantees

DiskCleaner is built around fail-closed filesystem rules to prevent accidental data loss or privilege escalation:

- **Protected locations**: `Documents`, `Desktop`, `Downloads`, `Pictures`, `Videos`, `Music`, `Saved Games`, `Program Files`, `Windows\Installer`, `Windows Defender\Quarantine`, discovered Steam libraries/game folders, `.ssh`, `.gnupg`, `.aws`, and `.kube` are never cleaned automatically and cannot be added as custom cleanup folders.
- **No registry or Program Files wiping**: DiskCleaner never modifies the Windows registry and only launches official vendor uninstallers (`msiexec.exe /x` for `.msi` packages).
- **Reparse points & cloud placeholders**: Symbolic links, NTFS junctions, offline files, and OneDrive cloud placeholders are skipped fail-closed (`FILE_ATTRIBUTE_REPARSE_POINT`, `OFFLINE`, `RECALL_ON_OPEN`, `RECALL_ON_DATA_ACCESS`).
- **Path validation**: Rejects `..`, `.`, UNC/network paths, NTFS Alternate Data Streams (`:`), and non-fixed drives.
- **Privilege separation**: HKCU (per-user) uninstallers are blocked while DiskCleaner is running elevated as Administrator. Dangerous launchers (`cmd`, `powershell`, `pwsh`, `mshta`, `rundll32`, `regsvr32`, `certutil`, etc.) and destructive flags are blocked.
- **Recycle Bin safety**: Large folders removed from the disk analyzer and app leftover caches are moved to the Windows Recycle Bin instead of permanently unlinked.
- **Locked-down WebView**: Strict Content Security Policy (`default-src 'self'; connect-src ipc: http://ipc.localhost; img-src 'self' data:; font-src 'self'`) and minimal Tauri capabilities.

## Reporting a Vulnerability

If you discover a safety bypass (e.g., a path that should be protected but can be deleted) or security vulnerability, please **do not open a public issue**. Report it privately via **GitHub Security Advisories** (`Security → Report a vulnerability`) with:

1. DiskCleaner version and Windows version.
2. Exact steps or path pattern to reproduce (use dummy paths if sensitive).
3. Whether DiskCleaner was running elevated.
