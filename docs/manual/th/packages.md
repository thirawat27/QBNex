# Package และ qbit

[สารบัญคู่มือ](../README.md) · [English](../en/packages.md)

[ไลบรารีมาตรฐาน](stdlib.md) มากับคอมไพเลอร์ ส่วนอย่างอื่นเป็น **package** คือโมดูล
BASIC และ (สำหรับ package ส่วนใหญ่) ไลบรารี native ของแต่ละระบบ ติดตั้งด้วย
**`qbit`** ตัวจัดการ package (เป็นคำสั่งแยกที่อยู่ข้าง `qb` แบบเดียวกับ pip ที่อยู่ข้าง
python) โมดูล AI, `dataframe`, `formkit` (หน้าต่างและปุ่มต่างๆ), `arcadebox` (เกม 2 มิติ)
และ `tuplewood` (ฐานข้อมูล SQL) เป็น package:

| Package | โมดูล |
| --- | --- |
| [`mlkit`](https://github.com/thirawat27/mlkit) | `tensor`, `nn`, `ml`, `onnx`, `vision`, `llm`, `ai`, `dfai` |
| [`dataframe`](https://github.com/thirawat27/dataframe) | `dataframe` |
| [`formkit`](https://github.com/thirawat27/formkit) | `formkit` |
| [`arcadebox`](https://github.com/thirawat27/arcadebox) | `arcadebox` |
| [`tuplewood`](https://github.com/thirawat27/tuplewood) | `db` |

```text
qbit install mlkit dataframe
```

จากนั้นโปรแกรม import โมดูลของ package แบบเดียวกับไลบรารีมาตรฐาน:

<!-- docs-test: package mlkit -->
```basic
'$IMPORT:'tensor'
'$IMPORT:'dataframe'
```

เมื่อโปรแกรม import โมดูลของ package แล้ว `qb` จะคัดลอกไลบรารีของ package
(`qb_mlkit.dll`, `libqb_mlkit.so`, `libqb_mlkit.dylib`) ไปวางข้างโปรแกรมที่ build ต้องแจกไฟล์นี้
ไปพร้อมโปรแกรมด้วย ถ้า import โมดูลของ package ที่ยังไม่ได้ติดตั้ง การ build จะหยุดและบอก
คำสั่งที่ใช้ติดตั้ง:

```text
Module 'tensor' is in the 'mlkit' package, which is not installed: run qbit install mlkit
```

## คำสั่ง

| คำสั่ง | ทำอะไร |
| --- | --- |
| `qbit install <ชื่อ>[@ช่วงเวอร์ชัน] ...` | ติดตั้งจาก registry พร้อม package ที่ต้องใช้ด้วย ช่วงเวอร์ชันเขียนแบบ npm: `mlkit@^2`, `mlkit@2.x.x`, `mlkit@>=2 <3` |
| `qbit install <ไฟล์.zip หรือโฟลเดอร์>` | ติดตั้ง package จากเครื่องนี้ เขียนโฟลเดอร์เป็น path (`./mylib`) เพราะชื่อเปล่าๆ หมายถึง package ใน registry เสมอ package ที่มาจากเครื่องนี้จะใช้เวอร์ชันที่ติดตั้งไว้ต่อไป `qbit update` และการติดตั้งตัวอื่นจะไม่สลับไปใช้ package ชื่อเดียวกันใน registry และจะบอกให้ทราบ ถ้าต้องการสลับให้ใช้ `qbit install <ชื่อ>` |
| `qbit install` | ในโปรเจกต์: ติดตั้งตรงตามที่ `qbnex.lock` ระบุ (หรือเลือกเวอร์ชันตาม `qbnex.toml` แล้วเขียน lock) |
| `qbit remove <ชื่อ>[@เวอร์ชัน]` | ถอน package หรือถอนเฉพาะเวอร์ชันนั้น จะไม่ยอมถ้า package อื่นที่ติดตั้งยังต้องใช้ (`--force`) |
| `qbit list` | package ที่ติดตั้งไว้ และเวอร์ชันที่โปรเจกต์ล็อกไว้ |
| `qbit update [ชื่อ]` | อัปเดตเป็นเวอร์ชันใหม่ (ในโปรเจกต์: ภายในช่วงของ `qbnex.toml`) เวอร์ชันที่ไม่เปลี่ยนต้องยังเป็นไฟล์เดิมตาม `qbnex.lock` ถ้าไฟล์เปลี่ยนไป ให้ระบุชื่อ package เพื่อยอมรับ |
| `qbit search <คำ>`, `qbit info <ชื่อ>` | ค้น package ใน registry และดูเวอร์ชันกับรายละเอียด |
| `qbit init` | สร้าง `qbnex.toml` ให้โปรเจกต์ในโฟลเดอร์นี้ |
| `qbit new <ชื่อ> [--native]` | สร้าง package ใหม่ที่พร้อมเผยแพร่ |
| `qbit pack <โฟลเดอร์>` | ทำไฟล์ zip ของ package และข้อมูลสำหรับ registry |
| `qbit where` | บอกโฟลเดอร์ที่เก็บ package |
| `qbit self check` | ดูว่ามี qbit รุ่นใหม่ไหม (exit code 10 เมื่อมี) |
| `qb update` | อัปเดต QBNex พร้อม qbit ที่มาด้วยกัน |
| `qbit self update` | อัปเดต qbit ที่ติดตั้งแยกโดยไม่มี QBNex |

ตัวเลือกที่ใช้ได้ทุกคำสั่ง: `--store <โฟลเดอร์>`, `--registry <url หรือโฟลเดอร์>`,
`--offline` (ใช้เฉพาะที่ติดตั้งแล้วและสำเนา registry ที่เก็บไว้ ไม่ดาวน์โหลดอะไรเลย
และ `qbit self` จะไม่ทำงาน), `-q`, `-y`
ส่วน `qbit <คำสั่ง> --help` อธิบายแต่ละคำสั่ง

วันละครั้ง หลังจบคำสั่ง qbit จะบอกเมื่อมี qbit รุ่นใหม่ การตรวจทำเบื้องหลัง คำสั่งจึงไม่ต้องรอเน็ต
ปิดได้ด้วย `QBIT_NO_UPDATE_CHECK=1` และจะไม่ตรวจเมื่อรันใน CI

## ที่เก็บ package

แต่ละเวอร์ชันถูกเก็บครั้งเดียวในที่เก็บเดียวของผู้ใช้ และใช้ร่วมกันทุกโปรเจกต์ ไม่ต้องใช้สิทธิ์ผู้ดูแลระบบ

| ระบบ | ที่เก็บ |
| --- | --- |
| Windows | `%LOCALAPPDATA%\QBNex\packages` |
| Linux | `$XDG_DATA_HOME/qbnex/packages` ถ้าไม่มีใช้ `~/.local/share/qbnex/packages` |
| macOS | `~/Library/Application Support/QBNex/packages` |

`QBNEX_PACKAGES` (หรือ `--store`) ย้ายที่เก็บไปที่อื่นได้ และ `qb` อ่านตัวแปรเดียวกัน
ถ้าไม่มีโปรเจกต์ `qb` ใช้เวอร์ชันใหม่สุดที่ติดตั้งไว้ของแต่ละ package
(ใช้ pre-release เฉพาะเมื่อไม่มีเวอร์ชันอื่นติดตั้งอยู่) package ที่ใช้ร่วมกันสองตัว
จะมีโมดูลชื่อเดียวกันไม่ได้ การ build จะหยุดและบอกชื่อทั้งสอง

## โปรเจกต์: qbnex.toml และ qbnex.lock

โปรเจกต์ล็อกเวอร์ชันที่เขียนไว้ใช้ จึง build ได้เหมือนเดิมทุกเครื่องและทุกวัน:

```text
qbit init
qbit install mlkit@^2
```

`qbnex.toml` บอกว่าโปรเจกต์ต้องใช้อะไร (แก้เองได้):

```toml
[project]
name = "mygame"
version = "0.1.0"

[dependencies]
mlkit = "^2"
```

`qbnex.lock` เขียนโดย qbit: เวอร์ชันที่แน่นอนของทุก package รวม package ที่มันต้องใช้
และ SHA-256 ของแต่ละไฟล์ ควรเก็บทั้งสองไฟล์ไว้ใน version control บนเครื่องอื่นรัน
`qbit install` ในโฟลเดอร์โปรเจกต์ก็จะได้ตรงตาม lock `qb` หา lock ในโฟลเดอร์ของไฟล์ต้นฉบับ
หรือโฟลเดอร์ที่อยู่เหนือขึ้นไป จนถึงโฟลเดอร์แรกที่มี `qbnex.toml` และใช้เวอร์ชันที่ lock ระบุ ถ้าเวอร์ชันนั้นยังไม่ได้ติดตั้ง
การ build จะหยุดและบอกให้ทราบ

## Registry

Registry คือ GitHub repository
[`thirawat27/qbit-registry`](https://github.com/thirawat27/qbit-registry):
มีไฟล์ index หนึ่งไฟล์ต่อ package บอกทุกเวอร์ชัน ไฟล์ และ SHA-256 ส่วนไฟล์ของ package
คือ release asset ใน repository ของ package นั้นเอง qbit ดาวน์โหลดผ่าน HTTPS
และจะไม่ติดตั้งไฟล์ที่ขนาดหรือ SHA-256 ไม่ตรงกับ index qbit เก็บสำเนา index ที่อ่านไว้
`--offline` และตอนเน็ตหลุดจึงยังใช้ได้ `QBNEX_REGISTRY` (หรือ `--registry`) ชี้ไป
registry อื่นได้ ทั้งที่อยู่ `https://` หรือโฟลเดอร์

## สร้าง package

```text
qbit new mylib            package ที่มีแต่โมดูล BASIC
qbit new mylib --native   มีไลบรารี Rust (cdylib) ด้วย
```

ทั้งสองแบบสร้าง `package.toml`, `bas/mylib.bas`, ตัวอย่าง, README และ workflow
สำหรับออก release `.github/workflows/release.yml`

`package.toml` บอกรายละเอียดของ package:

```toml
[package]
name = "mylib"
version = "0.1.0"
description = "ทำอะไร"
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

`version` เป็นตัวเลขสามตัว จะต่อท้ายด้วยส่วน pre-release ก็ได้ (`1.2.0-beta.1`) แต่ใส่
build metadata (`1.2.0+5`) ไม่ได้ เพราะไม่ถูกนับเวลาเทียบเวอร์ชัน

โมดูลเรียกไลบรารีของตัวเองด้วย `DECLARE DYNAMIC LIBRARY "qb_mylib"` ลองใช้ก่อนเผยแพร่
(package แบบ `--native` ต้อง build ไลบรารีก่อน README ของมันบอกวิธี):

```text
qbit install .
qb examples/hello.bas
```

การเผยแพร่คือ push tag (`v0.1.0`) แล้ว workflow จะ build package ทุกระบบและแนบ
`mylib-0.1.0-<os>-<arch>.zip` เข้า release (package ที่ไม่มี `[libs]` ได้ไฟล์เดียวคือ
`mylib-0.1.0-any.zip`) จากนั้นเปิด pull request ที่ registry เพิ่มไฟล์
`sources/mylib.txt` ที่มีบรรทัดเดียวคือ repository ของคุณ (`you/mylib`) บอตของ registry
จะดาวน์โหลดและตรวจทุก zip ติดตั้งทดลองบน Windows, Linux และ macOS แล้วคอมเมนต์ผลใน
pull request เมื่อ merge แล้วบอตจะเพิ่มทุก release ใหม่เข้า index เอง หลังจากนั้นการเผยแพร่
มีแค่ push tag
