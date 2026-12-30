# VS Code, formatter, language server, debugger

[สารบัญคู่มือ](../README.md) · [English](../en/vscode.md)

## ส่วนขยาย VS Code (ใช้ได้แล้ว)

ส่วนขยายอยู่ที่ `packaging/vscode` build และติดตั้งดังนี้

```bash
cd packaging/vscode
npm install
npx vsce package                      # ได้ qbnex-<version>.vsix
code --install-extension qbnex-<version>.vsix
```

ต้องมี `qb` (หรือตั้ง `qbnex.compilerPath`) และสำหรับความสามารถด้านภาษา
ต้องมี `qb-lsp` กับ `qb-dap` (`cargo build --release -p qb-lsp -p qb-dap`
แล้ววางไว้ใน `PATH` หรือตั้ง `qbnex.lsp.path` / `qbnex.dap.path` หรือแนบไป
กับแพ็กเกจด้วย `npm run bundle-server` ก่อน package) แพ็กเกจที่แนบ server
ไปด้วยใช้ได้กับแพลตฟอร์มเดียว ให้ package ด้วย `npx vsce package --target win32-x64`
(หรือ `linux-x64`, `darwin-arm64` ...)

| ความสามารถ | ทำอย่างไร |
| --- | --- |
| ไฮไลต์โค้ด | TextMate grammar ที่สร้างจากตาราง keyword ชุดเดียวกับเครื่องมืออื่น (ครบทุก built-in ของคอมไพเลอร์) |
| Snippet | `if`, `for`, `do`, `select`, `sub`, `function`, `type`, `openin`, `onerror`, `gameloop`, `include` ... (21 ชุด) |
| Diagnostics | ขณะพิมพ์: error ของ syntax และ block (`FOR` ที่ไม่มี `NEXT` ...), ไฟล์ `$INCLUDE` ที่หาไม่เจอ |
| Outline, ไปยังจุดประกาศ, ค้นหาจุดที่ใช้ | SUB, FUNCTION, TYPE และ field, CLASS พร้อม field และ method, CONST, label, เลขบรรทัด ข้ามไฟล์ `$INCLUDE` |
| เปลี่ยนชื่อ (F2) | ตัวแปร, SUB, FUNCTION, TYPE, field, method, CONST หรือ label ในทุกโปรแกรมของโฟลเดอร์ที่ใช้ชื่อนั้น รวมถึงใน `$"{name}"` โดยไม่แตะ comment และ string อื่น ถ้าชื่อใหม่ซ้ำหรือจะทำให้โปรแกรมทำงานต่างไป จะไม่เปลี่ยนและบอกเหตุผล |
| ค้นหาทั้งโฟลเดอร์ (Ctrl+T) | SUB, FUNCTION, TYPE, CLASS และ CONST ของทุกไฟล์ `.bas`, `.bi` และ `.bm` |
| บอกพารามิเตอร์ | ขณะพิมพ์คำสั่งเรียก: procedure ที่เขียนเอง ไลบรารีมาตรฐาน และคำสั่งกับฟังก์ชัน built-in |
| เน้นชื่อเดียวกัน, พับโค้ด | ชื่อเดียวกันในไฟล์ และการพับ block, comment และ `'#region` ... `'#endregion` |
| Hover, completion | keyword พร้อม syntax, procedure ของไลบรารีมาตรฐานพร้อมชื่อโมดูล, สัญลักษณ์ที่เขียนเอง หลัง `x.` คือสมาชิกของ TYPE หรือ CLASS ของ `x` (รวมของคลาสแม่) หลัง `ME.` คือสมาชิกของคลาสนั้น |
| จัดรูปแบบเมื่อบันทึก | เปิดเป็นค่าเริ่มต้นสำหรับไฟล์ QBasic (ปิดด้วย `"[qbasic]": {"editor.formatOnSave": false}`) |
| `QBNex: Run BASIC Program` (Ctrl+F5, ปุ่ม play) | บันทึก คอมไพล์ด้วย `qb` แล้วรันใน terminal |
| `QBNex: Compile BASIC Program` (Ctrl+Shift+B) | คอมไพล์ ผลลัพธ์อยู่ในแผง *QBNex* โดยปกติไฟล์ executable จะอยู่ข้างไฟล์ source ปรับ argument ได้ด้วย `qbnex.compileArgs` กด *Cancel* ในการแจ้งเตือนเพื่อหยุดคอมไพเลอร์ |
| `QBNex: Restart Language Server` | เริ่ม `qb-lsp` ใหม่ (ถ้าตั้ง `qbnex.lsp.enabled: false` จะไม่เริ่มเลย) |
| Debug (F5 หรือ `QBNex: Debug BASIC Program`) | ดูด้านล่าง |
| เมนู | Run, Debug และ Compile อยู่ในเมนูของปุ่ม play และในเมนูคลิกขวาของ editor กับของไฟล์ `.bas` ใน Explorer |
| แถบสถานะ | เวอร์ชันของคอมไพเลอร์และสถานะของ language server คลิกเพื่อเปิดคำสั่งทั้งหมด |
| Tasks | ชนิด `qbnex` กับ `"task": "compile"` หรือ `"run"` และใส่ `file` กับ `args` (สวิตช์คอมไพเลอร์เพิ่ม) ได้ใน `tasks.json` |
| `QBNex: Get Started with QBNex` | หน้าแนะนำตั้งแต่ติดตั้งคอมไพเลอร์จนถึง debug โปรแกรมแรก |

`qbnex.compilerPath`, `qbnex.compileArgs`, `qbnex.lsp.path` และ `qbnex.dap.path` อ่านจาก
การตั้งค่าของผู้ใช้เท่านั้น ไฟล์ `.vscode/settings.json` ของ workspace จึงเลือกไม่ได้ว่าจะรันอะไร

## Debugger

กด F5 บนไฟล์ `.bas` ได้เลย ไม่ต้องมี `launch.json` ตัว `qb-dap` จะคอมไพล์
โปรแกรมด้วย `qb` แล้วรันบน VM ของ qb-exec (ปิด JIT) ให้ใช้งานได้ดังนี้

- breakpoint ตามบรรทัดในโปรแกรมและไฟล์ที่ `$INCLUDE` เข้ามา (บรรทัดที่ไม่มี statement จะเลื่อนไป
  บรรทัดถัดไป), pause, continue, step over / into / out (ทีละ statement)
- call stack ของ frame SUB/FUNCTION
- ตัวแปรของแต่ละ frame และตัวแปร global: ตัวเลข, string, array (แสดงได้
  สูงสุด 1000 สมาชิก), field ของ TYPE กางดูได้
- watch และ hover แบบ `name`, `name.field`, `name(i, j)`
- output ของโปรแกรมใน Debug Console โปรแกรมที่พิมพ์เร็วกว่าที่ editor อ่านทันจะรอ

ปุ่ม Stop หยุดการคอมไพล์ที่ยังไม่เสร็จได้ด้วย ส่วน *Run Without Debugging* รันโปรแกรม
แบบเดียวกันโดยไม่มี breakpoint และจบโปรแกรมพร้อมกับ session

ตัวเลือกใน `launch.json`: `program`, `qir` (ใช้ไฟล์ QIR แทนการคอมไพล์),
`compiler`, `cwd`, `args` (`COMMAND$` ของโปรแกรม), `stopOnEntry`, `input` (ไฟล์ที่โปรแกรมอ่านเป็น
standard input)

ข้อจำกัด: ถ้าไม่ระบุ `input` คำสั่ง INPUT จะเจอ end of file, GOSUB ไม่เพิ่ม
frame ใน stack และ watch ใช้ได้เฉพาะเส้นทางของตัวแปร

## Editor อื่น

`qbnex lsp` และ `qbnex dap` ใช้โปรโตคอลมาตรฐานผ่าน stdin/stdout
ตัวอย่างสำหรับ Neovim (แบบ nvim-lspconfig)

```lua
vim.lsp.config('qbnex', { cmd = { 'qbnex', 'lsp' }, filetypes = { 'basic', 'qbasic' } })
vim.lsp.enable('qbnex')
```

formatter ใช้แยกเดี่ยวได้ด้วย: `qbnex fmt -w file.bas`
(ดู[คำสั่ง](commands.md#qbnex-fmt-จัดรูปแบบโค้ด))
