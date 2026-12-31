# คำสั่งและฟังก์ชัน

[สารบัญคู่มือ](../README.md) · [English](../en/reference.md)

คำสั่งและฟังก์ชันดั้งเดิมของ QBasic แยกตามหมวด ส่วนที่ QBNex เพิ่มเข้ามาอยู่ใน
[ส่วนขยายของภาษา](language.md) และจุดที่ต่างไปอยู่ใน [ความแตกต่างจาก QB64 และ QBasic](differences.md)
กับ[ข้อจำกัด](limitations.md)

## ควบคุมการทำงาน

| คำสั่ง | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `IF...THEN...ELSE` | ทำงานตามเงื่อนไข | `IF x > 0 THEN PRINT "Positive"` |
| `ELSEIF` | เงื่อนไขเพิ่มเติม | `ELSEIF x < 0 THEN PRINT "Negative"` |
| `END IF` | จบบล็อกเงื่อนไข | `END IF` |
| `SELECT CASE` | เลือกหลายทาง | `SELECT CASE x` |
| `CASE` | กรณีหนึ่งของการเลือก | `CASE 1, 2, 3` |
| `CASE IS` | กรณีแบบมีเงื่อนไข | `CASE IS > 10` |
| `CASE TO` | กรณีแบบช่วงค่า | `CASE 1 TO 10` |
| `END SELECT` | จบบล็อก SELECT | `END SELECT` |
| `FOR...TO...STEP` | วนตามจำนวนรอบ | `FOR i = 1 TO 10 STEP 2` |
| `NEXT` | จบลูป FOR | `NEXT i` |
| `WHILE...WEND` | วนเมื่อเงื่อนไขเป็นจริง (แบบเดิม) | `WHILE x < 10` |
| `DO...LOOP` | ลูป DO | `DO WHILE x < 10` |
| `DO WHILE` | วนขณะเงื่อนไขเป็นจริง | `DO WHILE x < 10` |
| `DO UNTIL` | วนจนเงื่อนไขเป็นจริง | `DO UNTIL x >= 10` |
| `LOOP WHILE` | ตรวจท้ายลูป วนต่อขณะเงื่อนไขเป็นจริง | `LOOP WHILE x < 10` |
| `LOOP UNTIL` | ตรวจท้ายลูป วนจนเงื่อนไขเป็นจริง | `LOOP UNTIL x >= 10` |
| `EXIT FOR` | ออกจากลูป FOR | `EXIT FOR` |
| `EXIT DO` | ออกจากลูป DO | `EXIT DO` |
| `GOTO` | กระโดดไปที่ label | `GOTO 100` |
| `GOSUB` | เรียกโปรแกรมย่อย | `GOSUB 1000` |
| `RETURN` | กลับจาก GOSUB | `RETURN` |
| `ON...GOTO` | เลือก GOTO ตามค่า | `ON x GOTO 100, 200, 300` |
| `ON...GOSUB` | เลือก GOSUB ตามค่า | `ON x GOSUB 1000, 2000` |
| `END` | จบโปรแกรม | `END` |
| `STOP` | หยุดการทำงาน | `STOP` |
| `SYSTEM` | ออกไปยังระบบปฏิบัติการ | `SYSTEM` |

## ตัวแปรและชนิดข้อมูล

| คำสั่ง | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `DIM` | ประกาศตัวแปรหรือ array | `DIM x AS INTEGER` |
| `REDIM` | เปลี่ยนขนาด array | `REDIM arr(20)` |
| `REDIM _PRESERVE` | เปลี่ยนขนาดโดยเก็บข้อมูลเดิม | `REDIM _PRESERVE arr(30)` |
| `CONST` | ประกาศค่าคงที่ | `CONST MAX = 100` |
| `LET` | กำหนดค่า (ไม่ต้องเขียนก็ได้) | `LET x = 10` |
| `COMMON SHARED` | ใช้ร่วมกันข้ามโมดูล | `COMMON SHARED x AS INTEGER` |
| `SHARED` | ใช้ตัวแปรร่วมใน SUB/FUNCTION | `SHARED x` |
| `STATIC` | ตัวแปรที่จำค่าไว้ระหว่างการเรียก | `STATIC count AS INTEGER` |
| `TYPE...END TYPE` | ชนิดข้อมูลที่กำหนดเอง | `TYPE Player` |
| `DEFINT` | ค่าเริ่มต้นเป็น INTEGER | `DEFINT A-Z` |
| `DEFSTR` | ค่าเริ่มต้นเป็น STRING | `DEFSTR S` |
| `DEFSNG` | ค่าเริ่มต้นเป็น SINGLE | `DEFSNG A` |
| `DEFDBL` | ค่าเริ่มต้นเป็น DOUBLE | `DEFDBL D` |
| `DEFLNG` | ค่าเริ่มต้นเป็น LONG | `DEFLNG L` |
| `OPTION BASE` | index แรกของ array | `OPTION BASE 1` |
| `ERASE` | ล้าง array | `ERASE arr` |
| `SWAP` | สลับค่าสองตัวแปร | `SWAP a, b` |
| `CLEAR` | ล้างตัวแปร | `CLEAR` |

## รับและแสดงผล

| คำสั่ง | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `PRINT` | แสดงบนหน้าจอ | `PRINT "Hello"` |
| `PRINT USING` | แสดงตามรูปแบบ | `PRINT USING "##.##"; x` |
| `INPUT` | รับข้อมูลจากผู้ใช้ | `INPUT "Name ", name$` |
| `LINE INPUT` | รับข้อมูลทั้งบรรทัด | `LINE INPUT "Text ", text$` |
| `WRITE` | เขียนแบบคั่นด้วย comma | `WRITE #1, a, b, c` |
| `CLS` | ล้างหน้าจอ | `CLS` |
| `LOCATE` | ย้าย cursor | `LOCATE 10, 20` |
| `TAB` | เลื่อนไปที่คอลัมน์ | `PRINT TAB(10); "Text"` |
| `SPC` | พิมพ์ช่องว่าง | `PRINT SPC(5); "Text"` |
| `BEEP` | ส่งเสียง beep | `BEEP` |
| `SLEEP` | หยุดรอ | `SLEEP 2` |
| `INKEY$` | อ่านปุ่มที่กด | `k$ = INKEY$` |

## ฟังก์ชันข้อความ

| ฟังก์ชัน | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `LEFT$` | ข้อความส่วนซ้าย | `LEFT$("Hello", 2)` → "He" |
| `RIGHT$` | ข้อความส่วนขวา | `RIGHT$("Hello", 2)` → "lo" |
| `MID$` | ข้อความส่วนกลาง | `MID$("Hello", 2, 3)` → "ell" |
| `LEN` | ความยาวข้อความ | `LEN("Hello")` → 5 |
| `INSTR` | หาข้อความ | `INSTR("Hello", "ll")` → 3 |
| `LCASE$` | ตัวพิมพ์เล็ก | `LCASE$("HELLO")` → "hello" |
| `UCASE$` | ตัวพิมพ์ใหญ่ | `UCASE$("hello")` → "HELLO" |
| `LTRIM$` | ตัดช่องว่างด้านซ้าย | `LTRIM$("  Hi")` → "Hi" |
| `RTRIM$` | ตัดช่องว่างด้านขวา | `RTRIM$("Hi  ")` → "Hi" |
| `_TRIM$` | ตัดช่องว่างทั้งสองด้าน | `_TRIM$("  Hi  ")` → "Hi" |
| `STR$` | ตัวเลขเป็นข้อความ | `STR$(123)` → " 123" |
| `VAL` | ข้อความเป็นตัวเลข | `VAL("123")` → 123 |
| `CHR$` | รหัส ASCII เป็นตัวอักษร | `CHR$(65)` → "A" |
| `ASC` | ตัวอักษรเป็นรหัส ASCII | `ASC("A")` → 65 |
| `SPACE$` | สร้างช่องว่าง | `SPACE$(5)` → " " |
| `STRING$` | ทำซ้ำตัวอักษร | `STRING$(3, "*")` → "\*\*\*" |
| `HEX$` | ตัวเลขเป็นฐานสิบหก | `HEX$(255)` → "FF" |
| `OCT$` | ตัวเลขเป็นฐานแปด | `OCT$(8)` → "10" |

## ฟังก์ชันคณิตศาสตร์

| ฟังก์ชัน | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `ABS` | ค่าสัมบูรณ์ | `ABS(-5)` → 5 |
| `SGN` | เครื่องหมาย (-1, 0, 1) | `SGN(-5)` → -1 |
| `SIN` | ไซน์ | `SIN(1.57)` → 1.0 |
| `COS` | โคไซน์ | `COS(0)` → 1.0 |
| `TAN` | แทนเจนต์ | `TAN(0.785)` → 1.0 |
| `ATN` | อาร์กแทนเจนต์ | `ATN(1)` → 0.785 |
| `EXP` | เลขชี้กำลังฐาน e | `EXP(1)` → 2.718 |
| `LOG` | ลอการิทึมธรรมชาติ | `LOG(2.718)` → 1.0 |
| `SQR` | รากที่สอง | `SQR(16)` → 4 |
| `INT` | ปัดลงเป็นจำนวนเต็ม | `INT(3.7)` → 3 |
| `FIX` | ตัดทศนิยมทิ้ง | `FIX(-3.7)` → -3 |
| `RND` | เลขสุ่ม | `RND` → 0.0-1.0 |
| `RANDOMIZE` | ตั้งต้นเลขสุ่ม | `RANDOMIZE TIMER` |
| `MOD` | เศษจากการหาร | `10 MOD 3` → 1 |
| `^` | ยกกำลัง | `2 ^ 3` → 8 |
| `\` | หารเอาจำนวนเต็ม | `10 \ 3` → 3 |

## แปลงชนิดข้อมูล

| ฟังก์ชัน | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `CINT` | แปลงเป็น INTEGER | `CINT(3.7)` → 4 |
| `CLNG` | แปลงเป็น LONG | `CLNG(3.7)` → 4 |
| `CSNG` | แปลงเป็น SINGLE | `CSNG(3)` → 3.0 |
| `CDBL` | แปลงเป็น DOUBLE | `CDBL(3)` → 3.0 |
| `MKI$` | INTEGER เป็นไบต์ในข้อความ | `MKI$(100)` |
| `MKL$` | LONG เป็นไบต์ในข้อความ | `MKL$(100000)` |
| `MKS$` | SINGLE เป็นไบต์ในข้อความ | `MKS$(value)` |
| `MKD$` | DOUBLE เป็นไบต์ในข้อความ | `MKD$(value)` |
| `CVI` | ไบต์ในข้อความเป็น INTEGER | `CVI(s$)` |
| `CVL` | ไบต์ในข้อความเป็น LONG | `CVL(s$)` |
| `CVS` | ไบต์ในข้อความเป็น SINGLE | `CVS(s$)` |
| `CVD` | ไบต์ในข้อความเป็น DOUBLE | `CVD(s$)` |

## Array

| คำสั่ง | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `DIM arr(n)` | ประกาศ array | `DIM arr(10) AS INTEGER` |
| `REDIM` | เปลี่ยนขนาด array | `REDIM arr(20)` |
| `REDIM _PRESERVE` | เปลี่ยนขนาดโดยเก็บข้อมูลเดิม | `REDIM _PRESERVE arr(30)` |
| `LBOUND` | index ต่ำสุด | `LBOUND(arr)` → 0 or 1 |
| `UBOUND` | index สูงสุด | `UBOUND(arr)` → 10 |
| `ERASE` | ล้าง array | `ERASE arr` |
| `OPTION BASE` | กำหนด index แรกของ array | `OPTION BASE 1` |

## ไฟล์

| คำสั่ง | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `OPEN` | เปิดไฟล์ | `OPEN "file.txt" FOR OUTPUT AS #1` |
| `CLOSE` | ปิดไฟล์ | `CLOSE #1` |
| `PRINT #` | เขียนลงไฟล์ | `PRINT #1, "Data"` |
| `WRITE #` | เขียนแบบคั่นด้วย comma | `WRITE #1, a, b, c` |
| `INPUT #` | อ่านจากไฟล์ | `INPUT #1, x` |
| `LINE INPUT #` | อ่านทั้งบรรทัด | `LINE INPUT #1, line$` |
| `INPUT$` | อ่าน n ตัวอักษร | `INPUT$(10, #1)` |
| `EOF` | ถึงท้ายไฟล์แล้วหรือยัง | `EOF(1)` |
| `LOF` | ขนาดไฟล์ | `LOF(1)` |
| `LOC` | ตำแหน่งปัจจุบัน | `LOC(1)` |
| `SEEK` | กำหนดตำแหน่งในไฟล์ | `SEEK #1, 100` |
| `FREEFILE` | ขอเลขไฟล์ที่ว่าง | `f = FREEFILE` |
| `GET` | อ่าน record | `GET #1, , record` |
| `PUT` | เขียน record | `PUT #1, , record` |
| `FIELD` | กำหนด field ของ record | `FIELD #1, 10 AS name$` |
| `LSET` | จัดชิดซ้ายใน field | `LSET name$ = "John"` |
| `RSET` | จัดชิดขวาใน field | `RSET name$ = "John"` |
| `KILL` | ลบไฟล์ | `KILL "file.txt"` |
| `NAME...AS` | เปลี่ยนชื่อไฟล์ | `NAME "old.txt" AS "new.txt"` |
| `FILES` | แสดงรายชื่อไฟล์ | `FILES "*.bas"` |
| `CHDIR` | เปลี่ยนโฟลเดอร์ | `CHDIR "C:\DATA"` |
| `MKDIR` | สร้างโฟลเดอร์ | `MKDIR "NEWDIR"` |
| `RMDIR` | ลบโฟลเดอร์ | `RMDIR "OLDDIR"` |

## กราฟิกและเสียง

| คำสั่ง | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `SCREEN` | ตั้งโหมดหน้าจอ | `SCREEN 12` |
| `COLOR` | ตั้งสี | `COLOR 15, 1` |
| `CLS` | ล้างหน้าจอ | `CLS` |
| `LOCATE` | ย้าย cursor | `LOCATE 10, 20` |
| `PSET` | วาดจุด | `PSET (100, 100), 15` |
| `PRESET` | ลบจุด | `PRESET (100, 100)` |
| `LINE` | วาดเส้น | `LINE (0, 0)-(100, 100), 15` |
| `CIRCLE` | วาดวงกลม | `CIRCLE (160, 100), 50, 14` |
| `PAINT` | ระบายพื้นที่ | `PAINT (160, 100), 9, 14` |
| `DRAW` | วาดด้วยชุดคำสั่งย่อ | `DRAW "U50 R50 D50 L50"` |
| `VIEW` | กำหนดพื้นที่วาด | `VIEW (0, 0)-(320, 200)` |
| `WINDOW` | กำหนดระบบพิกัด | `WINDOW (-10, -10)-(10, 10)` |
| `PMAP` | แปลงพิกัด | `PMAP(x, 0)` |
| `POINT` | อ่านสีของจุด | `POINT(100, 100)` |
| `PALETTE` | ตั้งจานสี | `PALETTE 1, 63` |
| `WIDTH` | ตั้งความกว้างหน้าจอ | `WIDTH 80, 25` |
| `GET (graphics)` | เก็บภาพจากหน้าจอ | `GET (0, 0)-(10, 10), arr` |
| `PUT (graphics)` | แสดงภาพ | `PUT (50, 50), arr, PSET` |
| `SOUND` | เล่นเสียง | `SOUND 440, 18` |
| `PLAY` | เล่นเพลง | `PLAY "MFT180 O3 C E G"` |
| `BEEP` | เสียง beep | `BEEP` |

## ระบบและหน่วยความจำ

| คำสั่ง/ฟังก์ชัน | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `TIMER` | วินาทีนับจากเที่ยงคืน | `t = TIMER` |
| `DATE$` | วันที่ปัจจุบัน | `d$ = DATE$` |
| `TIME$` | เวลาปัจจุบัน | `t$ = TIME$` |
| `COMMAND$` | argument จาก command line | `cmd$ = COMMAND$` |
| `ENVIRON$` | ตัวแปรสภาพแวดล้อม | `ENVIRON$("PATH")` |
| `FRE` | หน่วยความจำว่าง (คืนค่าคงที่) | `FRE("")` |
| `CSRLIN` | แถวปัจจุบัน | `r = CSRLIN` |
| `POS` | คอลัมน์ปัจจุบัน | `c = POS(0)` |
| `PEEK` | อ่านไบต์จากหน่วยความจำ | `PEEK(&H417)` |
| `POKE` | เขียนไบต์ลงหน่วยความจำ | `POKE &H417, 0` |
| `DEF SEG` | ตั้ง segment ของหน่วยความจำ | `DEF SEG = &HA000` |
| `VARPTR` | ที่อยู่ของตัวแปร | `VARPTR(x)` |
| `VARSEG` | segment ของตัวแปร | `VARSEG(x)` |
| `SADD` | ที่อยู่ของข้อความ | `SADD(s$)` |
| `VARPTR$` | pointer ในรูปข้อความ | `VARPTR$(x)` |
| `BLOAD` | โหลดไฟล์ไบนารี | `BLOAD "file.bin", 0` |
| `BSAVE` | บันทึกไฟล์ไบนารี | `BSAVE "file.bin", 0, 1000` |
| `SHELL` | รันคำสั่งของระบบ | `SHELL "DIR"` |
| `CHAIN` | ส่งต่อไปยังโปรแกรมอื่น | `CHAIN "prog2.bas"` |
| `CALL` | เรียกโปรแกรมย่อย | `CALL MySub(x, y)` |
| `CALL ABSOLUTE` | เรียกโค้ดเครื่อง | `CALL ABSOLUTE(addr)` |

## จัดการข้อผิดพลาด

| คำสั่ง | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `ON ERROR GOTO` | กำหนดจุดจัดการข้อผิดพลาด | `ON ERROR GOTO ErrorHandler` |
| `ON ERROR RESUME NEXT` | ข้ามข้อผิดพลาด | `ON ERROR RESUME NEXT` |
| `RESUME` | ทำงานต่อหลังเกิดข้อผิดพลาด | `RESUME` |
| `RESUME NEXT` | ทำต่อที่คำสั่งถัดไป | `RESUME NEXT` |
| `RESUME <label>` | ทำต่อที่ label | `RESUME Continue` |
| `ERR` | เลขข้อผิดพลาด | `IF ERR = 53 THEN...` |
| `ERL` | เลขบรรทัดที่ผิดพลาด | `PRINT "Error at line"; ERL` |

## คำสั่งขั้นสูง

| คำสั่ง | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `SUB...END SUB` | กำหนด SUB | `SUB MySub(x)` |
| `FUNCTION...END FUNCTION` | กำหนด FUNCTION | `FUNCTION Add(a, b)` |
| `DECLARE SUB` | ประกาศ SUB | `DECLARE SUB MySub(x AS INTEGER)` |
| `DECLARE FUNCTION` | ประกาศ FUNCTION | `DECLARE FUNCTION Add#(a, b)` |
| `DEF FN` | กำหนดฟังก์ชันแบบ DEF FN | `DEF FNSquare(x) = x * x` |
| `STATIC` | SUB/FUNCTION ที่จำค่าตัวแปรไว้ | `SUB MySub STATIC` |
| `SHARED` | ใช้ตัวแปรร่วมกัน | `SHARED x, y` |
| `COMMON SHARED` | ใช้ร่วมกันข้ามโมดูล | `COMMON SHARED x AS INTEGER` |
| `DATA` | กำหนดข้อมูล | `DATA 10, 20, 30` |
| `READ` | อ่านข้อมูล | `READ x, y, z` |
| `RESTORE` | ย้อนตำแหน่งอ่านข้อมูล | `RESTORE MyData` |
| `KEY` | กำหนดปุ่มฟังก์ชัน (คอมไพล์ได้แต่ไม่มีผล ดู[ข้อจำกัด](limitations.md)) | `KEY 1, "LIST" + CHR$(13)` |
| `KEY ON/OFF` | เปิด/ปิดปุ่มฟังก์ชัน (คอมไพล์ได้แต่ไม่มีผล ดู[ข้อจำกัด](limitations.md)) | `KEY ON` |
| `KEY LIST` | แสดงค่าของปุ่มฟังก์ชัน (คอมไพล์ได้แต่ไม่มีผล ดู[ข้อจำกัด](limitations.md)) | `KEY LIST` |
| `ON TIMER` | เหตุการณ์จากตัวจับเวลา | `ON TIMER(1) GOSUB TimerEvent` |
| `TIMER ON/OFF` | เปิด/ปิดตัวจับเวลา | `TIMER ON` |
| `ON COM` | เหตุการณ์จาก serial port (คอมไพล์ได้แต่ไม่มีผล ดู[ข้อจำกัด](limitations.md)) | `ON COM(1) GOSUB ComEvent` |
| `ON PEN` | เหตุการณ์จากปากกาแสง (คอมไพล์ได้แต่ไม่มีผล ดู[ข้อจำกัด](limitations.md)) | `ON PEN GOSUB PenEvent` |
| `ON STRIG` | เหตุการณ์จาก joystick | `ON STRIG(1) GOSUB JoyEvent` |
| `ON PLAY` | เหตุการณ์จากเพลง | `ON PLAY(1) GOSUB MusicEvent` |
| `TRON` | เปิดการติดตาม (คอมไพล์ได้แต่ไม่มีผล ดู[ข้อจำกัด](limitations.md)) | `TRON` |
| `TROFF` | ปิดการติดตาม (คอมไพล์ได้แต่ไม่มีผล ดู[ข้อจำกัด](limitations.md)) | `TROFF` |
| `LPRINT` | พิมพ์ออกเครื่องพิมพ์ | `LPRINT "Text"` |
| `LPOS` | ตำแหน่งของเครื่องพิมพ์ | `LPOS(1)` |
| `OUT` | ส่งค่าออก port | `OUT &H3F8, 65` |
| `INP` | อ่านค่าจาก port | `INP(&H3F8)` |
| `WAIT` | รอค่าจาก port | `WAIT &H3DA, 8` |
| `STICK` | ตำแหน่งของ joystick | `STICK(0)` |
| `VIEW PRINT` | กำหนดพื้นที่ข้อความ | `VIEW PRINT 1 TO 20` |

## ตัวดำเนินการตรรกะ

| ตัวดำเนินการ | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `AND` | และ | `IF x > 0 AND y > 0 THEN` |
| `OR` | หรือ | `IF x = 1 OR y = 1 THEN` |
| `NOT` | ไม่ | `IF NOT flag THEN` |
| `XOR` | จริงเมื่อต่างกัน | `result = a XOR b` |
| `EQV` | จริงเมื่อเหมือนกัน | `result = a EQV b` |
| `IMP` | ถ้า a แล้ว b | `result = a IMP b` |

## ตัวดำเนินการเปรียบเทียบ

| ตัวดำเนินการ | ความหมาย | ตัวอย่าง |
| --- | --- | --- |
| `=` | เท่ากับ | `IF x = 10 THEN` |
| `<>` | ไม่เท่ากับ | `IF x <> 10 THEN` |
| `<` | น้อยกว่า | `IF x < 10 THEN` |
| `>` | มากกว่า | `IF x > 10 THEN` |
| `<=` | น้อยกว่าหรือเท่ากับ | `IF x <= 10 THEN` |
| `>=` | มากกว่าหรือเท่ากับ | `IF x >= 10 THEN` |

## คำสั่งของ QB64

คำสั่งที่ขึ้นต้นด้วย `_` และ metacommand ที่ขึ้นต้นด้วย `$` ของ QB64 ก็ใช้ได้ แยกตามเรื่องดังนี้

- **ชนิดข้อมูล**: `_BIT`, `_BYTE`, `_INTEGER64`, `_FLOAT` (ทศนิยม 80 บิตที่คำนวณด้วยซอฟต์แวร์อย่างแม่นยำ), `_OFFSET`, `_MEM` และแบบ `_UNSIGNED`
- **ภาพและฟอนต์**: ภาพ 32 บิต, `_PUTIMAGE`, `_LOADIMAGE` (PNG, JPEG, BMP, PCX, ...), ฟอนต์ TrueType, `_MAPTRIANGLE` ทั้ง 2 มิติ และ 3 มิติแบบมี depth buffer อ่านต่อที่[กราฟิกและ 3 มิติ](graphics-3d.md)
- **OpenGL**: `SUB _GL` ที่มี OpenGL context บนหน้าต่างของโปรแกรม (`_GLRENDER`)
- **หน้าต่าง**: ALT+ENTER สลับเป็นเต็มจอ (`_ALLOWFULLSCREEN`)
- **เสียง**: ไฟล์เสียงด้วย `_SND*` และเสียงสังเคราะห์ 4 เสียงพร้อมกัน (`_VOICE`, `_ADSR`, `_WAVE`)
- **เครือข่าย**: TCP/IP ด้วย `_OPENHOST`, `_OPENCLIENT` และ `_OPENCONNECTION`
- **ไลบรารี**: `DECLARE LIBRARY` เรียกฟังก์ชันใน shared library
