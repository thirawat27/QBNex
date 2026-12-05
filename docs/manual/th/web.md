# รันบนเว็บ (WebAssembly)

[สารบัญคู่มือ](../README.md) · [English](../en/web.md)

โปรแกรม QBNex รันในเบราว์เซอร์ได้ โดย runner ของ QIR
(QIR -> bytecode -> VM ไม่มี JIT) ถูก build สำหรับ `wasm32-unknown-unknown`
ออกมาเป็น `qb_web.wasm` ส่วน `player.js` ใช้รันโปรแกรมที่คอมไพล์แล้วบนหน้าเว็บใดก็ได้
และมีหน้า playground ใน `crates/web/www` สำหรับรันไฟล์ `.qir`
ไม่มีการคอมไพล์ในเบราว์เซอร์ รายละเอียดสำหรับนักพัฒนา:
[crates/web/README.md](../../../crates/web/README.md)

## Build

```bash
rustup target add wasm32-unknown-unknown        # ครั้งเดียว
CARGO_TARGET_DIR=target/wasm cargo build -p qb-web --profile wasm-release --target wasm32-unknown-unknown
```

ไฟล์ module อยู่ที่ `target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm`
ขนาดประมาณ 4 MB ถ้าบีบด้วย gzip เหลือ 1.4 MB และด้วย brotli เหลือ 1 MB
(ขนาดที่ server ส่งจริง) profile `wasm-release` เพิ่ม fat LTO ถ้าติดตั้ง `wasm-opt`
ของ Binaryen ไว้ คำสั่ง `wasm-opt -O3 --enable-bulk-memory --enable-simd`
จะทำให้เล็กลงได้อีก (ไม่บังคับ)

## แปลงโปรแกรมเป็น QIR

```bash
qb game.bas -o game.qir          # หรือ: qb game.bas --emit-ir
```

ถ้าชื่อไฟล์ผลลัพธ์ลงท้ายด้วย `.qir` (หรือใช้ `--emit-ir`) คอมไพเลอร์จะเขียน
ข้อความ QIR ของโปรแกรมแทน executable ข้อความนี้คือสิ่งที่หน้าเว็บนำไปรัน

## แพ็กโปรแกรมด้วย `qb web`

```bash
qb web game.bas                  # โฟลเดอร์ game_web/ ข้างไฟล์ต้นฉบับ
qb web game.bas -s               # ไฟล์เดียว game.html
qb web game.bas -r               # build เปิดเซิร์ฟเวอร์ในเครื่อง แล้วเปิดเบราว์เซอร์
qb web game.bas -r -p 9000       # เหมือนกัน แต่ใช้พอร์ต 9000
qb web game.bas -d levels        # เพิ่มโฟลเดอร์ levels/ เข้าไฟล์ของโปรแกรม
```

`qb web` คอมไพล์โปรแกรมเป็น QIR (`--emit-ir`) แล้วเขียนหน้าเว็บที่รันโปรแกรมนั้น
ไม่มีการคอมไพล์ในเบราว์เซอร์ ค่าเริ่มต้นคือโฟลเดอร์ `<ชื่อ>_web/` ที่มี `index.html`
ไฟล์ runtime (`qb_web.wasm`, `qbnex.js`, `worker.js`, `player.js`) `prog.qir`
`qbnex.json` (bundle: ชื่อ โปรแกรม ไฟล์ข้อมูล การตั้งค่า) และ `files/` (ไฟล์ข้อมูล)
นำโฟลเดอร์ไปวางบน static host ตัวไหนก็ได้ ส่วน `-s` เขียนไฟล์ HTML
ไฟล์เดียวที่มีสคริปต์ โปรแกรม และ wasm (แบบ base64) อยู่ข้างใน เปิดจากไฟล์ได้
และ worker สร้างจาก Blob URL

| สวิตช์ | แบบยาว | ความหมาย |
| --- | --- | --- |
| `-s` | `--single` | ไฟล์ HTML ไฟล์เดียวแทนโฟลเดอร์ `-o ชื่อ.html` ก็หมายถึง `-s` |
| `-r` | `--run` | เปิดผลลัพธ์ที่ `http://127.0.0.1:<port>/` พร้อม header COOP/COEP ที่คีย์บอร์ดและเมาส์แบบโต้ตอบต้องใช้ แล้วเปิดเบราว์เซอร์เริ่มต้น กด Ctrl+C เพื่อหยุด ไม่ต้องมี Node |
| `-p <n>` | `--port` | พอร์ตของ `-r` (ค่าเริ่มต้น 8080 ถ้าไม่ว่างจะใช้พอร์ตว่างถัดไป) |
| `-d <dir>` | `--data` | เพิ่มไฟล์ในโฟลเดอร์เข้าระบบไฟล์ของโปรแกรม (ใช้ซ้ำได้) ชื่อโฟลเดอร์จะติดอยู่ด้วย: `-d levels` ได้ `levels/<ไฟล์>` ส่วน `.` และโฟลเดอร์ของโปรแกรมเองจะวางไฟล์ไว้ระดับบนสุด ถ้าไม่ใส่ `-d` จะไม่เพิ่มอะไรเลย |
| `-t <text>` | `--title` | ชื่อหน้าเว็บ (ค่าเริ่มต้น: ชื่อไฟล์ของโปรแกรม) |
| `-o <path>` | `--out` | โฟลเดอร์ผลลัพธ์ หรือไฟล์ `.html` |
| | `--no-persist` | ไฟล์ที่โปรแกรมเขียนอยู่ถึงแค่ปิดหน้าเว็บ ค่าเริ่มต้นเบราว์เซอร์เก็บไว้ (IndexedDB) ใต้ชื่อโปรแกรม |

สวิตช์สั้นรวมกันได้: `-sr` คือ `-s -r` สวิตช์เหล่านี้เป็นของ `qb web` ไม่ใช่สวิตช์ของ
คอมไพเลอร์ (`qb web` ส่งทุกอย่างหลังคำว่า `web` ต่อไปโดยไม่แก้)

`qb web` จะเตือนเมื่อโปรแกรมเปิดไฟล์ด้วยชื่อที่เขียนตรง ๆ
(`OPEN "levels/l1.dat" FOR INPUT ...`) แต่ไฟล์นั้นไม่อยู่ใน bundle เป็นการตรวจแบบ
พยายามเต็มที่ ชื่อที่ประกอบขึ้นตอนรันจะไม่ถูกมองเห็น

ตอนติดตั้ง runtime อยู่ในโฟลเดอร์ `web` ข้าง `qb` ส่วนใน checkout จะใช้
`crates/web/www` กับ
`target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm`
(หรือ `.../release/`) ดูหัวข้อ Build ข้างบน
## รัน

```bash
node crates/web/www/serve.mjs          # http://localhost:8080/
```

`serve.mjs` เปิด `www/` พร้อม header cross-origin isolation (COOP/COEP)
ที่คีย์บอร์ดและเมาส์แบบโต้ตอบต้องใช้ (หน้าเว็บแชร์ `SharedArrayBuffer` กับ worker)
และส่ง `qb_web.wasm` จาก `www/` หรือถ้าไม่มีจะส่งจาก
`target/wasm/wasm32-unknown-unknown/wasm-release/` (หรือ `release/`) จะใช้ static server ตัวอื่นก็ได้ถ้ามี
`qb_web.wasm` อยู่ใน `www/` ถ้าไม่มี header เหล่านี้โปรแกรมยังรันได้ แต่ INPUT
จะอ่านได้แค่คำตอบที่เตรียมไว้

หน้าเว็บมีรายการตัวอย่าง (`hello`: ข้อความ, COLOR, BEEP; `graphics`:
ภาพเคลื่อนไหว SCREEN 13; `guess`: เกม INPUT ที่มี SOUND และ PLAY) ช่องเปิดหรือวาง
ไฟล์ `.qir` canvas ของหน้าจอ (คลิกแล้วพิมพ์ได้) ช่องคำตอบที่เตรียมไว้ให้ INPUT
ช่อง console สำหรับ output ของ `$CONSOLE` / `_DEST _CONSOLE`
และรายการไฟล์ที่โปรแกรมเขียน (การรันครั้งถัดไปเริ่มด้วยไฟล์เหล่านี้)

- `worker.js` รันโปรแกรมแยกจาก thread ของหน้าเว็บ `_DELAY`, `_LIMIT` และ
  `SLEEP` จึงรอจริง และเฟรมถูกส่งไปวาดบน canvas ระหว่างที่โปรแกรมทำงาน
- `qbnex.js` คอมไพล์ module ครั้งเดียวต่อหน้า (คอมไพล์ไปพร้อมกับดาวน์โหลด)
  และสร้าง instance ใหม่ทุกครั้งที่รัน
- ถ้าหน้าเว็บเป็น cross-origin isolated โปรแกรมที่กำลังรอจะไม่กิน CPU
  (worker รอด้วย `Atomics.wait`) และเฟรมที่หน้าจอเหมือนเฟรมก่อนจะไม่ถูกส่งซ้ำ
- หน้าจอข้อความใช้ฟอนต์ 8x16 ในตัว ส่วน SCREEN 13, 32-bit และหน้าที่ใช้
  palette วาดเป็นพิกเซล

## ใส่โปรแกรมลงในหน้าเว็บ

```html
<qbnex-player src="qbnex.json"></qbnex-player>
<script type="module" src="player.js"></script>
```

`qbnex.json` บอกชื่อไฟล์ `.qir` ของโปรแกรมและไฟล์ข้อมูลของมัน (`qb web`
เป็นคนเขียนไฟล์นี้ พร้อมหน้าเว็บที่สร้างจาก `www/template.html`) player
จะแสดงหน้าจอเริ่มก่อน การคลิกที่หน้าจอนี้จะเปิดเสียงและให้หน้าจอรับคีย์บอร์ด จากนั้น:

- ใส่ไฟล์ข้อมูลลงในระบบไฟล์ของโปรแกรม `OPEN "LEVEL1.DAT"` จึงเจอไฟล์
- เก็บไฟล์ที่โปรแกรมเขียนไว้ในเบราว์เซอร์ (IndexedDB) ทุก ๆ ไม่กี่วินาทีและตอนโปรแกรมจบ
  แล้วโหลดกลับมาในการเข้าครั้งถัดไป เกมที่เซฟไว้และคะแนนสูงสุดจึงอยู่รอดหลัง reload
- ขยายหน้าจอให้พอดีหน้าเว็บทีละเท่าเต็ม พิกเซลจึงยังคมชัด
- แสดง runtime error พร้อมหมายเลข ข้อความ และบรรทัด และมีปุ่มให้รันใหม่

ถ้าต้องการคีย์บอร์ดและเมาส์แบบโต้ตอบ ให้เปิดโฟลเดอร์ด้วย server ที่ส่ง header
cross-origin isolation (`qb web --serve` ส่งให้) ถ้าไม่มี header โปรแกรมยังรันได้
แต่ INPUT จะอ่านคำตอบที่ให้ไว้ใน bundle

## อะไรใช้ได้ / อะไรยังไม่ได้

| QBasic | ในเบราว์เซอร์ |
| --- | --- |
| PRINT, CLS, LOCATE, COLOR, กราฟิก SCREEN 0/13/32-bit, `_DISPLAY` | runtime เป็นคนวาด เฟรมถูกส่งตอน `_DISPLAY`, `_LIMIT`, `_DELAY` และระหว่างที่โปรแกรมรออ่าน input |
| INKEY$, `_KEYHIT`, `_KEYDOWN`, `_MOUSEINPUT`, `_MOUSEX`, `_MOUSEY`, `_MOUSEBUTTON`, `_MOUSEWHEEL` | เหตุการณ์คีย์บอร์ดและเมาส์ของ canvas (ต้องมี header isolation) |
| INPUT, LINE INPUT | อ่านคำตอบที่เตรียมไว้ก่อน แล้วจึงรอพิมพ์บนหน้าจอ |
| SOUND, BEEP, PLAY, `_SND*` | ผสมเสียงที่ 44.1 kHz แล้วเล่นผ่าน WebAudio ใช้เฉพาะขีดจำกัดคิวของ `PLAY "MB"` |
| TIMER, `_DELAY`, `_LIMIT`, `SLEEP n` | ใช้นาฬิกาของหน้าเว็บ |
| OPEN, GET, PUT, INPUT #, PRINT #, LINE INPUT #, EOF, LOF, SEEK, KILL, NAME, MKDIR, RMDIR, CHDIR, FILES, `_FILEEXISTS`, `_DIREXISTS` | ระบบไฟล์ในหน่วยความจำ หนึ่งชุดต่อการรัน ได้หมายเลข error เดียวกับบนเดสก์ท็อป `player.js` ใส่ไฟล์ข้อมูลของโปรแกรมให้ และเก็บไฟล์ที่โปรแกรมเขียนไว้ในเบราว์เซอร์ (ดูด้านบน) |
| SHELL, TCP, HTTP | ใช้ไม่ได้: ได้ error ปกติของ QBasic ซึ่ง `ON ERROR` ดักได้ |
| JIT | ไม่มี (ใช้ VM อย่างเดียว) |

คำสั่งที่ไม่รองรับจะจบด้วย error ของ QBasic ไม่ใช่โปรแกรมพัง เทสต์:
`node crates/web/tests/run.mjs [path/to/qb_web.wasm]` (headless ใน Node
และตรวจคำสั่งไฟล์เทียบกับผลลัพธ์บนเดสก์ท็อปด้วย) และ
`cargo test -p qb-web`
