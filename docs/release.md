# Binary releases

The shared catalog builds native Linux AMD64 and ARM64 archives. The source
package is versioned by Cargo; the prepared candidate uses the planned release
version for `--version`. Exact tested archive hashes are bound to an annotated
release tag. A tag run never recompiles its candidates.

## GitHub Actions

The three active workflows live in `.github/workflows/`. `main.yml` qualifies
branch pushes, `release.yml` prepares and publishes binary releases, and
`maintenance.yml` checks dependencies, links and published archives.

Install the shared GitHub App on this repository and configure
`BOT_APP_ID` (variable) and `BOT_APP_PRIVATE_KEY` (secret). Its installation
needs contents write for the atomic metadata/tag push, and the repository and
pull request permissions required by Renovate. Allow the preparation push on
`main` and the release tag; ensure both native runner labels are available.

## Prepare the first stable release

1. Push `main` and verify both native candidates pass.
2. Dispatch **release** on `main` without inputs. With no earlier stable tag, git-cliff uses
   `[bump].initial_tag` from `cliff.toml`. This prepares
   `1.0.0` and pushes the metadata commit and annotated tag with the App token.
3. Follow the separate **release** run on the tag. It retrieves both bound
   archives, rechecks them, and publishes them with `SHA256SUMS` and
   `release-evidence.json`. Download the assets and use `sha256sum -c SHA256SUMS`.

Use the same dispatch for subsequent releases. Weekly maintenance checks links,
updates dependencies and inventories the verified public archives. Syft/Grype
results are advisory; missing or changed qualification bytes are blocking.

This repository uses Git SHA-256. Checkout must support that object format.
The catalog runs git-cliff against a temporary history copy for notes and version
calculation; the tag, receipts and published evidence use the original Git IDs.
