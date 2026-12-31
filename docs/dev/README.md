# Developer reference

How to build, test and change QBNex: [CONTRIBUTING.md](../../CONTRIBUTING.md).
User documentation: [docs/manual](../manual/README.md).

| Document | Contents |
| --- | --- |
| [pipeline.md](pipeline.md) | How a program is compiled, packaged and started, step by step; sizes and speed; how the compiler builds itself. |
| [qir.md](qir.md) | The QIR text format: types, instructions, the builtin table (mostly in Thai). The crate `crates/compiler/ir` is normative where they differ. |
| [deviations.md](deviations.md) | Legacy defects that QBNex fixed and intentional deviations from QB64, with the conformance cases that check them. |
| [ffi-float80.md](ffi-float80.md) | `DECLARE LIBRARY` calls (`crates/engine/ffi`) and the software 80-bit `_FLOAT` (`crates/runtime/float80`). |
| [web-update-setup.md](web-update-setup.md) | Shared contract for the production web build (`qb web`, file system in the browser), `qb update`, and the setup window redesign. |
| [3d-api.md](3d-api.md) | Design and implementation notes of the high-level 3D API (`_MESH`, `_CAMERA`, `_LIGHT`, `_SHADER`), in Thai. |

## Pipeline

```
program.bas --(compiler/qbnex.bas, run as qb.exe)--> program.qir
program.qir --appended to a copy of qb-exec--------> program.exe
program.exe: qb-exec loads its own QIR -> VM (crates/engine/exec)
             hot functions -> Cranelift JIT (crates/engine/jit)
             runtime calls -> qb-runtime, qb-audio, qb-ext, qb-gpu, qb-scene (crates/runtime/*)
```

The compiler is BASIC and is compiled by itself. `bootstrap/qbnex.qir` is that compiler
already in QIR; the setup scripts pack it into `qb-exec` (stage 0), which compiles
`compiler/qbnex.bas` into `qb`. `scripts/selfhost_fixpoint.*` checks that the next two
generations produce the same QIR and that it equals `bootstrap/qbnex.qir`.
