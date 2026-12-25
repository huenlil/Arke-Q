# Release flow: GitHub Releases as the update server, Minisign 2 (PQC) signing

This is the release and auto-update setup Arke-Q uses, written so another
project can copy it. Everything below is implemented in this repository;
file names in parentheses are where Arke-Q does it.

The short version: **there is no update server**. GitHub Releases is the
update server. A `v*` tag triggers a workflow that tests, builds, signs and
publishes; the app polls the GitHub Releases API, downloads the new binary
plus its signature, verifies the signature against a public key built into
the app, swaps the binary and restarts.

## Prerequisites

- A **public** GitHub repository. The app reads releases unauthenticated
  (API + asset downloads), so a private repo would need a token in every
  installed copy — don't.
- One signing key pair **per project**. Never share a key between projects:
  a leaked key then compromises only one project's update channel, and key
  rotation stays a per-project decision.
- Minisign 2 for key generation (any current `minisign` install). Signing
  itself happens in CI; nobody signs by hand.

## Signing keys (Minisign 2, SLH-DSA)

Releases are signed with Minisign 2's post-quantum algorithm,
SLH-DSA-SHA2-128s (FIPS 205). Public keys start with `U0`, signature files
end in `.minisig2`, and a signature file is three lines (untrusted comment,
base64 signature, trusted comment — there is no separate global-signature
line; the signature covers the trusted comment).

Generate the pair once, locally:

```bash
minisign -G -W -s <project>-minisign.key -p <project>-minisign.pub
```

- `-W` writes the secret key **unencrypted**: CI cannot type a password.
  The secret key's protection is the Actions secret store plus your backup.
- Do **not** add `-E`. That makes a classic Ed25519 key (`RW…` public key,
  `.minisig` files), which a Minisign 2 verifier setup like this one does
  not accept.
- Back the secret key file up somewhere safe (password manager, offline
  copy). Never commit it, never paste it into chat or issues. Losing it
  means no more signed releases until every installed copy has been
  hand-updated to a build trusting a new key (see Rotation).

Then split the pair:

- **Public key → into the app source**, as a constant the verifier checks
  against (`KEYS` in `crates/app/src/update_sig.rs`). It is public; commit
  it. Keep it a list even with one key, so rotation can ship old + new
  together for a few releases.
- **Secret key → GitHub Actions secret** named `MINISIGN_SECRET_KEY`
  (Settings → Secrets and variables → Actions), value = the whole secret
  key file contents (or just its key line). Only the publish job receives
  it.

Verify the pair matches before the first tagged release — Arke-Q has a
check that signs a probe in memory and verifies it against the built-in
public keys (`cargo xtask sign-check`, reading the same
`MINISIGN_SECRET_KEY` environment variable CI will use). Publishing runs
the same check first and **stops** if the secret does not match a built-in
public key: a release signed by a key no installed copy trusts is worse
than no release.

## Publishing: tag → workflow → release

Pushing a `v<version>` tag runs the release workflow
(`.github/workflows/release.yml`). In Arke-Q the jobs are:

1. **test** — the full test suite, and a check that the tag matches the
   version in the source. A mismatch fails before anything is built.
2. **build** — the release binary (Windows x64 portable exe here), packaged
   under a versioned name (`Arke-Q-<version>.exe`) with a `.sha256` beside
   it. A stable release also gets the same binary under a fixed name
   (`Arke-Q.exe`) so `releases/latest/download/…` links keep working.
3. **publish** — signs and uploads. This is the only job that sees
   `MINISIGN_SECRET_KEY`. The release is created as a **draft** and only
   un-drafted once every asset is up, so a failed run leaves nothing
   half-published; re-running uploads only what is missing, replaces assets whose bytes
   changed (e.g. the tag was force-moved to a newer build of the same version), and
   deletes known stale assets from earlier schemes. Publish needs
   both test and build green — one failure, no release.

Assets of a signed stable release:

| Asset | Why |
|---|---|
| `Arke-Q-<version>.exe` | what the updater downloads |
| `Arke-Q-<version>.exe.sha256` | download-integrity check |
| `Arke-Q-<version>.exe.minisig2` | signature the updater verifies |
| `Arke-Q.exe` (+ `.sha256`, `.minisig2`) | fixed-name copy for `latest/download` links |
| `Arke-Q-<version>-notes.md` (+ `.minisig2`) | the update notes the app shows, signed like the binary |
| `THIRD_PARTY_LICENSES.md` | bundled-license compliance |

### What gets signed, and how

Every file the app downloads is signed, including the notes file. The
signature's **trusted comment binds the file name and the version**:

```
file:Arke-Q-1.0.1.exe version:1.0.1
```

The app checks both fields against what it asked for, so a genuine but
older release (or another genuine file) cannot be passed off as the new
version. The `.sha256` alone cannot do this job — whoever can replace the
file can replace the hash; the signature holds wherever the file came
from.

In Rust this is two crates by the Minisign author: `minisign` (signing, in
the publish tooling — `tools/xtask`) and `minisign-verify` (verification,
in the app). Both understand SLH-DSA and Ed25519; the key decides which.
Signatures produced this way verify with the official `minisign` tool and
vice versa (`minisign -Vm <file> -P <U0… public key>`).

## The app side: check, download, verify, swap, restart

(`crates/app/src/update.rs`, `update_sig.rs`)

1. **Check**: `GET https://api.github.com/repos/<owner>/<repo>/releases`,
   compare versions with SemVer (stable channel sees stable only). The
   unauthenticated API allows 60 requests/hour per address; on 403/429 the
   app falls back to the `releases.atom` feed. Notes shown about an update
   come from the signed notes asset, never from the release page text —
   without a valid signature, no notes are shown.
2. **Download**: the versioned binary into a per-user updates folder,
   resumable (`.part` file), then check its SHA-256.
3. **Verify**: fetch `<binary URL>.minisig2` and verify it against the
   built-in public keys, including the trusted comment's `file:` /
   `version:` fields. Verification happens again right before install, on
   the exact bytes that will run. Any failure — missing signature, wrong
   key, wrong file/version — refuses the update.
4. **Swap**: on Windows a running exe can be renamed, so the current
   binary becomes `<name>.old` and the new one takes its place. If the new
   binary cannot start, the old one is put back (rollback); `.old` is
   deleted on the next successful start.
5. **Restart**: launch the new binary with a flag carrying the old process
   id (`--after-update <pid>`) so it waits for the old process to exit
   before taking over, then exit. With automatic updates on, the download
   happens in the background and the swap waits for the next restart, so
   the user is never interrupted mid-work.

## Unsigned degradation

Signing must not block a release. If `MINISIGN_SECRET_KEY` is unset,
publishing still succeeds: no `.minisig2` files, a warning in the workflow
log, and an "Unsigned release" notice on the release page. The `.sha256`
files are still published. The consequence is on the app side: the updater
only installs signed updates, so users of an unsigned release update by
downloading the new version themselves, and no update notes are shown.

The one case that **does** stop a release is a secret that is set but
unreadable, or whose public half is not built into the app — that is a
misconfiguration, not a choice, and publishing anyway would ship a release
no installed copy can update to.

## Key backup and rotation

- The secret key exists in exactly two places: the Actions secret and your
  backup. The Actions secret cannot be read back out of GitHub, so the
  backup is the only recovery path.
- **Planned rotation**: generate a new pair, ship a release whose built-in
  key list contains old + new, switch the Actions secret to the new secret
  key, and drop the old public key a few releases later. Installed copies
  keep updating throughout.
- **Lost or leaked key**: there is no revocation in Minisign. Ship a
  release trusting only the new key and tell users to install it by hand;
  copies on the old key cannot verify anything signed with the new one.
  This is also the bootstrap path: the first release containing a new
  public key always has to be installed manually, because copies already
  installed do not know that key yet.

## Checklist for a new project

1. Public repo; release workflow on `v*` tags (test → build → publish,
   draft until complete).
2. `minisign -G -W` (no `-E`); back up the secret key.
3. Public key (`U0…`) into the app source as a list; secret key into the
   `MINISIGN_SECRET_KEY` Actions secret, visible only to the publish job.
4. Publish signs every downloadable file as `<file>.minisig2` with trusted
   comment `file:<asset> version:<version>`, after checking the secret
   matches a built-in public key; unset secret → unsigned release with a
   notice, never a failed release.
5. App checks the Releases API (atom feed fallback), downloads resumably,
   verifies SHA-256 **and** signature (file + version binding) before
   install, swaps with rollback, restarts via the new binary.
6. First signed release is installed by hand; automatic updates work from
   the next one on.
