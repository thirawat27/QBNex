# Packages and qbit

[Manual index](../README.md) · [ภาษาไทย](../th/packages.md)

The [standard library](stdlib.md) comes with the compiler. Everything else is a
**package**: BASIC modules, and for most packages a native library for each
system, installed with **`qbit`**, the package manager (a command of its own
next to `qb`, like pip next to python). The AI modules, `dataframe`, `formkit` (windows
and controls), `arcadebox` (2D games) and `tuplewood` (SQL databases) are packages:

| Package | Modules |
| --- | --- |
| [`mlkit`](https://github.com/thirawat27/mlkit) | `tensor`, `nn`, `ml`, `onnx`, `vision`, `llm`, `ai`, `dfai` |
| [`dataframe`](https://github.com/thirawat27/dataframe) | `dataframe` |
| [`formkit`](https://github.com/thirawat27/formkit) | `formkit` |
| [`arcadebox`](https://github.com/thirawat27/arcadebox) | `arcadebox` |
| [`tuplewood`](https://github.com/thirawat27/tuplewood) | `db` |

```text
qbit install mlkit dataframe
```

Then a program imports their modules the way it imports the standard library:

<!-- docs-test: package mlkit -->
```basic
'$IMPORT:'tensor'
'$IMPORT:'dataframe'
```

When a program imports a module of a package, `qb` copies the package's library
(`qb_mlkit.dll`, `libqb_mlkit.so`, `libqb_mlkit.dylib`) next to the program it builds.
Give that file along with the program. A module of a package that is not
installed stops the build with the command that installs it:

```text
Module 'tensor' is in the 'mlkit' package, which is not installed: run qbit install mlkit
```

## Commands

| Command | What |
| --- | --- |
| `qbit install <name>[@range] ...` | Install packages from the registry, with the packages they need. A range is like npm's: `mlkit@^2`, `mlkit@2.x.x`, `mlkit@>=2 <3`. |
| `qbit install <file.zip or folder>` | Install a package from this computer. Write a folder as a path (`./mylib`): a bare name is always the registry's package. A package from this computer keeps its installed versions: `qbit update` and other installs do not swap it for a registry package of the same name, and say so. `qbit install <name>` does. |
| `qbit install` | In a project: install exactly what `qbnex.lock` lists (or pick versions for `qbnex.toml` and write the lock). |
| `qbit remove <name>[@version]` | Remove a package, or one version of it. It refuses while another installed package needs it (`--force`). |
| `qbit list` | The installed packages, and what the project pins. |
| `qbit update [name]` | Newer versions (in a project: within the ranges of `qbnex.toml`). A version that stays must still be the file `qbnex.lock` pins; naming the package accepts a changed one. |
| `qbit search <word>`, `qbit info <name>` | Find packages in the registry; see the versions and details of one. |
| `qbit init` | Make a `qbnex.toml` for the project in this folder. |
| `qbit new <name> [--native]` | Make a new package, ready to publish. |
| `qbit pack <folder>` | Make a package's zip and its registry entry. |
| `qbit where` | Print the folder that holds the installed packages. |
| `qbit self check` | See whether a newer qbit is out (exit code 10 when there is). |
| `qb update` | Update QBNex and the qbit that came with it. |
| `qbit self update` | Update a qbit installed without QBNex. |

Options for every command: `--store <dir>`, `--registry <url or folder>`,
`--offline` (only what is installed and the saved registry copy; nothing is
downloaded, and `qbit self` does not run), `-q`, `-y`.
`qbit <command> --help` explains one command.

Once a day, after a command, qbit says when a newer qbit is out. It checks in
the background, so no command waits for the network. `QBIT_NO_UPDATE_CHECK=1`
turns this off; it is also off under CI.

## Where packages are kept

Every version is kept once, in one store for the user, and shared by every
project. No administrator rights are needed.

| System | Store |
| --- | --- |
| Windows | `%LOCALAPPDATA%\QBNex\packages` |
| Linux | `$XDG_DATA_HOME/qbnex/packages`, else `~/.local/share/qbnex/packages` |
| macOS | `~/Library/Application Support/QBNex/packages` |

`QBNEX_PACKAGES` (or `--store`) puts it somewhere else; `qb` reads the same
variable. Without a project, `qb` uses the newest installed version of each
package (a pre-release only when nothing else is installed). Two packages it uses
may not give a module of the same name: the build stops and names both.

## Projects: qbnex.toml and qbnex.lock

A project pins the versions it was written for, so it builds the same on every
computer and every day:

```text
qbit init
qbit install mlkit@^2
```

`qbnex.toml` lists what the project needs (you may edit it):

```toml
[project]
name = "mygame"
version = "0.1.0"

[dependencies]
mlkit = "^2"
```

`qbnex.lock` is written by qbit: the exact version of every package, with the
packages they need and the SHA-256 of each file. Keep both in version control.
On another computer, `qbit install` in the project folder installs exactly what
the lock lists. `qb` finds the lock in the source file's folder or a folder
above it, up to the first folder with a `qbnex.toml`, and uses the versions it names. When a version the lock names is not
installed, the build stops and says so.

## The registry

The registry is a GitHub repository,
[`thirawat27/qbit-registry`](https://github.com/thirawat27/qbit-registry):
one index file per package, with every version, its files and their SHA-256.
The package files are the release assets of each package's own repository. qbit
downloads them over HTTPS and installs nothing whose size or SHA-256 differs
from the index. It keeps a copy of the index files it read, so `--offline` and
a lost connection still work. `QBNEX_REGISTRY` (or `--registry`) points at
another registry: an `https://` address or a folder.

## Making a package

```text
qbit new mylib            a package of BASIC modules
qbit new mylib --native   with a Rust library (cdylib)
```

Both make `package.toml`, `bas/mylib.bas`, an example, a README and the release
workflow `.github/workflows/release.yml`.

`package.toml` describes the package:

```toml
[package]
name = "mylib"
version = "0.1.0"
description = "What it does"
license = "MIT"
qbnex = ">=2"
abi = 1
repository = "https://github.com/you/mylib"

[modules]
mylib = "bas/mylib.bas"

[dependencies]
dataframe = "^2"

[libs]
windows-x64 = ["lib/windows-x64/qb_mylib.dll"]
linux-x64 = ["lib/linux-x64/libqb_mylib.so"]
macos-arm64 = ["lib/macos-arm64/libqb_mylib.dylib"]
```

`version` is three numbers, with a pre-release part if you like
(`1.2.0-beta.1`). Build metadata (`1.2.0+5`) is refused: it does not count when
versions are compared.

A module calls its library with `DECLARE DYNAMIC LIBRARY "qb_mylib"`. Try it
before publishing (a `--native` package builds its library first; its README
says how):

```text
qbit install .
qb examples/hello.bas
```

To publish, push a tag (`v0.1.0`). The release workflow builds the package for
every system and attaches `mylib-0.1.0-<os>-<arch>.zip` to the release (a
package without `[libs]` makes one `mylib-0.1.0-any.zip`). Then open a pull
request on the registry that adds `sources/mylib.txt` with one line, your
repository (`you/mylib`). The registry's bot downloads and checks every zip,
installs the package on Windows, Linux and macOS, and posts the result on the
pull request. Once it is merged, the bot adds every new release to the index by
itself: after that, publishing is only pushing a tag.
