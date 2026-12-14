# Security

## Report a vulnerability privately

[Open a private security report](https://github.com/cantwalkwontrun/420p-label-studio/security/advisories/new) for suspected vulnerabilities in 420P Label Studio, the SDK bridge, the updater or a release package. Please keep the details out of public issues and pull requests.

Include the Studio version, Windows version, affected feature, what you observed and the potential impact. If possible, include steps that reproduce the issue with a synthetic label. For an update problem, include the release tag, archive name and SHA-256 digest.

Remove personal data from examples and screenshots. Omit real addresses, contact lists, printer serial numbers, credentials and local paths that identify a user. If you suspect a compromised download, leave the file unopened.

For ordinary printing or layout problems, use the [issue tracker](https://github.com/cantwalkwontrun/420p-label-studio/issues).

## Check a Windows download

Use the in-app updater or download the Windows x64 ZIP and `SHA256SUMS.txt` from the [same official release](https://github.com/cantwalkwontrun/420p-label-studio/releases/latest). The optional driver is a separate download.

In PowerShell, open the download folder and run

```powershell
Get-FileHash -Algorithm SHA256 -Path .\420p-label-studio-v*-windows-x64.zip
Get-Content -LiteralPath .\SHA256SUMS.txt
```

Compare the hash for the exact ZIP filename with the matching entry in the checksum file. If they differ, do not install the download. Report the mismatch privately. A matching hash confirms the file matches the published checksum. It cannot independently verify the publisher's identity.
