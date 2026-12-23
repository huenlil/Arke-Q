# Security

Please don't report security problems in public issues.

Report them privately through GitHub instead: on the
[Security tab](https://github.com/huenlil/Arke-Q/security) choose **Report a vulnerability**.
Include the Arke-Q version (Settings › About), your Windows version and the steps to reproduce.

Only the latest release is supported.

## Official downloads

Arke-Q is published only on [GitHub Releases](https://github.com/huenlil/Arke-Q/releases).
Other sites and repositories that offer Arke-Q aren't run by the maintainer, and their
packages don't match the official releases. Check a download against the SHA-256 on its
release page, and don't run a copy that asks for administrator rights the first time it
starts: official Arke-Q never does. If you find a site like this, please report it on the
[Security tab](https://github.com/huenlil/Arke-Q/security).

Arke-Q is an unofficial fork of [Arke](https://github.com/Koimsurai/Arke) by Koimsurai.
Security problems in Arke-Q should be reported here, not upstream.

## What Arke-Q does that matters for security

- It sends no telemetry.
- It changes the system only for what you turn on or install, and
  [What Arke-Q changes on your system](docs/system-changes.md) lists all of it.
- It contacts GitHub to check for updates against huenlil/Arke-Q releases only.
  Releases are currently unsigned, so updates are downloaded manually from the release page.
- Passwords for SFTP and WebDAV locations are stored in Windows Credential Manager, and only
  when you tick "Remember".
- Releases come with a SHA-256 checksum. The builds aren't code-signed yet.
