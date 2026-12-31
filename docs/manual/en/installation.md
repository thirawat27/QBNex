# Installation

[Manual index](../README.md) · [ภาษาไทย](../th/installation.md)

## Release packages

Tagged releases publish `qbnex_<tag>_win-x64.zip`, `qbnex_<tag>_lnx.tar.gz`
(Linux x86_64), `qbnex_<tag>_lnx-arm64.tar.gz` (Linux on ARM 64-bit, such as
Raspberry Pi OS 64-bit), `qbnex_<tag>_osx.tar.gz` (Mac with Apple Silicon),
`qbnex_<tag>_osx-x64.tar.gz` (Mac with an Intel processor) and
`qbnex_<tag>_osx-universal.tar.gz` (any Mac). Extract to a folder you can write to. On
Windows it helps to exclude that folder from antivirus scanning (compiled
programs are new executables, which scanners like to inspect).

The same releases have a one-file installer per system:
`qbnex_<tag>_win-x64-setup.exe`, `qbnex_<tag>_lnx-setup`,
`qbnex_<tag>_lnx-arm64-setup`, `qbnex_<tag>_osx-setup`, `qbnex_<tag>_osx-x64-setup` and
`qbnex_<tag>_osx-universal-setup`. Run it: a setup window (in English) leads through the license,
the folder and the tasks below, shows the progress, and can be cancelled at
any point (a cancelled or failed install puts back what was there before).
It installs for the current user, without administrator rights:

- Windows: `%LOCALAPPDATA%\Programs\QBNex`, added to your PATH, to the Start
  menu and to "Apps & features" (uninstall from there).
- Linux and macOS: `~/.local/share/qbnex`, with `qb` and `qbnex` linked in
  `~/.local/bin` (add that folder to PATH if it is not there) and a
  "QBNex Terminal" entry in the applications menu (macOS: a script in
  `~/Applications`).

Optional tasks: a desktop shortcut, and "Compile with QBNex" in the file
manager's menu for `.bas` files (Windows and Linux).

Where no window can be shown (no display, a remote shell) the installer asks
in the terminal instead; `--console` asks there always and `--gui` always
opens the setup window. For scripts:
`qbnex-setup --yes` installs without asking (`-y`, `/S`, `/SILENT` and `/VERYSILENT`
mean the same), `--dir <folder>` (or `/DIR=<folder>`) picks another folder,
`--no-path` leaves PATH alone, `--no-menu` adds no menu entry, `--desktop` and
`--associate` turn the optional tasks on. `qbnex-setup --uninstall` (the copy
in the install folder) removes everything it installed and leaves files you
added (`--uninstall --yes` removes it without asking). `--version` and
`--help` print the installer's version and switches.

On macOS and Linux a downloaded installer is not executable yet, so make it so first:

```sh
chmod +x qbnex_<tag>_osx-setup
./qbnex_<tag>_osx-setup
```

The installer and `qb` are not code-signed. Windows SmartScreen may warn before the first
run. macOS Gatekeeper blocks a file downloaded with a browser: it says that Apple could not
verify that it is free of malware, and offers no button to open it. Check the file against
`SHA256SUMS.txt` (below), then either

- remove the mark of the download, `xattr -d com.apple.quarantine qbnex_<tag>_osx-setup`, or
- try to open it once, then click "Open Anyway" in System Settings > Privacy & Security.

Each release also has `SHA256SUMS.txt`; in the folder with the downloaded
files, `sha256sum -c SHA256SUMS.txt --ignore-missing` checks them.

### Scoop (Windows)

```powershell
scoop bucket add thirawat27 https://github.com/thirawat27/scoop-bucket
scoop install thirawat27/qbnex
```

Scoop installs the `win-x64.zip` release under `~\scoop\apps\qbnex` and puts `qb`, `qbnex`, `qbit`,
`qb-fmt`, `qb-lsp` and `qb-dap` on your PATH. `scoop update qbnex` updates it; the bucket picks
up each new release automatically. Remove it with `scoop uninstall qbnex`.

### Homebrew (macOS and Linux)

```sh
brew install thirawat27/tap/qbnex
```

The full name tells Homebrew to trust this formula. If Homebrew (6 or newer) still refuses because the
tap is not trusted, trust the formula and install again:

```sh
brew tap thirawat27/tap
brew trust --formula thirawat27/tap/qbnex
```

Homebrew installs the `osx` (Apple Silicon) or `lnx` (x86_64) release and puts `qb`, `qbnex`, `qbit`,
`qb-fmt`, `qb-lsp` and `qb-dap` on your PATH. `brew upgrade qbnex` updates it; the tap picks up
each new release automatically. Remove it with `brew uninstall qbnex`. qb builds in a `target`
folder inside its own folder, so the Homebrew prefix must be writable by you (the default).

### AppImage (Linux)

Download `QBNex-<version>-x86_64.AppImage` from the release, make it executable and run it:

```sh
chmod +x QBNex-*-x86_64.AppImage
./QBNex-*-x86_64.AppImage myprogram.bas
```

An AppImage is read-only and qb writes its build files next to itself, so the first start of
each version copies QBNex to `~/.cache/qbnex/appimage-<version>` (and removes the copy of an
older version). `qb update` replaces the `.AppImage` file with the new one.

### Docker

Each release publishes an image for x86_64 and ARM 64-bit Linux:

```sh
docker run --rm -v "$(pwd)":/project ghcr.io/thirawat27/qbnex qb myprogram.bas -o myprogram
```

The container works in `/project` as user `qbnex` (uid 1000). Tags: the version, its
`<major>.<minor>` and `<major>` line, and `latest`; `docker pull` gets a new release.
[Docker](docker.md) covers graphics programs, Docker Compose and building the image from source.

## Updating

`qb update` installs the newest release over an installation made by `qbnex-setup`
(`qb update --check` only looks; `qb update --yes` does not ask). It verifies the installer
against `SHA256SUMS.txt`, and that list against its signature, first. A Scoop or Homebrew install is updated by that package manager:
`qb update` runs `scoop update qbnex` (in a window of its own once qb has exited) or
`brew upgrade qbnex`. An AppImage is replaced by the release's AppImage, also checked against
`SHA256SUMS.txt`. Each asks first unless given `--yes`.
After a build, `qb` says when a newer release exists (it checks up to three times a day); turn that off with
`qb -s:checkupdates=false`. See [commands](commands.md#qbnex-update-new-releases).

## Building from source

You need [Rust](https://rustup.rs) (`cargo`) on every platform. The compiler
is written in BASIC, translated to QIR (a
text intermediate form) and run by the Rust runner `qb-exec`.

### Windows

```cmd
git clone https://github.com/thirawat27/QBNex.git
cd QBNex
scripts\setup_win.cmd
```

### Linux

```bash
# Debian/Ubuntu: the linker and the window libraries
sudo apt-get install gcc libxkbcommon-dev libx11-dev pkg-config
sh scripts/setup_lnx.sh
```

Fedora: `gcc libxkbcommon-devel libX11-devel
pkgconf-pkg-config`; Arch: `gcc libxkbcommon libx11
pkgconf`. The `gcc` package provides the system linker on Linux.

Programs that open a window also need the X11 keyboard library at run time:
`libxkbcommon-x11-0` on Debian/Ubuntu, `libxkbcommon-x11` on Fedora and Arch
(desktop systems have it). Without it a program runs without a window and
says which library is missing. Sound plays through ALSA's `libasound.so.2`
(`libasound2` on Debian/Ubuntu, `alsa-lib` on Fedora and Arch), loaded when a
program starts: without it the program runs silently. Game controllers are read
from `/dev/input`, which needs no library.

### macOS

```bash
sh scripts/setup_osx.command
```

### What the setup does

1. Builds the runner `qb-exec` (`cargo build --release -p qb-exec --features gpu`) into
   `crates/engine/exec/bin/<os>/`, and packs it behind the launcher `qb-stub`
   (`qb-exec.pack`, and `qb-exec-lite.pack` without the GPU feature for console programs).
2. Packs `bootstrap/qbnex.qir` (the compiler, already translated to QIR)
   into that runner, giving a stage-0 compiler.
3. Lets stage 0 compile `compiler/qbnex.bas` into `qb` / `qb.exe` in the
   repository root, then runs a smoke test.

`scripts/reset.cmd` (Windows) removes the compiler's build folders, its settings and `qb.exe`.

A compiled program is the launcher with the packed runner and the program's
compressed QIR appended, so it needs no other files. On its first start it
unpacks the runner into the user's cache folder. On Windows the runner is packed
as a library, which runs inside the program's own process.

Setup variables: `QBNEX_QB_EXEC` (use a prebuilt `qb-exec` instead of
building it), `QBNEX_RUST_TARGET`, `QBNEX_BOOTSTRAP`,
`QBNEX_QIR_PACK=ir|native`, `QBNEX_STAGE1_ARGS` (extra switches for the
stage-0 compile), `QBNEX_SKIP_SELFHOST=1` (stop at `qb-stage0`),
`QBNEX_KEEP_STAGE0=1`, `QBNEX_SKIP_PACKAGES=1` (see [Packages](#packages)),
`QBNEX_GPU=0` (runner without the GPU feature), `QBNEX_PACK=0` (no packed
runners: every program carries a copy of `qb-exec`), and on Windows `QBNEX_CI=1` (no pause at the end).
See the header of `scripts/setup_win.cmd` and `scripts/setup_lnx.sh`.

**Native kit:** `qb --native` links programs with the native kit. An installed
QBNex gets it with `qb update --native-kit`; from source, `scripts/native-kit.ps1`
(Windows) or `scripts/native-kit.sh` builds it (`qb-native` plus the Rust toolchain's
`rust-lld`) in `target/release/native`, or the folder given as the first argument. It
has GPU 3D like the runner (`QBNEX_GPU=0` builds it without). Copy it to
`crates/engine/exec/bin/<os>/native/`. See
[commands](commands.md#native-executables---native).

### What you get

| File | What it is |
| --- | --- |
| `qb` / `qb.exe` | The compiler. It also runs the `fmt`, `lsp`, `dap`, `web` and `update` subcommands (see [commands](commands.md)). |
| `qbnex` (Linux/macOS), `qbnex.cmd` (Windows) | Same compiler under the product name, with the same subcommands. |
| `qb.cmd` | Windows wrapper that passes its arguments to `qb.exe`. |

### Developer tools (optional)

The formatter, language server and debugger are separate Rust programs:

```bash
cargo build --release -p qb-fmt -p qb-lsp -p qb-dap
```

`qbnex fmt|lsp|dap` finds them next to the script, then in
`target/release` or `target/debug` of the checkout, then on `PATH`.

### Packages

The setup script also builds `qbit`, the [package manager](packages.md), next to
`qb`, and installs the packages `mlkit` and `dataframe` from the registry into your
package store when it can; `QBNEX_SKIP_PACKAGES=1` skips that. A release has `qbit` next to `qb`:
`qbit install mlkit` installs the AI modules.

### Docker

```bash
docker build -f docker/Dockerfile -t qbnex .
docker run --rm -v "$(pwd)":/project qbnex qb yourfile.bas -o yourfile
```

## Check the installation

```bash
qb --version
qb hello.bas        # writes hello.exe (Windows) or hello next to hello.bas
```

Without `-o` the output goes next to the source file (see [commands](commands.md)).

Platform notes: the Windows build is the one tested most. Linux and macOS
builds are built and tested in CI (GitHub Actions); 3.0.0 was also tried by hand
on macOS 26 (Apple Silicon).
