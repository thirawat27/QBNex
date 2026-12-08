# Contributing a package

1. Make the package (`qbit new <name>`), publish a release whose assets are
   `<name>-<version>-<os>-<arch>.zip` (or one `<name>-<version>-any.zip` for a
   package without native libraries). The tag is the version, with or without a
   leading `v`, and it equals `version` in `package.toml`.
2. Fork this repository and add `sources/<name>.txt`:

   ```text
   # optional comment lines
   you/your-repository
   ```

3. Run the bot's check on your computer before you open the pull request:

   ```text
   qbit registry check sources/<name>.txt --report report.md
   ```

   Exit code 0 means it passes, 1 lists what to fix (also in `report.md`).
   Set `GITHUB_TOKEN` if GitHub limits the number of requests.

4. Open the pull request. Only `sources/<name>.txt` is written by hand. The
   bot writes `index/` and `packages.txt` after the merge.

## What the bot checks

- Every release asset of the package downloads, and its SHA-256 matches the
  digest GitHub reports.
- The zip unpacks safely: no absolute paths, no `..`, no links.
- `package.toml`: the name is the file's name in `sources/`, the version is the
  tag's, the `abi` is one QBNex supports, the `qbnex` range parses, and every
  file that `[modules]` and the zip's platform in `[libs]` name is there.
- Every dependency is in the registry (or added by the same pull request).
- The package installs with `qbit` on Windows, Linux and macOS, and a program
  that imports its first module compiles and starts.

## Taking a version back

Set `"yanked": true` on the version in `index/<name>.json` in a pull request.
Nothing else in `index/` may be changed by hand.

## Maintainers

- `qbit registry verify . [--deep]` checks the whole registry (`--deep`
  downloads every file again and compares its SHA-256).
- `qbit registry refresh . [--name <name>]` is what the bot runs every few
  hours: it prints the commit message, writes nothing but `index/` and
  `packages.txt`, and exits with 3 when a release file was refused or changed
  after it was indexed.
- A harmful package: yank every version in one pull request that says why.
  New installs no longer pick them; the entries stay, as the index only grows.
