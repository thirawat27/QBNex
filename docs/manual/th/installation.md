# การติดตั้ง

[สารบัญคู่มือ](../README.md) · [English](../en/installation.md)

## แพ็กเกจสำเร็จรูป

รุ่นที่ติด tag จะมีไฟล์ `qbnex_<tag>_win-x64.zip`, `qbnex_<tag>_lnx.tar.gz`
(Linux x86_64), `qbnex_<tag>_lnx-arm64.tar.gz` (Linux บน ARM 64 บิต เช่น Raspberry Pi OS
64 บิต), `qbnex_<tag>_osx.tar.gz` (Mac ที่ใช้ Apple Silicon), `qbnex_<tag>_osx-x64.tar.gz`
(Mac ที่ใช้ Intel) และ `qbnex_<tag>_osx-universal.tar.gz` (Mac ทุกรุ่น) ให้แตกไฟล์ไว้ในโฟลเดอร์ที่เขียนไฟล์ได้ บน
Windows ควรยกเว้นโฟลเดอร์นี้จากการสแกนของโปรแกรมแอนตี้ไวรัส
(โปรแกรมที่คอมไพล์ออกมาเป็นไฟล์ exe ใหม่ ซึ่งตัวสแกนมักจะเข้าไปตรวจ)

รุ่นเดียวกันมีตัวติดตั้งไฟล์เดียวของแต่ละระบบด้วย:
`qbnex_<tag>_win-x64-setup.exe`, `qbnex_<tag>_lnx-setup`,
`qbnex_<tag>_lnx-arm64-setup`, `qbnex_<tag>_osx-setup`, `qbnex_<tag>_osx-x64-setup` และ
`qbnex_<tag>_osx-universal-setup` เปิดแล้วจะมีหน้าต่างติดตั้ง (ข้อความภาษาอังกฤษ) พาไปทีละขั้น:
สัญญาอนุญาต โฟลเดอร์ และงานเพิ่มเติมด้านล่าง แสดงความคืบหน้า และยกเลิกได้ทุกเมื่อ
(ถ้ายกเลิกหรือติดตั้งไม่สำเร็จ ของเดิมจะถูกคืนกลับมา) ติดตั้งให้ผู้ใช้ปัจจุบัน
โดยไม่ต้องใช้สิทธิ์ผู้ดูแลระบบ:

- Windows: ลงที่ `%LOCALAPPDATA%\Programs\QBNex` เพิ่มเข้า PATH เมนู Start และ
  "Apps & features" (ถอนการติดตั้งจากตรงนั้นได้)
- Linux และ macOS: ลงที่ `~/.local/share/qbnex` สร้าง link `qb`, `qbnex`
  ไว้ใน `~/.local/bin` (ถ้าโฟลเดอร์นี้ยังไม่อยู่ใน PATH ให้เพิ่มเอง) และเพิ่มรายการ
  "QBNex Terminal" ในเมนูโปรแกรม (macOS: เป็นสคริปต์ใน `~/Applications`)

งานที่เลือกเพิ่มได้: ทางลัดบนเดสก์ท็อป และเมนู "Compile with QBNex" ของไฟล์ `.bas`
ในตัวจัดการไฟล์ (Windows และ Linux)

ถ้าแสดงหน้าต่างไม่ได้ (ไม่มีจอ, ใช้ผ่าน remote shell) ตัวติดตั้งจะถามในเทอร์มินัลแทน
และ `--console` บังคับให้ถามในเทอร์มินัลเสมอ ส่วน `--gui` บังคับให้เปิดหน้าต่างติดตั้งเสมอ
สำหรับสคริปต์: `qbnex-setup --yes`
ติดตั้งโดยไม่ถาม (`-y`, `/S`, `/SILENT`, `/VERYSILENT` ให้ผลเดียวกัน), `--dir <โฟลเดอร์>`
(หรือ `/DIR=<โฟลเดอร์>`) เลือกที่ติดตั้งเอง, `--no-path` ไม่แก้ PATH, `--no-menu`
ไม่เพิ่มรายการในเมนู, `--desktop` และ `--associate` เปิดงานที่เลือกเพิ่มได้
และ `qbnex-setup --uninstall` (ตัวที่อยู่ในโฟลเดอร์ที่ติดตั้ง) ลบทุกอย่างที่ติดตั้งไป
โดยไม่แตะไฟล์ที่คุณเพิ่มเอง (`--uninstall --yes` ลบโดยไม่ถาม) ส่วน `--version` และ
`--help` พิมพ์เวอร์ชันและ switch ของตัวติดตั้ง

บน macOS และ Linux ไฟล์ตัวติดตั้งที่ดาวน์โหลดมายังไม่มีสิทธิ์รัน ต้องให้สิทธิ์ก่อน:

```sh
chmod +x qbnex_<tag>_osx-setup
./qbnex_<tag>_osx-setup
```

ตัวติดตั้งและ `qb` ยังไม่ได้ลงลายเซ็นดิจิทัล Windows SmartScreen อาจเตือนก่อนเปิดครั้งแรก
ส่วน macOS Gatekeeper จะบล็อกไฟล์ที่ดาวน์โหลดผ่านเบราว์เซอร์ โดยแจ้งว่า Apple ยืนยันไม่ได้ว่าไฟล์
ปลอดมัลแวร์ และไม่มีปุ่มให้เปิดต่อ ให้ตรวจไฟล์กับ `SHA256SUMS.txt` (ด้านล่าง) ก่อน แล้วเลือกทางใดทางหนึ่ง:

- ลบเครื่องหมายไฟล์ดาวน์โหลดด้วย `xattr -d com.apple.quarantine qbnex_<tag>_osx-setup`
- ลองเปิดไฟล์หนึ่งครั้ง แล้วกด "Open Anyway" ใน System Settings > Privacy & Security

แต่ละรุ่นมีไฟล์ `SHA256SUMS.txt` ด้วย ให้รัน
`sha256sum -c SHA256SUMS.txt --ignore-missing` ในโฟลเดอร์ที่มีไฟล์ที่ดาวน์โหลดมาเพื่อตรวจไฟล์

### Scoop (Windows)

```powershell
scoop bucket add thirawat27 https://github.com/thirawat27/scoop-bucket
scoop install thirawat27/qbnex
```

Scoop ติดตั้งรุ่น `win-x64.zip` ไว้ใต้ `~\scoop\apps\qbnex` และใส่ `qb`, `qbnex`, `qbit`, `qb-fmt`,
`qb-lsp` และ `qb-dap` ลงใน PATH อัปเดตด้วย `scoop update qbnex` โดย bucket จะตามรุ่นใหม่เอง
ถอนการติดตั้งด้วย `scoop uninstall qbnex`

### Homebrew (macOS และ Linux)

```sh
brew install thirawat27/tap/qbnex
```

การใช้ชื่อเต็มเป็นการบอก Homebrew ให้เชื่อถือ formula นี้ ถ้า Homebrew (รุ่น 6 ขึ้นไป) ยังปฏิเสธเพราะ
tap ยังไม่ได้รับความเชื่อถือ ให้ trust formula แล้วติดตั้งใหม่:

```sh
brew tap thirawat27/tap
brew trust --formula thirawat27/tap/qbnex
```

Homebrew ติดตั้งรุ่น `osx` (Apple Silicon) หรือ `lnx` (x86_64) และใส่ `qb`, `qbnex`, `qbit`, `qb-fmt`,
`qb-lsp` และ `qb-dap` ลงใน PATH อัปเดตด้วย `brew upgrade qbnex` โดย tap จะตามรุ่นใหม่เอง
ถอนการติดตั้งด้วย `brew uninstall qbnex` ตัว qb สร้างโฟลเดอร์ `target` ไว้ในโฟลเดอร์ของตัวเอง
จึงต้องให้ prefix ของ Homebrew เป็นโฟลเดอร์ที่คุณเขียนได้ (ค่าปริยายเป็นอยู่แล้ว)

### AppImage (Linux)

ดาวน์โหลด `QBNex-<version>-x86_64.AppImage` จากหน้า release ทำให้รันได้ แล้วรันเลย:

```sh
chmod +x QBNex-*-x86_64.AppImage
./QBNex-*-x86_64.AppImage myprogram.bas
```

AppImage แก้ไขไฟล์ข้างในไม่ได้ แต่ qb เขียนไฟล์ระหว่าง build ไว้ข้างตัวเอง ครั้งแรกที่เปิดแต่ละรุ่น
จึงคัดลอก QBNex ไปไว้ที่ `~/.cache/qbnex/appimage-<version>` (และลบชุดของรุ่นเก่าทิ้ง)
`qb update` จะเอาไฟล์ `.AppImage` รุ่นใหม่มาแทนไฟล์เดิม

### Docker

ทุกรุ่นมี image สำหรับ Linux x86_64 และ ARM 64 บิต:

```sh
docker run --rm -v "$(pwd)":/project ghcr.io/thirawat27/qbnex qb myprogram.bas -o myprogram
```

container ทำงานใน `/project` ในชื่อผู้ใช้ `qbnex` (uid 1000) มี tag เป็นเลขรุ่น, สาย
`<major>.<minor>` และ `<major>` และ `latest` ใช้ `docker pull` เพื่อรับรุ่นใหม่ ส่วนโปรแกรมกราฟิก
Docker Compose และการ build image จากซอร์ส ดูที่[หน้า Docker](docker.md)

## อัปเดต

`qb update` ติดตั้งรุ่นล่าสุดทับการติดตั้งที่ทำด้วย `qbnex-setup`
(`qb update --check` แค่ตรวจ ส่วน `qb update --yes` ไม่ถามก่อน) โดยตรวจตัวติดตั้งกับ
`SHA256SUMS.txt` และตรวจลายเซ็นของรายการนั้นก่อนเสมอ ถ้าติดตั้งผ่าน Scoop หรือ Homebrew `qb update` จะสั่งตัวจัดการแพ็กเกจนั้นให้
คือ `scoop update qbnex` (เปิดในหน้าต่างใหม่หลัง qb ปิดแล้ว) หรือ `brew upgrade qbnex`
ส่วน AppImage จะถูกแทนด้วย AppImage ของรุ่นใหม่ ซึ่งตรวจกับ `SHA256SUMS.txt` เช่นกัน
ทุกแบบจะถามก่อน ยกเว้นใส่ `--yes`
หลัง build `qb` จะแจ้งเมื่อมีรุ่นใหม่ (ตรวจไม่เกินวันละ 3 ครั้ง) ปิดได้ด้วย `qb -s:checkupdates=false`
ดู[คำสั่ง](commands.md#qbnex-update-รุ่นใหม่)

## Build จาก source

ทุกระบบปฏิบัติการต้องมี [Rust](https://rustup.rs) (`cargo`)
ตัวคอมไพเลอร์เขียนด้วย BASIC แปลเป็น QIR
(รูปแบบกลางที่เป็นข้อความ) แล้วรันด้วย runner ภาษา Rust ชื่อ `qb-exec`

### Windows

```cmd
git clone https://github.com/thirawat27/QBNex.git
cd QBNex
scripts\setup_win.cmd
```

### Linux

```bash
# Debian/Ubuntu: linker และไลบรารีสำหรับหน้าต่าง
sudo apt-get install gcc libxkbcommon-dev libx11-dev pkg-config
sh scripts/setup_lnx.sh
```

Fedora ใช้ `gcc libxkbcommon-devel libX11-devel
pkgconf-pkg-config` ส่วน Arch ใช้ `gcc libxkbcommon
libx11 pkgconf` โดยแพ็กเกจ `gcc` เป็นตัวที่ให้ linker ของระบบบน Linux

โปรแกรมที่เปิดหน้าต่างต้องมีไลบรารีคีย์บอร์ดของ X11 ตอนรันด้วย คือ
`libxkbcommon-x11-0` บน Debian/Ubuntu และ `libxkbcommon-x11` บน Fedora กับ Arch
(เครื่องที่มี desktop มักมีอยู่แล้ว) ถ้าไม่มี โปรแกรมจะรันโดยไม่มีหน้าต่าง
และแจ้งว่าขาดไลบรารีตัวไหน เสียงเล่นผ่าน `libasound.so.2` ของ ALSA
(`libasound2` บน Debian/Ubuntu และ `alsa-lib` บน Fedora กับ Arch) ซึ่งโหลดตอนโปรแกรมเริ่ม
ถ้าไม่มี โปรแกรมจะรันได้แต่ไม่มีเสียง ส่วนจอยเกมอ่านจาก `/dev/input` โดยไม่ต้องใช้ไลบรารีเพิ่ม

### macOS

```bash
sh scripts/setup_osx.command
```

### สิ่งที่สคริปต์ setup ทำ

1. build runner `qb-exec` (`cargo build --release -p qb-exec --features gpu`) ไว้ที่
   `crates/engine/exec/bin/<os>/` แล้วบีบอัดไว้หลัง launcher `qb-stub`
   (`qb-exec.pack` และ `qb-exec-lite.pack` ที่ไม่มี GPU feature สำหรับโปรแกรม console)
2. แพ็ก `bootstrap/qbnex.qir` (คอมไพเลอร์ที่แปลเป็น QIR ไว้แล้ว) เข้ากับ
   runner ได้เป็นคอมไพเลอร์ stage-0
3. ให้ stage 0 คอมไพล์ `compiler/qbnex.bas` ออกมาเป็น `qb` / `qb.exe` ที่
   root ของ repository แล้วรัน smoke test

`scripts/reset.cmd` (Windows) ลบโฟลเดอร์ build ของคอมไพเลอร์ ค่าตั้ง และ `qb.exe`

โปรแกรมที่คอมไพล์แล้วคือ launcher ที่มี runner บีบอัดอยู่ข้างใน ต่อท้ายด้วย QIR ของโปรแกรมที่บีบอัดแล้ว
จึงไม่ต้องใช้ไฟล์อื่นประกอบ ตอนรันครั้งแรกจะคลาย runner ลงโฟลเดอร์ cache ของผู้ใช้
บน Windows runner ถูกแพ็กเป็นไลบรารี (DLL) ซึ่งทำงานอยู่ในโปรเซสของโปรแกรมเอง

ตัวแปรของสคริปต์ setup: `QBNEX_QB_EXEC` (ใช้ `qb-exec` ที่ build ไว้แล้ว
แทนการ build ใหม่), `QBNEX_RUST_TARGET`, `QBNEX_BOOTSTRAP`,
`QBNEX_QIR_PACK=ir|native`, `QBNEX_STAGE1_ARGS` (switch เพิ่มเติมตอน stage 0
คอมไพล์), `QBNEX_SKIP_SELFHOST=1` (หยุดที่ `qb-stage0`), `QBNEX_KEEP_STAGE0=1`,
`QBNEX_SKIP_PACKAGES=1` (ดู[หัวข้อ Package](#package)), `QBNEX_GPU=0` (runner ที่ไม่มี GPU feature),
`QBNEX_PACK=0` (ไม่บีบอัด runner ทุกโปรแกรมจะมีสำเนา `qb-exec` ทั้งตัว)
และบน Windows `QBNEX_CI=1` (ไม่หยุดรอตอนจบ) ดูหัวไฟล์ของ `scripts/setup_win.cmd` และ
`scripts/setup_lnx.sh`

**Native kit:** `qb --native` ลิงก์โปรแกรมด้วย native kit ถ้าติดตั้ง QBNex ไว้แล้วให้สั่ง
`qb update --native-kit` ถ้าใช้จาก source ให้ build ด้วย `scripts/native-kit.ps1` (Windows)
หรือ `scripts/native-kit.sh` ซึ่งรวม `qb-native` กับ `rust-lld` ของ toolchain Rust ไว้ที่
`target/release/native` (หรือโฟลเดอร์ที่ส่งเป็น argument แรก) kit นี้มี 3D บน GPU เหมือน runner
(ตั้ง `QBNEX_GPU=0` เพื่อ build แบบไม่มี) แล้วคัดลอกไปไว้ที่
`crates/engine/exec/bin/<os>/native/` ดู[คำสั่ง](commands.md#executable-แบบ-native---native)

### ไฟล์ที่ได้

| ไฟล์ | คืออะไร |
| --- | --- |
| `qb` / `qb.exe` | ตัวคอมไพเลอร์ และรันคำสั่งย่อย `fmt`, `lsp`, `dap`, `web`, `update` ได้ด้วย (ดู[คำสั่ง](commands.md)) |
| `qbnex` (Linux/macOS), `qbnex.cmd` (Windows) | คอมไพเลอร์ตัวเดียวกันภายใต้ชื่อผลิตภัณฑ์ รับคำสั่งย่อยชุดเดียวกัน |
| `qb.cmd` | wrapper บน Windows ที่ส่งอาร์กิวเมนต์ต่อให้ `qb.exe` |

### เครื่องมือสำหรับนักพัฒนา (ไม่บังคับ)

formatter, language server และ debugger เป็นโปรแกรม Rust แยกต่างหาก

```bash
cargo build --release -p qb-fmt -p qb-lsp -p qb-dap
```

`qbnex fmt|lsp|dap` จะหาโปรแกรมเหล่านี้ข้างสคริปต์ก่อน แล้วจึงหาใน
`target/release` หรือ `target/debug` ของ checkout แล้วค่อยหาใน `PATH`

### Package

สคริปต์ setup build `qbit` [ตัวจัดการ package](packages.md) ไว้ข้าง `qb` ด้วย และติดตั้ง package `mlkit` กับ `dataframe` จาก registry ลงที่เก็บ package ของผู้ใช้เมื่อทำได้ `QBNEX_SKIP_PACKAGES=1` ข้ามขั้นนี้ ส่วนรุ่น release มี `qbit` อยู่ข้าง `qb` แล้ว `qbit install mlkit` ติดตั้งโมดูล AI

### Docker

```bash
docker build -f docker/Dockerfile -t qbnex .
docker run --rm -v "$(pwd)":/project qbnex qb yourfile.bas -o yourfile
```

## ตรวจว่าติดตั้งได้

```bash
qb --version
qb hello.bas        # ได้ hello.exe (Windows) หรือ hello ในโฟลเดอร์ QBNex
```

ถ้าไม่ใส่ `-o` ไฟล์ผลลัพธ์จะไปอยู่ข้างไฟล์ source (ดู[คำสั่ง](commands.md))

หมายเหตุเรื่องแพลตฟอร์ม: build บน Windows ผ่านการทดสอบมากที่สุด ส่วนบน
Linux และ macOS build และทดสอบใน CI (GitHub Actions) และ 3.0.0 เคยลองด้วยมือบน
macOS 26 (Apple Silicon) แล้ว
