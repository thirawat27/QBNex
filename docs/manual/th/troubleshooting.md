# ข้อความจากคอมไพเลอร์และการแก้ปัญหา

[สารบัญคู่มือ](../README.md) · [English](../en/troubleshooting.md)

## ปัญหาที่พบบ่อย

### "cargo was not found" ระหว่าง setup

ติดตั้ง Rust จาก https://rustup.rs แล้วรันสคริปต์ setup อีกครั้ง หรือตั้ง `QBNEX_QB_EXEC` ให้ชี้ไปที่
`qb-exec` ที่ build ไว้แล้ว

### "Cannot locate source file"

ตรวจ path อีกครั้ง คอมไพเลอร์นับ path แบบ relative จากโฟลเดอร์ปัจจุบัน ถ้าไม่แน่ใจให้ใส่ path เต็ม

### ไฟล์ executable ไม่ได้อยู่ที่ที่คิดไว้

ถ้าไม่ใส่ `-o` ไฟล์จะอยู่ข้างไฟล์ source ใช้ `-o path` เพื่อเลือกที่เอง

### `QIR: unsupported: line N: ...`

เป็นหนึ่งในไม่กี่คำสั่งที่ QIR back end ยังคอมไพล์ไม่ได้ ดู
[ข้อจำกัด](limitations.md#คำสั่งที่ยังไม่รองรับหรือทำงานต่างไป)

### โปรแกรม console หยุดรอที่ "Press any key to continue"

ใน console ปกติ โปรแกรมที่จบด้วย `END` จะรอกดปุ่มเหมือน QBasic ถ้า stdin หรือ stdout ถูก redirect
(หรือตั้ง `QBNEX_NO_ERROR_DIALOG=1`) จะไม่รอ ถ้าไม่อยากให้รอเลยให้จบด้วย `SYSTEM`

### runtime error เปิดกล่องข้อความใน CI

ตั้ง `QBNEX_NO_ERROR_DIALOG=1`

### โปรแกรมป้องกันไวรัสเตือนโปรแกรมที่คอมไพล์แล้ว

โปรแกรมที่คอมไพล์ได้ทุกตัวเป็นไฟล์ executable ใหม่ที่ยังไม่ลงลายเซ็นและมีข้อมูลต่อท้าย
ให้ยกเว้นโฟลเดอร์ QBNex หรือโฟลเดอร์ผลลัพธ์ของคุณจากการสแกน

### `permission denied: ./myprogram` (Linux/macOS)

`chmod +x myprogram`

### ไม่มีหน้าต่างหรือไม่มีเสียง

บน Linux ตรวจว่าติดตั้งไลบรารี ALSA และ X11/Wayland แล้ว ถ้าใช้ Docker ดู[หน้า Docker](docker.md#โปรแกรมกราฟิก)
ถ้าไม่มี GPU โปรเซสเซอร์จะวาด 3 มิติแทนและ `_GPU3D` คืน 0 ส่วน `SUB _GL` ต้องมี OpenGL driver (`QB_GL=off` ปิดได้)

### ปัญหาการ import

รูปแบบคือ `'$IMPORT:'module'` (apostrophe, `$IMPORT:`, แล้วตามด้วยชื่อใน single quote) โมดูลอยู่ใน
`compiler/stdlib/` ไฟล์ละหนึ่งโมดูล (`collections.bas`, `sys.bas`, ...) ส่วน `oop.class` คือ `oop/class.bas`
import ทีละโมดูลก็ได้ หรือทั้งหมดด้วย `'$IMPORT:'qbnex'`

<!-- docs-test: skip shows wrong syntax on purpose -->
```basic
' Correct syntax (note the quotes and colon)
'$IMPORT:'qbnex'
'$IMPORT:'collections'
'$IMPORT:'sys'

' Wrong syntax (common mistakes)
'$IMPORT: qbnex'          ' Missing quotes around module
'$IMPORT:qbnex'           ' Missing inner quotes
IMPORT:'qbnex'            ' Missing $ prefix
```

### ทดสอบเสียง

```basic
BEEP
SOUND 440, 18  ' 440 Hz for 1 second

_VOICE 1
_ADSR .01, .05, .7, .08
_WAVE "SINE"
SOUND 440, 6

_VOICE 2
_WAVE "CUSTOM:0,1,0,-1"
SOUND 660, 6

_VOICE 0  ' return to automatic 4-voice round-robin
_WAVE "PINK", 3
PLAY "MB T180 O3 L8 CEG"
```

### แจ้งบั๊ก

บอกแพลตฟอร์ม, `qb --version`, โปรแกรมที่สั้นที่สุดที่ทำให้เกิดปัญหา, สิ่งที่ควรเกิดกับสิ่งที่เกิดจริง และข้อความทั้งหมด
จากคอมไพเลอร์ (`qb file.bas -w -m`) QIR ของการ build ล่าสุดอยู่ที่ `target/qb-temp/program.qir`
เรื่องความปลอดภัยดู [SECURITY.md](../../../SECURITY.md)

## ข้อความจากคอมไพเลอร์

### หน้าจอ build

แบบมีสี โลโก้ไล่จากฟ้าอมม่วง ฟ้า มินต์ ไปถึงเขียวอ่อน และแถบความคืบหน้าวาดทับที่เดิม:

```
   ██████╗ ██████╗ ███╗   ██╗███████╗██╗  ██╗
  ██╔═══██╗██╔══██╗████╗  ██║██╔════╝╚██╗██╔╝
  ██║   ██║██████╔╝██╔██╗ ██║█████╗   ╚███╔╝
  ██║▄▄ ██║██╔══██╗██║╚██╗██║██╔══╝   ██╔██╗
  ╚██████╔╝██████╔╝██║ ╚████║███████╗██╔╝ ██╗
   ╚══▀▀═╝ ╚═════╝ ╚═╝  ╚═══╝╚══════╝╚═╝  ╚═╝

  ⚡ QBNex Compiler v<version>  ·  BASIC → QIR → executable
  📄 Source  C:\work\hello.bas

  🔨 Building  ████████████████████████████████ 100%  12 lines

  ✅ Build complete: C:\work\hello.exe  (0.3 s)
```

เมื่อใช้ `-m` (หรือตั้ง `NO_COLOR`) แบนเนอร์จะวาดด้วยตัวอักษร และส่วนที่เหลือเป็น ASCII ธรรมดา:

```
Preparing build files... [########################################] 100%

Build complete: hello.exe
```

### ข้อผิดพลาดตอนคอมไพล์

แบบละเอียด ซึ่งเป็นค่าเริ่มต้น (`qb C:\work\app.bas -m`):

```
[x] QBNex :: Error [E1106]  IF statement is missing THEN or GOTO
  [@] C:\work\app.bas(42,26)
  [#] source
    42 | IF score > 10 PRINT "win"
       |                          ^ add THEN here
  [>] next     Add THEN after the IF condition. If you intended a jump, use IF condition GOTO label.
  [::] flow    Legacy Frontend :: syntax validation -> file: C:\work\app.bas
  [.] detail   Expected IF expression THEN/GOTO
  [>>] while   IF SCORE > 10 PRINT "win"
  [!] cause    The compiler parsed an IF condition but never found THEN or GOTO to finish the statement.
  [+] example  IF score > 10 THEN PRINT "win"

[x] QBNex :: Build Halted   1  blocking diagnostic(s)
[::] QBNex :: Flow   fix the first blocking diagnostic first; later ones may be follow-on effects.
```

`-k` / `--compact-errors` ซ่อนหมายเหตุ `[^] where`, `[.] detail`, `[>>] while`, `[!] cause` และ `[+] example`
รวมถึงคำแนะนำปิดท้าย ส่วน `-d` / `--verbose-errors` เพิ่มบรรทัดก่อนและหลังบรรทัดที่ยกมาอย่างละสองบรรทัด

| เครื่องหมาย | ความหมาย |
| --- | --- |
| `[x]` | ข้อผิดพลาด |
| `[!!]` | ข้อผิดพลาดร้ายแรง |
| `[~]` | คำเตือน |
| `[i]` | ข้อมูลเพิ่มเติม |
| `[@]` | ตำแหน่งในไฟล์ (`file(line,column)`) |
| `[#]` | บรรทัดใน source |
| `[>]` | สิ่งที่ควรทำต่อ / วิธีแก้ |
| `[::]` | สรุปขั้นตอนที่กำลังทำ |
| `[*]` | ค่าตั้งค่าของคอมไพเลอร์ที่ใช้อยู่ |
| `[=]` | ข้อความซ้ำ หรือสรุปจำนวนที่ซ่อนไว้ |
| `[^]` | รายละเอียดของตำแหน่ง |
| `[.]` | รายละเอียด |
| `[>>]` | สิ่งที่กำลังทำอยู่ตอนนั้น |
| `[!]` | สาเหตุ |
| `[+]` | ตัวอย่างหรือรูปแบบที่ถูก |
| `[ok]` | build จบโดยไม่มีข้อผิดพลาดที่หยุดงาน |

### ข้อผิดพลาดตอนรัน

runtime error ที่โปรแกรมไม่ได้จัดการจะแสดงกล่อง "Unhandled Error #n ... Continue?" แบบเดิมใน console ปกติ
ถ้า output ถูก redirect หรือตั้ง `QBNEX_NO_ERROR_DIALOG=1` จะพิมพ์หนึ่งบรรทัดออก stderr แล้วจบด้วย exit code 1
ข้อผิดพลาดในไฟล์ `$INCLUDE` จะบอกชื่อและบรรทัดของไฟล์นั้น
