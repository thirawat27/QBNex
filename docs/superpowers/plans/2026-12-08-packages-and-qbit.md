# Package และตัวจัดการ package `qbit`

เจ้าของตัดสินใจ (2026-12-08): ทำแบบ Python — ของเสริมออกจากแกนหลักเป็น package ติดตั้งแยก, ใช้คำว่า package (ไม่ใช่ plugin), ตัวจัดการชื่อ `qbit` หลักการแบบ pip/npm, เก็บที่เดียวแบบมีหลายเวอร์ชันในโฟลเดอร์ของผู้ใช้ + ล็อกเวอร์ชันต่อโปรเจกต์ได้ (แบบ Cargo/pnpm), แต่ละ package build แยกได้เพื่อย้ายไป repo ของตัวเองทีหลัง

## 
สถานะ (2026-12-08): ทำครบแล้ว คอมไพเลอร์หาโมดูลและไลบรารีจาก store/lock, `qb-exec` ไม่ลิงก์ `qb-ml`, package `ai` และ `dataframe` (dataframe ไม่ผูก tensor อีก แลกตัวเลขกับ tensor เป็นข้อความผ่านโมดูล `dfai`), `qbit` (crates/tools/qbit) พร้อม registry บน GitHub (โฟลเดอร์ `registry/` คือเนื้อหาของ repo `thirawat27/qbit-registry` และบอตใน `.github/workflows`), `qbit new`, `qbit self update`, setup ติดตั้ง package ของ checkout ลง store, release ทำ zip ของ qbit และ package, คู่มือ `packages.md` ต่อมา (วันเดียวกัน): package `ai` เปลี่ยนชื่อเป็น `mlkit` และแยก `mlkit` (รวม `qb-ml`) กับ `dataframe` ไปเป็น repo ของตัวเอง (`thirawat27/mlkit`, `thirawat27/dataframe`) พร้อม CI, release, เทสต์โปรแกรมและตัวอย่าง setup ติดตั้งจาก registry แทน ยังไม่ได้ทำ: backtracking ใน resolver, `qbit publish`สิ่งที่ออกจากแกนหลัก

| package | เนื้อหา | ไลบรารี native |
|---|---|---|
| `ai` | tensor, nn, ml (classic), onnx, vision, llm, ai (bot ในเครื่อง, bot ผ่าน API, ดาวน์โหลดโมเดล) — ทั้ง crate `qb-ml` รวม GPU (wgpu) | `qb_ai` |
| `dataframe` | ตารางข้อมูลแบบ pandas | `qb_dataframe` |

แกนหลักเหลือ json, http, url, csv, regex, zip, hash, datetime, path, strings, utf8, collections, sys ฯลฯ และ `qb-ext` (http, zip, hash, chat ผ่าน API, hub ดาวน์โหลด) ที่ `ai.bas` ยังเรียกผ่านตารางในตัวได้

dataframe กับ tensor แปลงหากันได้แบบ pandas↔numpy: `DF_ToTensor`/`DF_FromTensor` อยู่ใน package `ai` (module `dfai` ที่ import ทั้งสองฝั่ง) ส่งข้อมูลผ่านข้อความตัวเลข จึงไม่มี handle ข้าม DLL

## ที่เก็บ (store)

ที่เดียวต่อผู้ใช้ ไม่ต้องใช้สิทธิ์ admin, หลายเวอร์ชันอยู่ด้วยกันได้, ดาวน์โหลดครั้งเดียวใช้ทุกโปรเจกต์

| ระบบ | ที่เก็บ |
|---|---|
| Windows | `%LOCALAPPDATA%\QBNex\packages` |
| Linux | `$XDG_DATA_HOME/qbnex/packages` (ไม่มีก็ `~/.local/share/qbnex/packages`) |
| macOS | `~/Library/Application Support/QBNex/packages` |
| ทุกระบบ | `QBNEX_PACKAGES` ถ้าตั้งไว้ |

```
<store>/
  current.txt                 บรรทัดละ name<TAB>version: เวอร์ชันที่ใช้เมื่อโปรเจกต์ไม่มี lock (ล่าสุดที่ติดตั้ง)
  <name>/<version>/
    package.toml
    bas/<module>.bas
    lib/<os>-<arch>/qb_<name>.dll | libqb_<name>.so | libqb_<name>.dylib
    index.txt                 qbit เขียนตอนติดตั้ง (เฉพาะแพลตฟอร์มนี้):
                              module<TAB>tensor<TAB>bas/tensor.bas
                              lib<TAB>lib/windows-x64/qb_ai.dll
```

`os`: `windows`, `linux`, `macos`; `arch`: `x64`, `arm64`

## package.toml

```toml
[package]
name = "ai"
version = "2.1.0"
description = "Tensors, neural networks, ONNX, vision and language models"
license = "MIT"
qbnex = ">=2.0.0"          # รุ่นของ QBNex ที่ใช้ได้
abi = 1                    # รุ่นข้อตกลงระหว่าง package กับ QBNex

[modules]                  # ชื่อที่ $IMPORT ใช้ได้
tensor = "bas/tensor.bas"

[libs]                     # ไลบรารี native ต่อแพลตฟอร์ม (ไม่มีก็ได้)
windows-x64 = ["lib/windows-x64/qb_ai.dll"]
linux-x64 = ["lib/linux-x64/libqb_ai.so"]

[dependencies]
dataframe = "^2.0"
```

## โปรเจกต์ (ไม่บังคับ)

- `qbnex.toml`: `[dependencies]` ชื่อ = ช่วงเวอร์ชัน
- `qbnex.lock` (qbit เขียน): ทุก package ที่ใช้รวม dependency พร้อมเวอร์ชันและ SHA-256
  ```
  # qbnex.lock, written by qbit
  [[package]]
  name = "ai"
  version = "2.1.0"
  sha256 = "..."
  ```

## คอมไพเลอร์ (`compiler/utilities/imports.bas`, `ir_emit.bas`)

1. package ที่ใช้งาน: หา `qbnex.lock` จากโฟลเดอร์ของไฟล์ต้นฉบับขึ้นไปจนถึงราก — เจอก็ใช้เวอร์ชันในนั้น ไม่เจอก็ใช้ `current.txt`
2. `$IMPORT:'x'` หา `compiler/stdlib/x.bas` ก่อน ไม่เจอจึงหาใน `index.txt` ของ package ที่ใช้งาน
3. ไม่เจอ แต่เป็นชื่อของ package ทางการ (tensor/nn/ml/onnx/vision/llm/ai/dfai → `ai`, dataframe → `dataframe`) ให้ error บอก `qbit install ai`; lock อ้างเวอร์ชันที่ไม่ได้ติดตั้งให้ error บอก `qbit install`
4. module ของ package ประกาศ `DECLARE DYNAMIC LIBRARY "qb_ai"` — ตอนสร้าง .exe คอมไพเลอร์คัดลอกไลบรารีใน `index.txt` ของ package ที่โปรแกรมใช้ไปวางข้าง .exe (VM หาในโฟลเดอร์ของ exe ก่อนอยู่แล้ว) ทั้ง `qb x.bas` และ `qb run`
5. `IrUsesGpu%` เลิกดูคำว่า `qb_ml_`

## VM / runner

- `qb-exec` เลิกพึ่ง `qb-ml`; `exec/build.rs` สร้างตารางจาก `qb-ext` อย่างเดียว; feature `gpu` เหลือของ `qb-runtime`
- `qb-native` และ `qb-web` เล็กลงตาม

## crate ของ package

- `packages/ai` → crate `qb-ai` (`cdylib`) พึ่ง `qb-ml` export `qb_ml_*` ทั้งหมด (ยกเว้น dataframe)
- `packages/dataframe` → crate `qb-dataframe` (`cdylib`) — โค้ด frame ย้ายออกจาก `qb-ml`
- โฟลเดอร์ `packages/<name>/` ใน repo คือ package ต้นทาง: `package.toml`, `bas/`, `Cargo.toml`, `src/`
- setup (dev) build แล้ว `qbit install packages/<name>` ลง store ให้ conformance และตัวอย่างใช้ได้

## `qbit` (crate `crates/tools/qbit`, ไฟล์ `qbit`/`qbit.exe` ข้าง `qb`)

| คำสั่ง | ทำอะไร |
|---|---|
| `qbit install <name>[@range] ...` | ติดตั้งจาก registry พร้อม dependency; ในโปรเจกต์ที่มี `qbnex.toml` เพิ่มเข้า `[dependencies]` และเขียน lock |
| `qbit install <file.zip \| folder>` | ติดตั้งจากไฟล์/โฟลเดอร์ในเครื่อง |
| `qbit install` | ในโปรเจกต์: ติดตั้งตาม `qbnex.lock` (ไม่มีก็แก้ช่วงเวอร์ชันแล้วเขียน lock) |
| `qbit remove <name>[@version]` | ถอน (ปฏิเสธถ้าตัวอื่นยังต้องใช้ เว้นแต่ `--force`) |
| `qbit list` | ที่ติดตั้งและเวอร์ชันที่ใช้อยู่ |
| `qbit update [name]` | อัปเดตตามช่วงเวอร์ชัน |
| `qbit search <word>`, `qbit info <name>` | ค้น/ดูใน registry |
| `qbit init` | สร้าง `qbnex.toml` |
| `qbit pack <folder>` | ทำ zip + SHA-256 สำหรับเผยแพร่ และพิมพ์รายการสำหรับ index |
| `qbit where` | บอกที่เก็บ |

- registry: `qbit-index.json` ค่าเริ่มต้นคือ asset ของ GitHub release ล่าสุดของ QBNex; เปลี่ยนด้วย `--registry` หรือ `QBNEX_REGISTRY` (https หรือไฟล์/โฟลเดอร์ในเครื่อง)
- semver แบบ npm (`^`, `~`, `>=`, `<`, `*`, `=`, ช่วงหลายเงื่อนไข) เลือกรุ่นสูงสุดที่เข้ากับทุกช่วง; ตรวจ `qbnex` และ `abi` กับ QBNex ที่ติดตั้ง
- https อย่างเดียว ตรวจ SHA-256 ทุกไฟล์, แตก zip ลงโฟลเดอร์ชั่วคราว (กัน path หลุด) แล้วเปลี่ยนชื่อทีเดียว; ล็อก `<store>/.qbit.lock` กันสองคำสั่งชนกัน

## ตัวติดตั้ง, release, เอกสาร

- bundle/installer: ไม่มี AI/dataframe ใน `compiler/stdlib`, เพิ่ม `qbit`; release สร้าง zip ของแต่ละ package ต่อแพลตฟอร์ม + `qbit-index.json`
- LSP: `gen-library.ps1` อ่าน `packages/*/bas` ด้วย ป้ายบอก package
- คู่มือ en/th: หมวด AI/dataframe บอก `qbit install`, หน้าใหม่ `packages.md`
- CI: เทสต์ `qb-ml`, `qb-ai`, `qbit`

## สถานะ

- ออกแบบ: เสร็จ (ฉบับนี้)
