# {{name}}

{{description}}

A package for [QBNex](https://github.com/thirawat27/QBNex). Use it in a program with:

```basic
'$IMPORT:'{{module}}'
```

## Install

```
qbit install {{name}}
```

In a project folder (one with `qbnex.toml`; `qbit init` makes one), this also records the
package in `qbnex.toml` and pins its version in `qbnex.lock`.

## Try it

{{try_it}}

## Files

| file | what it is |
|---|---|
| `package.toml` | the package: name, version, the modules `$IMPORT` finds, {{libs_row}}what it needs |
| `bas/{{name}}.bas` | the module |
| `examples/hello.bas` | an example program |
{{native_rows}}| `.github/workflows/release.yml` | makes the release zips when a `v*` tag is pushed |

## Publish

1. Set `repository` in `package.toml` to this repository, and push it to GitHub.
2. Raise `version` in `package.toml`, commit, and push a tag with the same version:
   `git tag v0.1.0 && git push origin v0.1.0`. The release workflow makes
   {{zips}} and attaches them to the GitHub release of the tag.
3. The first time only: add the package to the registry with a pull request to
   [thirawat27/qbit-registry](https://github.com/thirawat27/qbit-registry) that adds one
   file, `sources/{{name}}.txt`, holding this repository as `owner/repo`. The registry's
   bot checks the release zips and lists them; from then on every new release is picked
   up by the bot, with no pull request.

Check a zip before you publish it with `qbit pack .` (it prints the zip's SHA-256 and the
registry entry the bot will write).
