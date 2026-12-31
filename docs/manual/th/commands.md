# คำสั่ง `qb` / `qbnex`

[สารบัญคู่มือ](../README.md) · [English](../en/commands.md)

`qb` กับ `qbnex` คือคอมไพเลอร์ตัวเดียวกัน และทั้งสองตัวรันเครื่องมือสำหรับ
นักพัฒนาได้ด้วย (`qb fmt`, `qb lsp`, `qb dap`, `qb web`, `qb update`)

## คอมไพล์

```bash
qb hello.bas                  # ได้ hello.exe บน Windows หรือ ./hello บนระบบอื่น
qb hello.bas -o tools/hi.exe  # กำหนดไฟล์ผลลัพธ์เอง
qb hello.bas -w               # แสดงคำเตือนด้วย
qb run hello.bas              # คอมไพล์แล้วรันโปรแกรมต่อเลย
qb run hello.bas -- a b       # ... โดยให้ COMMAND$ = "a b"
qb hello.bas -wq              # รวม switch ตัวอักษรเดียวได้: -w -q
```

ถ้าพิมพ์ switch หรือชื่อไฟล์ผิด จะมีบรรทัด "Did you mean" บอกตัวที่ใกล้ที่สุด
และถ้าพิมพ์ `qb help` หรือ `qb install` จะบอกคำสั่งที่ใช้แทน
หน้าจอ build จะแสดงบรรทัด Options บอก switch ที่รับไป และหลัง build เสร็จจะมี
บรรทัด "Run it" บอกคำสั่งที่ใช้รันโปรแกรม

ถ้าไม่ใส่ `-o` ไฟล์ executable จะไปอยู่ข้างไฟล์ source path ของ source แบบ
relative จะนับจากโฟลเดอร์ปัจจุบัน

| Switch | ความหมาย |
| --- | --- |
| `<file>` | ไฟล์ source (UTF-8 หรือไบต์ CP437 แบบที่ QBasic บันทึกไว้) |
| `-o <file>` | ไฟล์ executable ที่ต้องการ บน macOS ถ้าชื่อลงท้ายด้วย `.app` จะสร้าง app bundle ถ้าชื่อลงท้ายด้วย `.qir` จะเขียน QIR text ของโปรแกรมแทน (สิ่งที่ [qb-web](../../../crates/web/README.md) ใช้รัน) |
| `--emit-ir` | เขียน QIR text แทน executable (`-o x.exe` จะกลายเป็น `x.qir`) |
| `--native` | ลิงก์โปรแกรมเป็น executable ปกติที่เป็น machine code (ดู[หัวข้อ native](#executable-แบบ-native---native)) |
| `--desktop-file` | Linux: เขียน `<name>.desktop` (และไอคอนจาก `$EXEICON` เป็น `<name>.png`) ไว้ข้างโปรแกรมด้วย |
| `run <file>`, `--run` | รันโปรแกรมหลัง build ผ่าน จากโฟลเดอร์ปัจจุบัน แล้ว qb จบด้วย exit code ของโปรแกรม ข้อความของ qb เอง (banner, diagnostic, "Running", "Program ended") ออกทาง stderr ดังนั้น `qb run app.bas > out.txt` จะได้แต่ output ของโปรแกรม |
| `-- <args>` | อาร์กิวเมนต์ของโปรแกรม (`COMMAND$`) และรันโปรแกรมหลัง build |
| `--output`, `--quiet`, `--warnings`, `--no-color`, `--explicit`, `--werror` | ชื่อยาวของ `-o`, `-q`, `-w`, `-m`, `-e`, `-Werror` |
| `-w` | แสดงคำเตือน และบอกจำนวนคำเตือนตอนจบ (ถ้าไม่ใส่ `-w` จะบอกว่ามีคำเตือนที่ไม่ได้แสดงกี่ข้อ) |
| `-Werror`, `--warnings-as-errors` | ถือว่าคำเตือนเป็น error (exit code 1) |
| `-q` | โหมดเงียบ: ไม่มี banner และ progress (ยังแสดงคำเตือนและ error) |
| `-m` | ข้อความของคอมไพเลอร์ไม่มีสี |
| `-k`, `--compact-errors` | diagnostic แบบสั้น (ค่าเริ่มต้นคือแบบละเอียด) |
| `-d`, `--verbose-errors` | diagnostic แบบละเอียด พร้อมบรรทัด source สองบรรทัดก่อนและหลังจุดที่มีปัญหา |
| `-e` | เปิด `OPTION _EXPLICIT` สำหรับการคอมไพล์ครั้งนี้ |
| `-s[:setting=true/false]` | ดูหรือแก้ค่าตั้งของคอมไพเลอร์ (`ignorewarnings`, `checkupdates` ซึ่งเปิดไว้เป็นค่าเริ่มต้น ดู [`qbnex update`](#qbnex-update-รุ่นใหม่) ส่วน `debuginfo` ยังรับอยู่แต่ไม่มีผล) `-s` อย่างเดียวจะแสดงทุกค่าพร้อมตำแหน่งไฟล์ค่าตั้ง |
| `-h`, `--help` · `-v`, `--version` · `-i`, `--info`, `--about` · `-g`, `--examples` | วิธีใช้; เวอร์ชัน (บรรทัดเดียว); ข้อมูลโปรเจกต์ (โฟลเดอร์ ไฟล์ค่าตั้ง แพลตฟอร์ม license); ตัวอย่างพร้อมคำอธิบาย ใช้แบบ Windows อย่าง `/?`, `/help` และ `/version` ได้ด้วย |

exit code 0 แปลว่าคอมไพล์ผ่าน (ถ้าใช้ `--run` จะเป็น exit code ของโปรแกรม) diagnostic จะบอกชื่อไฟล์ บรรทัด คอลัมน์ และ
ยกบรรทัด source ที่มีปัญหามาให้ดู

### ค่าตั้งของคอมไพเลอร์

`qb -s` อ่านและเขียน `target/qb-config.ini` ในโฟลเดอร์ QBNex:

| ค่าตั้ง | switch `-s` | ค่าเริ่มต้น | ความหมาย |
| --- | --- | --- | --- |
| `DebugInfo` | `-s:debuginfo=true/false` | `false` | รับไว้เพื่อสคริปต์เก่า ไม่มีผล |
| `IgnoreWarnings` | `-s:ignorewarnings=true/false` | `false` | ซ่อนคำเตือนแม้ใช้ `-w` หรือ `-Werror` |
| `CheckUpdates` | `-s:checkupdates=true/false` | `true` | ตรวจหารุ่นใหม่วันละ 3 ครั้งแล้วแจ้ง |

```bash
qb -s                          # show the settings
qb -s:ignorewarnings           # show one setting
qb -s:ignorewarnings=true      # change it
```

```ini
[COMPILER SETTINGS]
IgnoreWarnings=False
CheckUpdates=True
DebugInfo=False 'Managed by qbnex -s
```

## รันโปรแกรม

รัน executable ที่ build ได้ เช่น `hello.exe` หรือ `./hello`

- ถ้าเกิด runtime error ที่ไม่ได้ดักไว้ระหว่างรันใน console แบบโต้ตอบ
  จะขึ้นกล่องข้อความ "Unhandled Error #n ... Continue?" แบบเดิม แต่ถ้า
  output ถูก redirect หรือตั้ง `QBNEX_NO_ERROR_DIALOG=1` ไว้ จะพิมพ์หนึ่ง
  บรรทัดออกทาง stderr แล้วจบโปรแกรมด้วย exit code 1 แทน สคริปต์และ CI
  ควรตั้งตัวแปรนี้
- `qb run file.bas` (รันบน VM โดยไม่เขียนไฟล์ executable) อยู่ในสถานะ
  **วางแผนไว้**

## โปรแกรมถูก build อย่างไร

คอมไพเลอร์จะเขียน QIR (ภาษากลางของ QBNex, `docs/dev/qir.md`)
แล้วบีบอัดต่อท้าย launcher ที่มี runner ภาษา Rust ซึ่ง build ไว้แล้วบีบอัดอยู่ข้างใน
(`crates/engine/exec/bin/<os>/qb-exec.pack` หรือสำเนาของ `qb-exec` ถ้า setup ไม่ได้สร้างไฟล์ pack)
โดยไม่มีการเรียก linker เลย launcher จะคลาย runner ลงโฟลเดอร์ cache ของผู้ใช้ครั้งเดียวแล้วรันจากที่นั่น runner จะแปลง QIR เป็น bytecode รันบน register VM และคอมไพล์
loop ที่ทำงานบ่อยเป็นโค้ดเครื่องด้วย Cranelift (`QB_JIT=off|eager|<threshold>`)
ใส่ `$JIT:OFF` ในโปรแกรมเพื่อให้รันด้วย interpreter อย่างเดียว (ยกเว้นตั้ง `QB_JIT` ไว้)
เหมาะกับโปรแกรมที่รันสั้นหรือทำงานกับสตริงเป็นหลัก เช่นตัว `qb` เอง ซึ่งการคอมไพล์เป็นโค้ดเครื่องเสียเวลาและหน่วยความจำมากกว่าที่ได้คืน
ถ้าโปรแกรมใช้คำสั่งที่ QIR back end ยังไม่รองรับ การ build จะหยุดพร้อมข้อความ
`QIR: unsupported: line N: ...`

## executable แบบ native: `--native`

```bash
qb update --native-kit             # ครั้งเดียว: ดึง linker กับไลบรารี runtime
qb game.bas --native               # ลิงก์เป็น game (บน Windows คือ game.exe)
```

`--native` คอมไพล์โปรแกรมเป็น machine code แล้วลิงก์กับ runtime เป็น executable ปกติ
ไม่มีอะไรต่อท้ายไฟล์ ไม่ต้องคลาย runner ลงโฟลเดอร์ cache และไม่ต้องคอมไพล์อะไรตอนเริ่ม
ใช้ได้ทั้งโปรแกรม console และโปรแกรมที่มีหน้าต่าง ให้ผลลัพธ์เหมือนแบบปกติและเร็วพอ ๆ กัน
แต่ไฟล์ใหญ่กว่า (ประมาณ 24 MB เทียบกับ 5 ถึง 8 MB) สิ่งที่ต้องมีในแต่ละระบบดูที่
[ข้อจำกัด](limitations.md#ไฟล์ปฏิบัติการสองแบบ)

`qb update --native-kit` ดาวน์โหลด native kit ของเวอร์ชันที่ติดตั้งอยู่ (ประมาณ 100 MB)
จาก release บน GitHub ตรวจสอบแบบเดียวกับตัวติดตั้ง แล้ววางไว้ที่
`crates/engine/exec/bin/<os>/native/` ในโฟลเดอร์ของ QBNex kit ใช้ได้กับเวอร์ชันเดียว
หลัง `qb update` จึงต้องสั่งอีกครั้ง ถ้าไม่มี kit หรือลิงก์ไม่สำเร็จ `--native`
จะหยุดพร้อมข้อความและ exit code 1

## `qbnex fmt`: จัดรูปแบบโค้ด

```bash
qbnex fmt file.bas                 # พิมพ์ไฟล์ที่จัดรูปแบบแล้วออกมา
qbnex fmt -w *.bas                 # เขียนทับไฟล์เดิม
qbnex fmt --check src/*.bas        # exit 1 พร้อมรายชื่อไฟล์ที่จะถูกเปลี่ยน
type file.bas | qbnex fmt          # อ่าน stdin เขียน stdout (Windows; ระบบอื่นใช้ `cat`)
```

ตัวเลือก: `--keyword-case upper|lower|preserve` (ค่าเริ่มต้น `upper`),
`--indent N` (ค่าเริ่มต้น 4), `--tabs`, `--line-ending auto|lf|crlf`

formatter จะปรับตัวพิมพ์ของ keyword ย่อหน้าของ block (CASE เยื้องเข้าไป
หนึ่งระดับใน SELECT ส่วนเลขบรรทัดกับ label อยู่คอลัมน์ 0) และช่องว่าง
โดยไม่แตะ comment, string, รายการ `DATA`, metacommand และชื่อใน
`DECLARE LIBRARY` คง encoding ของไฟล์ไว้ (CP437 ยังเป็น CP437) และจัดซ้ำ
กี่รอบก็ได้ผลเท่าเดิม บน Windows ใช้ `qb.cmd fmt` ได้เช่นกัน

## `qbnex lsp`: language server

เปิด server ตามโปรโตคอล Language Server Protocol ทาง stdin/stdout สำหรับ
editor อื่นนอกจาก VS Code (Neovim, Helix, Emacs, Sublime LSP ...) ให้ตั้ง
editor ให้รัน `qbnex lsp` (หรือ `qb-lsp`) กับไฟล์ `.bas`, `.bi`, `.bm`
ความสามารถ: diagnostics, outline, ไปยังจุดประกาศ ค้นหาจุดที่ใช้งานและเปลี่ยนชื่อ
ข้ามไฟล์ `$INCLUDE`, ค้นหาสัญลักษณ์ทั้ง workspace, บอกพารามิเตอร์ขณะพิมพ์,
เน้นชื่อเดียวกัน, พับโค้ด, hover อธิบาย keyword และ procedure ของไลบรารีมาตรฐาน,
completion และ formatting ดู[VS Code และเครื่องมือ](vscode.md)

## `qbnex dap`: debugger

เปิด server ตามโปรโตคอล Debug Adapter Protocol ทาง stdin/stdout โดยปกติ
editor จะเรียกให้เอง (VS Code กด F5) ตัวมันจะคอมไพล์โปรแกรมด้วย `qb`
แล้วรันบน VM พร้อม breakpoint, การ step และการดูค่าตัวแปร ดู
[VS Code และเครื่องมือ](vscode.md#debugger)

## `qb web`: แพ็กโปรแกรมสำหรับเบราว์เซอร์

```bash
qb web game.bas [-s] [-r [-p <port>]] [-d <dir>]... [-t <title>] [-o <out>] [--no-persist]
```

คอมไพล์โปรแกรมเป็น QIR แล้วเขียนหน้าเว็บ (โฟลเดอร์ หรือไฟล์ HTML ไฟล์เดียวด้วย
`-s`) ที่รันโปรแกรมในเบราว์เซอร์ `-r` เปิดผลลัพธ์ที่ 127.0.0.1 แล้วเปิดเบราว์เซอร์
`qb web --help` แสดงสวิตช์ทั้งหมด รายละเอียดอยู่ใน [Web build](web.md)

## `qbnex update`: รุ่นใหม่

```
qbnex update                  ตรวจหารุ่นใหม่ แล้วดาวน์โหลด ตรวจ และติดตั้ง
qbnex update --check          แสดงรุ่นที่ติดตั้งกับรุ่นล่าสุด exit code 0 = เป็นรุ่นล่าสุดแล้ว, 10 = มีรุ่นใหม่
qbnex update --yes            ติดตั้งโดยไม่ถาม
qbnex update --version 3.x.x  ติดตั้งรุ่นที่ระบุแทนรุ่นล่าสุด
qbnex update --pre            นับรุ่นทดลอง (pre-release) ด้วย
qbnex update --native-kit     ดึงสิ่งที่ qb --native ต้องใช้ ของเวอร์ชันที่ติดตั้งอยู่
```

`qb update` อ่านรายการรุ่นของโปรเจกต์บน GitHub (ส่งแค่ User-Agent ทั่วไปว่า
`qbnex-update/<รุ่น>` ไม่ส่งข้อมูลของคุณหรือเครื่องของคุณ) ดาวน์โหลดตัวติดตั้งสำหรับระบบของคุณ
แล้วตรวจ SHA-256 กับ `SHA256SUMS.txt` ของรุ่นนั้น และตรวจรายการนั้นกับลายเซ็น Ed25519
`SHA256SUMS.txt.sig` ถ้าค่าไม่ตรง ไม่มีรายการ หรือรุ่นตั้งแต่ 2.3.0 ไม่มีลายเซ็นที่ถูกต้อง
จะหยุดและไม่ติดตั้งอะไร
จากนั้นตัวติดตั้งจะทำงานเบื้องหลังด้วย `--yes --dir <โฟลเดอร์ที่ติดตั้ง>` หลังจาก `qb` ปิดไปแล้ว
สิ่งที่ตัวติดตั้งแจ้งจะถูกเขียนลงไฟล์ log ซึ่งจะพิมพ์ที่อยู่ให้ ตัวติดตั้งเก็บรุ่นเดิมไว้
และคืนให้ถ้าอัปเดตไม่สำเร็จ

ถ้าติดตั้งผ่าน Scoop หรือ Homebrew ตัวจัดการแพ็กเกจนั้นจะเป็นผู้อัปเดต: `qb update` ถามก่อน แล้วรัน
`scoop update qbnex` (ในหน้าต่างของตัวเองหลัง `qb` ปิดแล้ว) หรือ `brew upgrade qbnex`
ส่วน AppImage จะถูกแทนที่ด้วย AppImage ของรุ่นใหม่ source checkout หรือไฟล์ที่แตกจากไฟล์บีบอัดจะไม่ถูกแทนที่
`qb update` จะแจ้งไว้

หลัง build สำเร็จในเทอร์มินัล `qb` จะอ่านผลการตรวจครั้งก่อน
(`target/update-check.txt` ในโฟลเดอร์ที่ติดตั้ง) และพิมพ์หนึ่งบรรทัดเมื่อมีรุ่นใหม่ ถ้าไฟล์นั้นเก่าเกิน 8 ชั่วโมง (ตรวจไม่เกินวันละ 3 ครั้ง)
`qb` จะสั่ง `qb-update --refresh` ทำงานเบื้องหลังโดยไม่รอ จะไม่มีทั้งบรรทัดแจ้งและการตรวจ
เมื่อใช้ `-q` เมื่อมีตัวแปร `CI` เมื่อผลลัพธ์ไม่ใช่เทอร์มินัล หรือหลัง
`qb -s:checkupdates=false` (เปิดกลับด้วย `qb -s:checkupdates=true`)

## ตัวแปรสภาพแวดล้อม

| ตัวแปร | ผล |
| --- | --- |
| `QBNEX_NO_ERROR_DIALOG=1` | runtime error ออกทาง stderr, exit code 1, ไม่มีกล่องข้อความ และ `END` จะไม่รอด้วย "Press any key to continue" ถ้าไม่ตั้งตัวแปรนี้ กล่องข้อความก็ยังถูกข้ามเมื่อ stdout หรือ stderr ถูก redirect |
| `QB_JIT=off` / `eager` / `<n>` | runner ของ QIR: ไม่ใช้ JIT, คอมไพล์ทันที หรือคอมไพล์หลัง loop วนครบ n รอบ |
| `QB_GPU=off` / `vulkan`, `opengl`, `dx12`, `metal` / `verbose` | ไม่ใช้ GPU เลย (หน้าต่างและ 3D กลับไปใช้ทางซอฟต์แวร์, `_GPU3D` คืน 0) / ใช้เฉพาะ graphics API นี้ / log ว่าเลือกอะไร คั่นหลายคำด้วย comma ได้: `opengl,verbose` |
| `QBNEX_HEADLESS` | รันโปรแกรมกราฟิกโดยไม่เปิดหน้าต่าง (ใช้ตอนทดสอบ) |
| `QB_JIT_THREADS=<n>` | จำนวน thread ที่ JIT ใช้คอมไพล์ (ค่าเริ่มต้น: ไม่เกิน 8 และน้อยกว่านั้นเมื่อ CPU มี thread น้อยกว่าหรือโปรแกรมเล็ก) |
| `QB_JIT_STATS=1` | พิมพ์สถิติของ JIT รวมถึงเวลาคอมไพล์ ออกทาง stderr |
| `QB_EXEC_TIMING=1` | พิมพ์เวลาที่แต่ละขั้นตอนตอนเริ่มโปรแกรมใช้ (อ่านโปรแกรม, parse, ตรวจและแปลง QIR, รัน) ออกทาง stderr |
| `QB_PROFILE=<file>` | เขียนฟังก์ชันและบรรทัดที่ใช้เวลามากที่สุด (บรรทัดในไฟล์ `$INCLUDE` จะบอกชื่อไฟล์ด้วย) พร้อมจำนวนครั้งที่เรียกและเวลารวม ลงไฟล์เมื่อโปรแกรมจบ (สุ่มเก็บทุก 1 มิลลิวินาที ควรใช้คู่กับ `QB_JIT=off`) |
| `QB_EXEC_DISASM=1` | พิมพ์ bytecode ที่ runner แปลงจาก QIR ออกทาง stderr |
| `QB_GPU_FALLBACK=1` | โปรแกรมใช้เฉพาะ adapter แบบ software เช่น WARP บน Windows (ทั้งการวาดแบบ offscreen และหน้าต่าง ถ้า adapter นั้นแสดงผลบนหน้าต่างได้) |
| `QBNEX_NATIVE_KIT=<dir>` | โฟลเดอร์ native kit ที่ `qb-exec build --native-link` จะใช้แทน `native/` ข้าง runner `qb --native` ก็ใช้ด้วย |
| `QBNEX_INPUT_SCRIPT=<file>` | ป้อนเหตุการณ์คีย์บอร์ด เมาส์ และหน้าต่างจาก script (ใช้ตอนทดสอบ บรรทัดละหนึ่งคำสั่ง: `wait 100`, `key a`, `type Hi`, `click 1`, `close`, `snapshot`, `pixel x y`, ... รายการเต็มอยู่ต้นไฟล์ `crates/runtime/core/src/script.rs`) |
| `QBNEX_FB_CAPTURE=<file>` | เขียนต่อท้ายภาพของหน้าจอที่แสดงลงไฟล์ทุกครั้งที่ `_DISPLAY` และตอนจบโปรแกรม (ใช้ใน conformance test) |
| `QB_AUDIO_DEVICE=null` / `none` | อุปกรณ์เสียงเงียบที่เดินตามเวลาจริง / ไม่เปิดเสียงเลย (ใช้ตอนทดสอบ) |
| `QBNEX_LPRINT=<file>` | `LPRINT` และ `_PRINTIMAGE` เขียนต่อท้ายไฟล์ข้อความนี้แทนการพิมพ์ |
| `QB_GL=off` | ไม่สร้าง OpenGL context: `SUB _GL` จะไม่ถูกเรียก |
| `NO_COLOR` | ตั้งค่าใดก็ได้: คอมไพเลอร์พิมพ์โดยไม่มีสี เหมือน `-m` ส่วน output ที่ส่งไป pipe, ไฟล์ หรือ log ของ CI จะไม่มีสีอยู่แล้ว |
