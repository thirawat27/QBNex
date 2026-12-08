# qbit registry

The package index of [QBNex](https://github.com/thirawat27/QBNex): what
`qbit install <name>` reads. This folder is the content of the repository
`thirawat27/qbit-registry`; it is kept in the QBNex repository until it is
moved there.

There is no server. `qbit` reads the files of this repository over
`raw.githubusercontent.com`, and downloads a package from the GitHub Releases
of the package's own repository, checked against the SHA-256 written here.

```text
sources/<name>.txt    written by package authors: the GitHub repository of the package
index/<name>.json     written by the bot only: every version, its files and their SHA-256
packages.txt          written by the bot only: name, newest version, description
```

## Adding a package

1. Make the package with `qbit new <name>` (or `qbit new <name> --native` for a
   package with a Rust library), push it to GitHub, and push a tag `v0.1.0`.
   The release workflow that `qbit new` wrote builds the package for every
   system and attaches `<name>-<version>-<os>-<arch>.zip` to the release.
2. Open a pull request here that adds one file, `sources/<name>.txt`, with one
   line: the repository, `owner/repo`.
3. The bot checks the release: it downloads every zip, checks `package.toml`
   (the name is the file's name, the version is the tag's), the modules and
   libraries it lists, the dependencies, and that nothing in the zip points
   outside it. It installs the package on Windows, Linux and macOS and compiles
   a program that imports it. The result is posted on the pull request.
4. A maintainer merges it. The bot writes `index/<name>.json` and
   `packages.txt`, and `qbit install <name>` works.

After that, nothing more is needed here: every few hours the bot looks for new
releases of every package and adds them to the index. A version already in the
index never changes: if a file of an old release is replaced, the bot reports it
and keeps the SHA-256 it recorded, so `qbit` refuses the new file.

## Taking a version back

A pull request that sets `"yanked": true` on a version in `index/<name>.json`
(the only change people make to `index/`). `qbit` no longer picks a yanked
version for a new install; projects whose `qbnex.lock` names it still get it.

## Rules

- Package names are lower case letters, digits and `-`, and are given first come,
  first served. `sources/<name>.txt` has to name the repository whose releases
  carry `<name>-*.zip`.
- A package has a licence, and its release builds come from the workflow in its
  repository.
- Packages that harm the people who install them have every version yanked.

See [CONTRIBUTING.md](CONTRIBUTING.md) for the bot's checks and how to run them
on your own computer before opening the pull request.
