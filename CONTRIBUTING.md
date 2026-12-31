# Contributing to QBNex

Thank you for your interest in contributing to QBNex! This document provides guidelines and instructions for contributing to the project.

## Table of Contents

- [Code of Conduct](#code-of-conduct)
- [Getting Started](#getting-started)
- [How to Contribute](#how-to-contribute)
  - [Reporting Bugs](#reporting-bugs)
  - [Suggesting Features](#suggesting-features)
  - [Code Contributions](#code-contributions)
  - [Documentation](#documentation)
- [Development Setup](#development-setup)
- [Coding Standards](#coding-standards)
- [Testing](#testing)
- [Submitting Changes](#submitting-changes)
- [Review Process](#review-process)
- [Project Structure](#project-structure)

## Code of Conduct

This project and everyone participating in it is governed by our commitment to providing a welcoming and inclusive environment. By participating, you are expected to uphold this code. Please be respectful, constructive, and professional in all interactions.

## Getting Started

### Prerequisites

Before contributing, familiarize yourself with:

- **QBasic/QuickBASIC**: Understanding of classic BASIC syntax
- **Rust**: the runner `qb-exec` and the runtime crates (`crates/`)
- **QIR**: the text intermediate language the compiler emits (`docs/dev/qir.md`)
- **Cross-platform development**: QBNex targets Windows, Linux, and macOS

### System Requirements

**All platforms:** Git and the Rust toolchain (`cargo`, from https://rustup.rs).

**For Linux:** a system linker (the `gcc` package) and the development packages for
xkbcommon and X11 with `pkg-config` (sound and game controllers need no development files):

```bash
sudo apt-get install gcc libxkbcommon-dev libx11-dev pkg-config
```

**For macOS:** nothing beyond Rust.

**Optional:** PowerShell 7 (`pwsh`) for `tests/docs/check_docs.ps1` and the Windows helper scripts.

## How to Contribute

### Reporting Bugs

We use GitHub Issues to track bugs. Before creating a bug report:

1. **Check existing issues** to avoid duplicates
2. **Reproduce the issue** with a minimal code example
3. **Gather information**:
   - QBNex version (`qb --version` or `qbnex --version`)
   - Operating system and version
   - Exact commands used
   - Source code that triggers the issue
   - Expected vs. actual behavior
   - Error messages and screenshots

**Submit a bug report** as a new issue on the Issues tab, with the information above. The
complete compiler output (`qb file.bas -w -m`) and, for compiler bugs, the QIR of the build
(`target/qb-temp/program.qir`) help. Security problems go through [SECURITY.md](SECURITY.md),
not a public issue.

### Suggesting Features

Feature suggestions help QBNex grow. When suggesting features:

1. **Check existing issues** for similar requests
2. **Explain the use case** clearly
3. **Provide examples** if possible
4. **Consider scope** and implementation complexity

**Submit a feature request** as a new issue that describes the feature, its syntax if it is
a language change, and why it is needed. Planned language features are listed in
[docs/manual/en/language.md](docs/manual/en/language.md#planned).

### Code Contributions

QBNex is primarily written in **QBNex BASIC** itself (self-hosting compiler). The codebase structure:

- **`compiler/`**: Compiler source code (written in QBNex BASIC)
  - `qbnex.bas`: Main compiler entry point: setup and the loop over the lines of a program
  - `passes/`: What runs before, in and after that loop (reset, first pass, finish)
  - `statements/`: One file per group of statements (`DIM`, control flow, jumps, `DECLARE LIBRARY`, ...), included in the loop
  - `global/`: Version, constants, and settings
  - `subs_functions/`: Table of the built-in functions and subroutines, one file per subject
  - `utilities/`: Helper modules
- **`crates/`**: Rust code (Cargo workspace)
  - `compiler/ir` (`qb-ir`): QIR types, parser, validator and builtin table; `compiler/syntax` (`qb-syntax`): lexer and keyword tables for the tools
  - `engine/exec` (`qb-exec`): runner for compiled QIR programs (VM); `engine/jit` (`qb-jit`): Cranelift JIT; `engine/link`, `engine/native`: native executables; `engine/ffi` (`qb-ffi`): `DECLARE LIBRARY`
  - `runtime/core` (`qb-runtime`): window, graphics, console, files, network; `runtime/audio` (`qb-audio`); `runtime/float80` (`qb-float80`); `runtime/gpu` (`qb-gpu`); `runtime/scene` (`qb-scene`, 3D models and their renderer on the processor); `runtime/ext` (`qb-ext`, the Rust side of the `regex`, `hash`, `zip`, `http`, `ws`, `utf8` and `datetime` modules)
  - `tools/fmt`, `tools/lsp`, `tools/dap`, `tools/setup` (`qb-fmt`, `qb-lsp`, `qb-dap`, the installer `qbnex-setup`); `tools/web-pack` (`qb web`), `tools/update` (`qb update`), `tools/qbit` (the package manager), `tools/net` and `tools/paint` (shared by the tools); `web` (`qb-web`)
- **`bootstrap/qbnex.qir`**: the compiler in QIR, used by the setup scripts
- **`tests/`**: `smoke/` scripts, `fixtures/`, `conformance/` runner and cases, `docs/` documentation test
- **`scripts/`**: setup, self-host fixpoint, native kit, release, benchmarks
- **`.github/workflows/`**: `ci.yml`, `docs.yml`, `docker.yml`, `extension.yml`, `extension-publish.yml`, `release.yml`; `bot.yml` labels pull requests by the files they change (`area:`) and by the lines they change (`size:`), reminds a compiler change to refresh `bootstrap/qbnex.qir`, labels issues (`area:`, `os:`, kind) and asks a bug report for a missing version, system or program (`needs-info`), welcomes first-time contributors, turns on auto-merge for Dependabot, and runs the comment commands `/rerun`, `/label`, `/unlabel`, `/relabel`, `/assign`, `/unassign`, `/close`, `/reopen` and `/help` for people who can write to the repository

#### Finding Work

Good starting points:
- Issues labeled `good first issue`
- Issues labeled `help wanted`
- Documentation improvements
- Test case additions
- Bug fixes

#### Making Changes

1. **Fork the repository** on GitHub
2. **Clone your fork** locally:
   ```bash
   git clone https://github.com/YOUR-USERNAME/QBNex.git
   cd QBNex
   ```
3. **Create a feature branch**:
   ```bash
   git checkout -b feature/your-feature-name
   ```
4. **Make your changes** following the coding standards below
5. **Test your changes** thoroughly
6. **Commit with clear messages** (see below)
7. **Push to your fork**:
   ```bash
   git push origin feature/your-feature-name
   ```
8. **Submit a Pull Request**

### Documentation

Documentation improvements are always welcome:

- **`docs/manual/en` and `docs/manual/th`**: the user manual. Change both languages together;
  each feature carries a status label (Available, Preview, Planned; see `docs/manual/README.md`).
- **`docs/dev`**: developer reference (QIR format, deviations from QB64, FFI, 3D API). An
  intentional difference from QB64 gets an entry in `docs/dev/deviations.md`.
- **README.md**: the front page: what QBNex is, installing, a first program and links. Everything
  that explains how to use it belongs in the manual.
- **CHANGELOG.md**: every user-visible change, under the version being prepared.
- **Code comments**: clarity in complex sections.

Every ```` ```basic ```` block of README.md and `docs/manual` is compiled by
`tests/docs/check_docs.ps1`, and blocks marked `<!-- docs-test: output -->` must print the
output shown below them ([tests/docs/README.md](tests/docs/README.md)). Run it before you
push documentation changes:

```bash
pwsh tests/docs/check_docs.ps1 -Compiler ./qb      # or qb.exe on Windows
```

## Development Setup

### Windows

```cmd
git clone https://github.com/thirawat27/QBNex.git
cd QBNex
scripts\setup_win.cmd
```

The setup script builds the runner `qb-exec` with cargo, packs it behind the launcher
`qb-stub` (the front of every compiled program), packs `bootstrap/qbnex.qir` into a copy
of the runner as a stage-0 compiler, and lets that compile `qb.exe` in the repository root
(run it as `qb` or `qbnex`). Linux and macOS work the same way.

### Linux

```bash
git clone https://github.com/thirawat27/QBNex.git
cd QBNex
chmod +x scripts/setup_lnx.sh
./scripts/setup_lnx.sh
```

### macOS

```bash
git clone https://github.com/thirawat27/QBNex.git
cd QBNex
chmod +x scripts/setup_osx.command
./scripts/setup_osx.command
```

### Manual Build (Advanced)

What the setup scripts do, step by step:

```bash
cargo build --release -p qb-exec --features gpu
# copy target/release/qb-exec(.exe) to crates/engine/exec/bin/<os>/
cargo build --release -p qb-stub
# qb-pack <bin>/qb-exec --stub target/release/qb-stub -o <bin>/qb-exec.pack; the same for
# the runner built without --features gpu, as <bin>/qb-exec-lite.pack (console programs)
# then pack bootstrap/qbnex.qir into a copy of the runner: that copy is qb-stage0
# (scripts/qir_pack.ps1 on Windows; setup_lnx.sh does the same in shell)
./qb-stage0 compiler/qbnex.bas -o qb
sh scripts/selfhost_fixpoint.sh   # gen2 == gen3 (and == bootstrap/qbnex.qir on Windows)
```

Setup variables: `QBNEX_QB_EXEC` (use a prebuilt `qb-exec`), `QBNEX_RUST_TARGET` (on macOS
`x86_64-apple-darwin` for Intel, or `universal2-apple-darwin` for both processors in one file),
`QBNEX_BOOTSTRAP` (another bootstrap QIR), `QBNEX_QIR_PACK=ir|native`, `QBNEX_STAGE1_ARGS`
(extra switches for the stage-0 compile), `QBNEX_SKIP_SELFHOST=1` (stop at `qb-stage0`),
`QBNEX_KEEP_STAGE0=1`, `QBNEX_SKIP_PACKAGES=1` (do not install the packages mlkit and dataframe),
`QBNEX_GPU=0` (runner without the GPU feature), `QBNEX_PACK=0` (no
packed runners: every program carries a copy of `qb-exec`), and on Windows `QBNEX_CI=1`
(no pause at the end).

After changing the compiler, rebuild `qb` with itself, run the fixpoint, and refresh
`bootstrap/qbnex.qir` from `target/qb-temp/program.qir` of the last generation once gen2 and
gen3 agree. `bootstrap/qbnex.qir` is the Windows build of the compiler (its QIR differs per OS
in a few places), so only a Windows run compares against it
(`QBNEX_FIXPOINT_BOOTSTRAP=0` or `1` says otherwise).

## Coding Standards

### QBNex BASIC Code

The compiler is written in QBNex BASIC itself. Follow these conventions:

**Naming:**
- Use descriptive, meaningful names
- Variables: `camelCase` or `snake_case`
- Functions/Subroutines: `PascalCase`
- Constants: `UPPER_CASE`

**Formatting:**
- Indent with 4 spaces per block; `qb fmt -w <file>` does it (the sources of the compiler are kept in that form)
- Keep lines under 120 characters when possible
- Use whitespace to improve readability
- Add comments for complex logic

**Example:**
```basic
' Good: Clear function name and parameters
FUNCTION CalculateTotal (price AS SINGLE, quantity AS INTEGER)
    DIM total AS SINGLE
    total = price * quantity
    CalculateTotal = total
END FUNCTION

' Good: Comment explaining complex logic
' Convert QB line numbers to sequential labels
' This handles GOTO/GOSUB targets in legacy code
FUNCTION GenerateLabel$ (lineNumber AS INTEGER)
    GenerateLabel = "LABEL_" + STR$(lineNumber)
END FUNCTION
```

**Error Handling:**
- Validate inputs where appropriate
- Use QBNex's error handling mechanisms
- Provide clear error messages
- Log errors in debug mode

### Runtime Code

The runtime is a Cargo workspace under `crates/`. A new built-in needs:

- its keyword in the file of its subject in `compiler/subs_functions/` (syntax, argument types),
- an entry in the QIR table (`crates/compiler/ir/src/builtins.rs`),
- the emitter case in `compiler/utilities/ir_func.bas` / `ir_stmt.bas` when it is not a plain call,
- its implementation in `crates/engine/exec/src/rt/` (and the runtime crates),
- the keyword in `crates/compiler/syntax` so the formatter and language server know it,
- a conformance case, and the manual page in English and Thai.

Rust changes should pass `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` (as in CI). The toolchain
is pinned in `rust-toolchain.toml` (Rust 1.101.0).

### Commit Messages

Write clear, descriptive commit messages:

**Format:**
```
type: Brief description (50 chars or less)

Optional detailed explanation (wrap at 72 chars)
explaining what changed and why
```

**Types:**
- `feat`: New feature
- `fix`: Bug fix
- `docs`: Documentation changes
- `style`: Code style changes (formatting, no logic changes)
- `refactor`: Code refactoring (no feature changes)
- `perf`: Performance improvements
- `test`: Adding or updating tests
- `build`: Build system or dependency changes
- `ci`: CI/CD pipeline changes

**Examples:**
```
fix: Handle REDIM PRESERVE with multi-dimensional arrays

The previous implementation incorrectly calculated array bounds
when resizing dimensions. This fix properly preserves data during
complex redimension operations.

feat: Add TCP/IP networking support with _OPENHOST

Implements socket API for server and client connections.
Supports Windows (ws2_32) and POSIX (BSD sockets).

docs: Update README with comprehensive command reference
```

## Testing

### Automated Tests

```bash
# Rust unit and integration tests (all crates, or one: -p qb-runtime / -p qb-audio / -p qb-exec)
cargo test --workspace

# Conformance: compiles tests/conformance/cases/**.bas with the built qb in the
# repository root and compares the output with the golden files
cargo run --release -p qbnex-conformance

# Smoke scripts (the ones CI runs)
# (window only on Linux and macOS; Windows has pe_subsystem in its place)
for t in cli cli_options diagnostics warnings labels encoding stdlib stdlib_modules compiler_robustness audio chain window; do
    sh "tests/smoke/${t}_smoke.sh" || break      # Windows: tests\smoke\%t_smoke.cmd
done
sh tests/smoke/benchmark_smoke.sh               # compile-time benchmark (manual)

# Self-host fixpoint (after a compiler change)
sh scripts/selfhost_fixpoint.sh                 # Windows: scripts\selfhost_fixpoint.cmd

# Documentation examples
pwsh tests/docs/check_docs.ps1
```

Set `QBNEX_NO_ERROR_DIALOG=1` when you run compiled programs from scripts, so a runtime error
ends the program instead of waiting at a dialog. The conformance runner also sets
`QBNEX_TEST_HOOKS=1`, which turns on the runtime's test hooks (the local HTTP server of
`qb-ext` that `stdlib/zip_http` uses); a case run by hand needs it too.

**Smoke scripts.** Run them from the repository root after setup. Each prints `[PASS]` or a `*_SMOKE_OK`
marker and exits non-zero on failure:

| Script | Covers |
| --- | --- |
| `cli_smoke` | `--help`, `--version`, unknown switches, output paths, `-q`, `-s`, `-x`, `-z`, warnings-as-errors |
| `cli_options_smoke` | Every `qb --help` command and option does what its line says and prints something of its own |
| `diagnostics_smoke` | Detailed and compact diagnostics, include-chain reporting |
| `warnings_smoke` | Warnings and `--warnings-as-errors` |
| `labels_smoke` | Label resolution, stale-output protection |
| `encoding_smoke` | UTF-16 and invalid UTF-8 rejection, BOM, CP437, empty source, spaced paths |
| `stdlib_smoke`, `stdlib_modules_smoke` | Standard library imports and includes, every module |
| `compiler_robustness_smoke` | Malformed input ends in a diagnostic, not an internal error |
| `audio_smoke` | `_VOICE`, `_ADSR`, `_WAVE`, `SOUND`, `PLAY` |
| `chain_smoke` | `CHAIN` with COMMON variables and arrays, also from a SUB |
| `window_smoke` (`.sh` only) | A program in a real X11 window under Xvfb; skipped without `xvfb-run` or `xdotool` |
| `pe_subsystem_smoke` (`.cmd` only) | Window programs (also with only a `SUB _GL`) become GUI executables; `$CONSOLE` programs and those that cannot reach a drawing statement are console executables |
| `benchmark_smoke` | Compile times of small, medium and large programs (manual, not in CI) |

Fixture programs live in `tests/fixtures/`. CI runs every smoke script except the benchmark.

**Writing a test program.** End with `SYSTEM <code>` so scripts see the result:

```basic
' test_basic.bas
DIM failures AS LONG

IF 2 + 2 <> 4 THEN failures = failures + 1
IF LEN("Hello") <> 5 THEN failures = failures + 1
IF LCASE$("HELLO") <> "hello" THEN failures = failures + 1

IF failures = 0 THEN
    PRINT "ALL_TESTS_PASSED"
    SYSTEM 0
ELSE
    PRINT "TEST_FAILURES: "; failures
    SYSTEM 1
END IF
```

```bash
qb test_basic.bas -o test_basic.exe
QBNEX_NO_ERROR_DIALOG=1 ./test_basic.exe
```

**Conformance cases.** A behaviour change gets a case in `tests/conformance/cases/<area>/`:

| File | Meaning |
| --- | --- |
| `name.bas` | The program |
| `name.out` | Expected stdout (LPRINT output follows a `[LPRINT]` line) |
| `name.in` | Piped to stdin |
| `name.input` | Input script (keys, mouse, window) replayed headless (`QBNEX_INPUT_SCRIPT`) |
| `name.fb` | Expected framebuffer records, one line each (`QBNEX_FB_CAPTURE`); a case that draws and has none fails |
| `name.deviation` | Intentional difference from the legacy runtime; `.out` is written by hand, `--bless` leaves it alone |
| `name.xfail` | Known defect, first line is the reason; the run fails with `XPASS` once it passes |
| `name.windows` | Windows-only case (skipped elsewhere) |

`cargo run --release -p qbnex-conformance -- --bless` rewrites the `.out` and `.fb` files from the current
compiler; use it only with a build you trust.

### Manual Testing

Test your changes manually:

1. **Compile test programs** that use the changed functionality
2. **Verify on multiple platforms** if possible (Windows, Linux, macOS)
3. **Test edge cases** and error conditions
4. **Check backward compatibility** with existing QBasic code

### Test Cases

Create test programs that demonstrate:

- **Correct behavior**: The feature works as expected
- **Error handling**: Appropriate errors for invalid input
- **Edge cases**: Boundary conditions, empty inputs, etc.
- **Cross-platform compatibility**: Works on all target platforms

### Continuous Integration

QBNex uses GitHub Actions for CI:

- **Push and pull requests** (`main`): `ci.yml` runs a dependency audit (also every Monday), clippy, a check that `licenses/THIRD_PARTY.TXT` is current (`python scripts/third_party_licenses.py` writes it), and builds and tests the WebAssembly runtime, and builds and tests on Linux x64, Linux arm64, macOS arm64 and Windows x64 (workspace tests, smoke tests, conformance, native executables; the self-host fixpoint compares against `bootstrap/qbnex.qir` on Windows, where it is built, and checks gen2 == gen3 on Linux). Pushes that only change Markdown, `docs/` or `packaging/vscode/` skip it; `ci-skip` in the commit message skips it too. `extension.yml` tests the VS Code extension (and checks its generated grammar) when `packaging/vscode/` or `crates/compiler/syntax/` changes, and `docker.yml` builds `docker/Dockerfile` when `docker/` changes.
- **Documentation** (`docs.yml`): runs `tests/docs/check_docs.ps1` for changes to `README.md`, `docs/`, `tests/docs/`, `compiler/`, `bootstrap/`, `crates/compiler/`, `crates/engine/` or `crates/runtime/`.
- **`release.yml`** (tags `v*` and manual dispatch): checks that the tagged commit is on `main`, runs the Rust tests, smoke scripts, conformance, examples and self-host fixpoint, builds and packages `qbnex_<tag>_win-x64.zip`, `qbnex_<tag>_lnx.tar.gz`, `qbnex_<tag>_lnx-arm64.tar.gz`, `qbnex_<tag>_osx.tar.gz`, `qbnex_<tag>_osx-x64.tar.gz`, `qbnex_<tag>_osx-universal.tar.gz`, the matching `-setup` installers and the x86_64 AppImage, tests the installers, signs `qb-fmt`, `qb-lsp`, `qb-dap`, `qb-web-pack`, `qb-update` and `qbit` (and notarizes them on macOS) when signing secrets are set, publishes a GitHub Release with `SHA256SUMS.txt`, and then has `docker.yml` publish `ghcr.io/thirawat27/qbnex` (amd64 and arm64) from the Linux bundles.
- **`extension-publish.yml`** (tags `extension-v*`): tests and packages the VS Code extension once and publishes that `.vsix` to the Visual Studio Marketplace and Open VSX (secrets `VSCE_PAT`, `OVSX_PAT`; see `packaging/vscode/PUBLISHING.md`). It makes no GitHub Release, so `qb update` keeps finding the compiler releases.

#### Making a release

The tag must match `version` in `[workspace.package]` of `Cargo.toml` and point at a commit of `main` (the release fails otherwise); a tag with a suffix such as `v<version>-preview.<n>` is published as a pre-release. The release notes are the CHANGELOG section of that exact version, else the section of the version without its suffix (`[<version>]`); without either the release stops.

`<version>` below is `[workspace.package] version` in `Cargo.toml`:

```bash
git tag v<version>
git push origin v<version>
```

Or let the release script do all of it: double-click `scripts/release.bat` on Windows or `scripts/release.command` on macOS, or run `sh scripts/release.sh` on Linux (all three run `scripts/release.ps1`; Linux and macOS need PowerShell 7, `pwsh`, and say how to install it when it is missing). It asks for the new QBNex version and/or VS Code extension version, writes it everywhere it is kept (`Cargo.toml`, `Cargo.lock`, `compiler/global/version.bas`, `compiler/qbnex.bas`, `bootstrap/qbnex.qir`, the extension's `package.json` and `package-lock.json`), moves the `[Unreleased]` notes of the changelog to the new version, commits, tags `v<version>` and `extension-v<version>`, and pushes main and the tags together. `-DryRun` shows what it would do; `-NoPush` stops before the push.

```bash
scripts\release.bat
scripts\release.bat -QBNex <version> -Extension <version> -DryRun
```

#### Code signing (release secrets)

`release.yml` signs `qb-fmt`, `qb-lsp`, `qb-dap`, `qb-web-pack`, `qb-update` and `qbit`
when the repository has these Actions secrets
(Settings > Secrets and variables > Actions). Without them the step prints a notice and the release
is published unsigned.

| Secret | Contents |
| --- | --- |
| `WINDOWS_CERT_PFX_BASE64` | Code signing certificate with its private key, a `.pfx` file in base64 (`[Convert]::ToBase64String([IO.File]::ReadAllBytes('cert.pfx'))`) |
| `WINDOWS_CERT_PASSWORD` | Password of that `.pfx` |
| `APPLE_CERT_P12_BASE64` | "Developer ID Application" certificate with its private key, exported from Keychain Access as `.p12`, in base64 (`base64 -i cert.p12`) |
| `APPLE_CERT_PASSWORD` | Password of that `.p12` |
| `APPLE_TEAM_ID` | Apple Developer team ID (10 characters) |
| `APPLE_ID` | Apple ID email used for notarization |
| `APPLE_APP_PASSWORD` | App-specific password of that Apple ID (appleid.apple.com) |

Windows uses `signtool` from the runner's Windows SDK with a SHA-256 RFC 3161 timestamp (a `.pfx`
certificate, not Azure Trusted Signing). macOS signs with `codesign` (hardened runtime, timestamp)
and notarizes with `xcrun notarytool`; bare executables cannot be stapled, so Gatekeeper checks the
ticket online. A step fails the release if a certificate is set but signing or notarization fails.

`qb`, the runner `qb-exec` and the one-file installers are not signed: each carries data appended
after the executable (the compiler's QIR, the bundle zip), found by a trailer at the end of the file.
A Windows signature is written after that trailer, and `codesign` refuses a Mach-O with data after
it. Every compiled program is also a copy of the runner with data appended. Signing these needs a
payload format that leaves room for the signature.

There are no 32-bit Windows builds.

Ensure your changes pass CI before requesting review.

## Submitting Changes

### Pull Request Guidelines

1. **One feature/fix per PR**: Keep changes focused and reviewable
2. **Reference issues**: Use "Fixes #123" or "Closes #123" in description
3. **Describe changes**: Explain what changed and why
4. **Test thoroughly**: Ensure everything works before submitting
5. **Update documentation**: Update README, CHANGELOG, etc. as needed
6. **Describe it fully**: the repository has no PR template; use the outline below
7. **Agree to the CLA**: your first pull request must state that you agree to the
   [Contributor License Agreement](CLA.md) (the line to add is at its end). You keep the
   copyright of your work; the agreement lets the project keep offering QBNex under the GPL
   and under other licenses.

### Pull Request Template

When creating a PR, include:

```markdown
## Description
Brief summary of changes

## Type of Change
- [ ] Bug fix (non-breaking change that fixes an issue)
- [ ] New feature (non-breaking change that adds functionality)
- [ ] Breaking change (fix or feature that would cause existing functionality to not work as expected)
- [ ] Documentation update
- [ ] Performance improvement
- [ ] Code refactoring

## Testing
- [ ] Tests pass locally
- [ ] Tested on Windows
- [ ] Tested on Linux
- [ ] Tested on macOS (if applicable)
- [ ] Added test cases for new functionality

## Checklist
- [ ] My code follows the project's style guidelines
- [ ] I have performed a self-review of my code
- [ ] I have commented my code, particularly in hard-to-understand areas
- [ ] I have made corresponding changes to the documentation
- [ ] My changes generate no new warnings
```

## Review Process

### What Reviewers Look For

- **Correctness**: Does the code work as intended?
- **Compatibility**: Does it maintain QBasic compatibility?
- **Performance**: Does it introduce performance regressions?
- **Code quality**: Is it well-structured and readable?
- **Testing**: Are there adequate tests?
- **Documentation**: Is documentation updated?
- **Standards**: Does it follow project conventions?

### Addressing Review Feedback

- Respond to all review comments
- Make requested changes promptly
- Push additional commits to address feedback
- Request re-review when ready
- Be respectful and professional in discussions

### Merging

- PRs require approval from maintainers
- All CI checks must pass
- Resolve merge conflicts before merging
- Squash commits if requested for cleaner history

## Project Structure

```
QBNex/
├── .github/
│   ├── scripts/                # Release bundle, release-notes and repository bot helpers
│   ├── workflows/              # ci.yml, release.yml, docs.yml, extension.yml,
│   │                           #   extension-publish.yml, docker.yml, bot.yml
│   └── dependabot.yml
├── assets/                     # Logo, platform icons, showcase screenshots
├── bootstrap/
│   └── qbnex.qir               # The compiler in QIR (input of the setup scripts)
├── compiler/                   # QBNex compiler source (BASIC)
│   ├── qbnex.bas               # Main orchestrator entry point
│   ├── global/                 # Version, constants, settings
│   ├── includes/               # Shared include files
│   ├── passes/                 # First pass, reset and finish of a pass
│   ├── statements/             # Statements of the main pass, by group
│   ├── stdlib/                 # Standard library modules, one file each (core, collections,
│   │                           #   strings, json, url, path, csv, math, sys, result, regex,
│   │                           #   hash, zip, http, ws, utf8, datetime, ext; qbnex.bas imports
│   │                           #   them all; oop/ for CLASS)
│   ├── subs_functions/         # Built-in statement and function table
│   ├── support/                # $COLOR tables, SUB _GL keyword table
│   └── utilities/              # Compiler modules (QIR emission, CLI, imports, DEF FN, ...)
├── crates/                     # Rust crates (Cargo workspace)
│   ├── compat/                 # Stand-ins for sctk-adwaita and accesskit_unix, which the window
│   │                           #   libraries ask for by name; they hand over QBNex's forks
│   ├── compiler/ir/            # qb-ir: QIR types, text parser/printer, validator, builtin table
│   ├── compiler/syntax/        # qb-syntax: lexer and keyword tables for the tools
│   ├── engine/exec/            # qb-exec: runner for compiled QIR programs (VM, loader; bin/<os>/qb-exec)
│   ├── engine/exec-dll/        # The runner as a library, which the launcher loads on Windows
│   ├── engine/payload/         # qb-payload: layout of a compiled program (payload forms, packed runner)
│   ├── engine/stub/            # qb-stub: launcher in front of every program; qb-pack packs the runner
│   ├── engine/jit/             # qb-jit: Cranelift JIT tier
│   ├── engine/link/            # qb-link: linker/loader for native program code (Cranelift object
│   │                           #   -> loadable image; rust-lld toolchain)
│   ├── engine/native/          # qb-native: runtime library linked into native executables
│   ├── engine/ffi/             # qb-ffi: DECLARE LIBRARY calls into shared libraries
│   ├── runtime/core/           # qb-runtime: window, graphics, console, files, network, memory, 3D scene
│   ├── runtime/audio/          # qb-audio: audio engine (SOUND, PLAY, _SND*)
│   ├── runtime/float80/        # qb-float80: software 80-bit _FLOAT
│   ├── runtime/gpu/            # qb-gpu: optional wgpu presentation and 3D renderer
│   ├── runtime/scene/          # qb-scene: 3D models, lights, camera; renderer on the processor
│   ├── runtime/ext/            # qb-ext: Rust side of the regex, hash, zip, http, ws, utf8 and datetime modules
│   ├── tools/fmt/              # qb-fmt: formatter (qbnex fmt)
│   ├── tools/lsp/              # qb-lsp: language server (qbnex lsp)
│   ├── tools/dap/              # qb-dap: debug adapter (qbnex dap)
│   ├── tools/web-pack/         # qb-web-pack: packs a program for the browser (qbnex web)
│   ├── tools/update/           # qb-update: checks for and installs a newer release (qbnex update)
│   ├── tools/net/              # qb-net: checked downloads shared by qbit and qb-update
│   ├── tools/paint/            # Colours of the tools' screens
│   ├── tools/setup/            # qb-setup: the one-file installer qbnex-setup
│   ├── tools/qbit/             # qb-qbit: the package manager qbit (packages such as
│   │                           #   mlkit and arcadebox live in their own repositories)
│   └── web/                    # qb-web: WebAssembly build of the runner
├── docker/                     # Dockerfile, Dockerfile.dev, docker-compose.yml
├── docs/
│   ├── manual/                 # User manual (en, th)
│   ├── dev/                    # Developer reference (QIR, deviations, FFI, 3D API)
│   └── superpowers/plans/      # Design plans of finished work
├── examples/                   # showcase/ (graphics) and stdlib/ (standard library) programs
├── licenses/                   # License texts of QB64 and the third-party components
├── packaging/
│   └── vscode/                 # VS Code extension
├── registry/                   # README, CONTRIBUTING and bot workflows of thirawat27/qbit-registry
├── scripts/                    # setup_win.cmd, setup_lnx.sh, setup_osx.command, selfhost_fixpoint.*,
│                               # native-kit.*, qir_pack.ps1, release.*, reset.cmd,
│                               # qbnex-launcher.sh, corpus_check.ps1, third_party_licenses.py, bench/
├── tests/
│   ├── conformance/            # qbnex-conformance runner + cases/ with golden outputs
│   ├── corpus-local/           # Your own BASIC programs (ignored by git)
│   ├── data/                   # Fonts and images used by tests
│   ├── docs/                   # check_docs.ps1: compiles the BASIC examples of the docs
│   ├── fixtures/               # Programs used by the smoke scripts
│   └── smoke/                  # Smoke and benchmark scripts (*.cmd / *.sh)
├── Cargo.toml                  # Cargo workspace (holds the release version)
├── rust-toolchain.toml         # Pinned Rust version (also used by CI)
├── qb.cmd, qbnex.cmd           # Windows launchers (compiler + fmt/lsp/dap/web/update subcommands)
├── README.md, CHANGELOG.md, CONTRIBUTING.md, SECURITY.md
├── LICENSE, LICENSE-EXCEPTION.txt, NOTICE.txt, TRADEMARKS.md, CLA.md
└── .dockerignore, .gitattributes, .gitignore

# Generated by setup and builds (not source, ignored by git)
# - target/ (cargo output, target/qb-temp*, target/qb-config.ini)
# - qb, qb.exe, qbnex, qb-stage0(.exe)
# - crates/engine/exec/bin/ (the prebuilt runner and the native kit)
# - dist/ (release bundles)
```

### Where a change goes

- **Built-in statements and functions**: `compiler/subs_functions/` (one file per subject), the QIR builtin table in `crates/compiler/ir/src/builtins.rs`, the implementation in `crates/engine/exec/src/rt/` and the runtime crates; the keyword list for the tools in `crates/compiler/syntax`
- **Compiler core**: `compiler/qbnex.bas`, `compiler/passes/`, `compiler/statements/` and `compiler/utilities/` (QIR format: `docs/dev/qir.md`)
- **VM / JIT**: `crates/engine/exec/src/vm.rs` and `vm/`, native code in `crates/engine/jit`
- **Runtime**: `crates/runtime/core`, `crates/runtime/audio`, `crates/runtime/gpu`, `crates/runtime/scene`, `crates/runtime/ext`
- **Editor tools**: `crates/tools/fmt`, `crates/tools/lsp`, `crates/tools/dap`, and `packaging/vscode`
- **Behaviour changes**: a conformance case in `tests/conformance/cases`; an intentional difference from QB64 gets an entry in `docs/dev/deviations.md`; user-visible changes go into `docs/manual` (en and th) and [CHANGELOG.md](CHANGELOG.md)

## Getting Help

- **Questions**: Open a Discussion on GitHub
- **Bugs**: Create an Issue with details
- **Documentation**: Read README and code comments

## Recognition

Contributors will be recognized in:
- Release notes
- Project documentation

Thank you for contributing to QBNex!

