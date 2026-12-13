# Publishing the extension

For maintainers. The extension goes to two stores:

- **Visual Studio Marketplace**: VS Code itself.
- **Open VSX**: VSCodium, Cursor, Windsurf, Gitpod, Theia and other VS Code builds.

The commands below are for PowerShell. Run them from `packaging/vscode`.

## Building the extension

```
npm install
npm test                 # compiles the TypeScript, tests the grammar and helpers
npx vsce package         # writes qbnex-<version>.vsix (finds qb-lsp as in the README's Requirements)
```

To ship the server inside the package (one package per platform):

```
cargo build --release -p qb-lsp -p qb-dap   # from the repository root
npm run bundle-server -- --target win32-x64 # copies them to server/ (release builds only)
npx vsce package --target win32-x64          # or linux-x64, darwin-arm64, ...
```

Install a package with `code --install-extension qbnex-<version>.vsix`.

`syntaxes/qbasic.tmLanguage.json` is generated: after the keyword tables in
`crates/compiler/syntax` change, run `npm run grammar`.

## Automatic: push a tag

`.github/workflows/extension-publish.yml` publishes when a tag `extension-v<version>`
is pushed. It runs `npm ci`, the audits and the tests, checks that the tag matches
`version` in `package.json` and that `CHANGELOG.md` has a `## <version>` section,
packages the `.vsix` once and publishes that file to both stores.

One-time setup on GitHub (after the store setup below):

1. *Settings > Secrets and variables > Actions > New repository secret*:
   `VSCE_PAT` (the Azure DevOps token) and `OVSX_PAT` (the Open VSX token).
2. Optional: *Settings > Environments > extension-stores* (made by the first run),
   add yourself under *Required reviewers* to approve each publish by hand.

Each release: write the changes under `## Unreleased` at the top of `CHANGELOG.md`,
commit, then double-click `scripts\release.bat` on Windows or `scripts/release.command`
on macOS, or run `sh scripts/release.sh` on Linux (Linux and macOS need PowerShell 7,
`pwsh`; the script says how to install it when it is missing). The script is in the
repository root's `scripts` folder, not in `packaging/vscode`. From a terminal in the
repository root:

```powershell
scripts\release.bat
```

It asks for the new extension version (and the QBNex version, if the compiler is
released too; Enter skips one), sets it in `package.json` and `package-lock.json`,
renames `## Unreleased` to the version, commits, tags `extension-v<version>` and pushes
main and the tag. `scripts\release.bat -DryRun` shows what it would do without
changing anything.
The extension's version needs no suffix: the stores take only `MAJOR.MINOR.PATCH`.

By hand, the same is:

```powershell
# set "version" in package.json and package-lock.json, add "## <version>" to CHANGELOG.md, commit
git push origin main
git tag extension-v1.0.0
git push origin extension-v1.0.0
```

The run and its `.vsix` (artifact `vsix`) are under *Actions > Publish VS Code
extension*. *Run workflow* there without "Publish" builds and packages only, as a test.
A failed publish can be re-run: a version that is already in a store is skipped.

Do not use a tag that starts with `v`: those make a compiler release (`release.yml`).

## Before every release (by hand)

1. Set `version` in `package.json` and add its section to `CHANGELOG.md`. Neither
   store accepts a version that has already been published.
2. Commit and **push to `main`**. The README images are full links to
   `https://github.com/thirawat27/QBNex/raw/HEAD/packaging/vscode/images/screenshots/`
   (vsce would rewrite relative links without the `packaging/vscode` folder), so the
   store pages show them only after the push. A new screenshot goes in
   `images/screenshots/` with a link of the same form.
3. Build, test and package:

   ```powershell
   npm ci
   npm test
   npx @vscode/vsce package
   ```

   This writes `qbnex-<version>.vsix`. Install it with
   `code --install-extension qbnex-<version>.vsix`, open a `.bas` file and check that
   the language server starts (Output > QBNex Language Server).

Publish this one `.vsix` file to both stores, so both get exactly the same package.

## One-time setup

### Visual Studio Marketplace

1. Sign in to <https://dev.azure.com> with a Microsoft account and create an organization
   if you have none.
2. Create a personal access token: *User settings > Personal access tokens > New Token*,
   Organization **All accessible organizations**, Scopes *Custom defined* >
   **Marketplace > Manage**. Copy it.
3. Use the publisher **`thirawat27`** at <https://marketplace.visualstudio.com/manage>.
   That ID is the `publisher` field of `package.json`.
4. Save the token for vsce:

   ```powershell
   npx @vscode/vsce login thirawat27
   ```

### Open VSX

1. Sign in to <https://open-vsx.org> with GitHub.
2. In your profile, connect an Eclipse account and sign the **Eclipse Foundation
   Open VSX Publisher Agreement** (publishing is refused without it).
3. Create an access token at <https://open-vsx.org/user-settings/tokens>. Copy it.
4. Publish into the existing namespace **`thirawat27`**, the same as the publisher.
   It is already verified. Do not create a `qbnex` namespace.

## Publish

```powershell
npx @vscode/vsce publish --packagePath qbnex-1.0.0.vsix
```

```powershell
$env:OVSX_PAT = '<your Open VSX token>'
npx ovsx publish qbnex-1.0.0.vsix
```

Instead of `vsce login` you can set `$env:VSCE_PAT = '<your Azure DevOps token>'`.
To check a token before publishing: `npx @vscode/vsce verify-pat thirawat27` and
`npx ovsx verify-pat thirawat27`.

The Marketplace page shows up a few minutes after the upload (it is scanned first).
Open VSX shows it at once.

## Packages with the language server inside (optional)

The plain package uses `qb-lsp` and `qb-dap` from the QBNex installation. To ship
them in the extension, make one package per platform and publish each of them:

```powershell
cargo build --release -p qb-lsp -p qb-dap     # from the repository root
npm run bundle-server -- --target win32-x64
npx @vscode/vsce package --target win32-x64
npx @vscode/vsce publish --packagePath qbnex-win32-x64-1.0.0.vsix
npx ovsx publish qbnex-win32-x64-1.0.0.vsix
```

Each target needs its own binaries (`linux-x64`, `linux-arm64`, `darwin-x64`,
`darwin-arm64`, ...). Remove the `server` folder afterwards, so it does not end up in the
plain package.
