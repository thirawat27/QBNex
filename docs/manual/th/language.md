# ส่วนขยายของภาษา

[สารบัญคู่มือ](../README.md) · [English](../en/language.md)

QBNex รับโปรแกรม QBasic / QuickBASIC 4.5 และภาษาถิ่น QB64 (keyword ที่ขึ้นต้น
ด้วย `_`, metacommand `$`, `_UNSIGNED`, `_INTEGER64`, `_FLOAT`, `_MEM`,
`DECLARE LIBRARY` ...) หน้านี้รวบรวมสิ่งที่ QBNex เพิ่มเข้ามา แต่ละหัวข้อมี
สถานะกำกับ (ดู[ป้ายสถานะ](../README.md#status-labels--ป้ายสถานะ))
โปรแกรมเดิมไม่ได้รับผลกระทบ เพราะคำใหม่ขึ้นต้นด้วย `_` หรือถูกตีความเฉพาะ
ในจุดที่ QBasic เดิมจะแจ้ง syntax error

ตัวอย่างในหน้านี้ถูกคอมไพล์และรันโดย `tests/docs/check_docs.ps1`
(ผลลัพธ์ที่ควรได้แสดงไว้ใต้แต่ละตัวอย่าง)

## ใช้ได้แล้ว

### `_IIF`: IF แบบบรรทัดเดียวในนิพจน์

<!-- docs-test: output -->
```basic
x = 7
PRINT _IIF(x > 5, "big", "small"); _IIF(x < 5, 1, 2)
```

<!-- expected output -->
```text
big 2
```

คำนวณเฉพาะค่าที่ถูกเลือก ทั้งสองค่าต้องเป็น string ทั้งคู่ หรือเป็นตัวเลขทั้งคู่

### `_ANDALSO`, `_ORELSE`: ตรรกะแบบ short-circuit

<!-- docs-test: output -->
```basic
DIM a(1 TO 3) AS INTEGER
i = 4
IF i <= 3 _ANDALSO a(i) = 0 THEN PRINT "in range" ELSE PRINT "index"; i; "skipped"
IF i > 3 _ORELSE a(i) = 0 THEN PRINT "no subscript error"
```

<!-- expected output -->
```text
index 4 skipped
no subscript error
```

ด้านขวาจะถูกคำนวณเมื่อจำเป็นเท่านั้น ผลลัพธ์เป็น -1 หรือ 0

### String interpolation

<!-- docs-test: output -->
```basic
name$ = "Ada"
n% = 3
PRINT $"Hello {name$}, {n%} new messages, {{braces}}"
```

<!-- expected output -->
```text
Hello Ada, 3 new messages, {braces}
```

ตัวเลขถูกเขียนแบบ `LTRIM$(STR$(x))` (ฟังก์ชัน `_TOSTR$`) ส่วน `{{` และ
`}}` คือวงเล็บปีกกาตามตัวอักษร นิพจน์ใน `{}` มี string literal ได้
เช่น `$"Hi {name$ + "!"}"`

### `FOR EACH`

<!-- docs-test: output -->
```basic
DIM scores(1 TO 4) AS INTEGER
FOR i = 1 TO 4: scores(i) = i * 10: NEXT
FOR EACH s IN scores()
    total = total + s
NEXT s
PRINT total
```

<!-- expected output -->
```text
 100
```

วนทุกสมาชิกจาก LBOUND ถึง UBOUND array หลายมิติวนโดยให้ index แรกอยู่วงนอกสุด
ตัวแปรของ loop เป็นสำเนาของสมาชิก ถ้าเป็น CLASS (ประกาศด้วย `DIM` ก่อน)
จะชี้ object ของสมาชิกนั้น `FOR EACH` อยู่หลัง `THEN` หรือ `ELSE`
หลังหมายเลขบรรทัด หรือหลัง `:` ในบรรทัดเดียวกันได้

### `ENUM`

<!-- docs-test: output -->
```basic
ENUM Fruit
    Apple
    Banana = 5
    Cherry, Grape
END ENUM
PRINT Apple; Banana; Cherry; Grape
```

<!-- expected output -->
```text
 0  5  6  7
```

สมาชิกกลายเป็น `CONST` จำนวนเต็ม นับขึ้นจาก 0 หรือจาก `= ค่า` ตัวล่าสุด
สมาชิกที่อยู่บรรทัดเดียวกันคั่นด้วยจุลภาคหรือเครื่องหมาย `:`
`ENUM` แบบไม่มีชื่อก็ใช้ได้

### `TRY` / `CATCH` / `FINALLY`

<!-- docs-test: output -->
```basic
TRY
    ERROR 53
    PRINT "not reached"
CATCH e
    PRINT "caught error"; e
FINALLY
    PRINT "cleanup"
END TRY
```

<!-- expected output -->
```text
caught error 53
cleanup
```

สร้างบน `ON ERROR`: `CATCH e` เก็บหมายเลข error ไว้ใน `e` ถ้าไม่มี
`CATCH` error จะถูกยกขึ้นอีกครั้งหลัง `FINALLY` error ที่เกิดใน `SUB`,
`FUNCTION` หรือ `GOSUB` ที่ body เรียก และไม่มี handler ของตัวเอง
จะออกจาก procedure นั้นแล้วไปที่ `CATCH` ด้วย TRY ใช้ในตัว SUB และในไฟล์
`$INCLUDE` ได้ และ keyword ของ TRY อยู่บรรทัดเดียวกับคำสั่งอื่นได้
(`TRY: ERROR 6: CATCH e: PRINT e: END TRY`) การหารจำนวนเต็มด้วยศูนย์
(`\` และ `MOD`) เป็น error 11 ที่ดักได้ `ON ERROR GOTO` ยังใช้ได้ตามเดิม:
handler ที่ตั้งไว้ก่อน `TRY` กลับมามีผลเมื่อจบส่วน body รวมถึงเมื่อออกจาก body
ด้วย `EXIT FOR`, `EXIT DO`, `EXIT WHILE`, `_CONTINUE`, `EXIT SUB`,
`EXIT FUNCTION`, `RETURN` หรือด้วย `GOTO`, `THEN 100` หรือ `ON n GOTO` ไปยัง label
ที่อยู่นอก body ในกรณีนี้ `FINALLY` จะไม่ทำงาน (ออกจาก `CATCH` ด้วยวิธีเดียวกันก็เช่นกัน)
ให้ทำงานส่วนนั้นก่อน `EXIT` หรือ `GOTO` ถ้าใน body มี label อยู่ `RETURN` ใน body
จะถือว่าเป็นจุดจบของ routine ของ `GOSUB` ที่อยู่ใน body เดียวกัน และ `TRY` ยังมีผลอยู่
จึงควรวาง routine แบบนั้นไว้นอก body

error ที่เกิดใน `CATCH` หรือ `FINALLY` จะไปที่ `TRY` ที่ครอบอยู่ โดย `FINALLY`
ทำงานก่อนที่ error ของ `CATCH` จะไปถึงที่นั่น

### พารามิเตอร์ `OPTIONAL`

<!-- docs-test: output -->
```basic
DECLARE SUB Greet (who$, OPTIONAL greeting$ = "Hello", OPTIONAL times% = 1)
Greet "Ada"
Greet "Bob", "Hi", 2
PRINT Scale(3); Scale(3, 10)
SYSTEM

SUB Greet (who$, OPTIONAL greeting$ = "Hello", OPTIONAL times% = 1)
    FOR i% = 1 TO times%
        PRINT greeting$; ", "; who$
    NEXT
END SUB

FUNCTION Scale& (v AS LONG, OPTIONAL factor AS LONG = 2)
    Scale& = v * factor
END FUNCTION
```

<!-- expected output -->
```text
Hello, Ada
Hi, Bob
Hi, Bob
 6  30
```

ละ argument ท้ายๆ ได้ ค่าเริ่มต้นเป็นนิพจน์อะไรก็ได้ที่ใช้ได้ในจุดที่เรียก
procedure

### `_CONTINUE`

<!-- docs-test: output -->
```basic
FOR i = 1 TO 5
    IF i MOD 2 = 0 THEN _CONTINUE
    PRINT i;
NEXT
```

<!-- expected output -->
```text
 1  3  5
```

ข้ามไปรอบถัดไปของ loop `FOR`, `DO` หรือ `WHILE` ชั้นในสุด

### `$ASSERTS` และ `_ASSERT`

<!-- docs-test: output -->
```basic
$ASSERTS
_ASSERT 1 + 1 = 2, "math works"
PRINT "asserts passed"
```

<!-- expected output -->
```text
asserts passed
```

### ไฟล์ source แบบ CP437 หรือ UTF-8

ไฟล์ที่บันทึกจาก QBasic (ไบต์ CP437 เช่นตัวอักษรตีกรอบใน string)
คอมไพล์ได้ตามที่เป็นอยู่และไบต์ไม่ถูกเปลี่ยน ไฟล์ UTF-8 (มีหรือไม่มี BOM)
ก็ใช้ได้

### โมดูลไลบรารีมาตรฐาน: `'$IMPORT:'name'`

<!-- docs-test: output -->
```basic
'$IMPORT:'url'
PRINT Url_Encode("a b&c")
```

<!-- expected output -->
```text
a%20b%26c
```

วางบรรทัดนี้ตรงไหนของไฟล์หลักก็ได้ ส่วนประกาศของแต่ละโมดูลจะถูกวางไว้
ก่อนโปรแกรม และ procedure ของโมดูลจะถูกวางไว้หลังโปรแกรม ดังนั้น
`DIM SHARED`, TYPE และ SUB ของโมดูลใช้ได้ไม่ว่าบรรทัด import จะอยู่ตรงไหน
ดู[ไลบรารีมาตรฐาน](stdlib.md)

### การเรียก method บนค่าของ TYPE

<!-- docs-test: output -->
```basic
TYPE Point
    x AS SINGLE
    y AS SINGLE
END TYPE

DIM p AS Point
p.Move 3, 4                    ' Point_Move p, 3, 4
PRINT p.x; p.y; p.Length       ' Point_Length(p)
PRINT p.Label$("p")            ' Point_Label$(p, "p")
SYSTEM

SUB Point_Move (pt AS Point, dx AS SINGLE, dy AS SINGLE)
    pt.x = pt.x + dx: pt.y = pt.y + dy
END SUB

FUNCTION Point_Length! (pt AS Point)
    Point_Length! = SQR(pt.x * pt.x + pt.y * pt.y)
END FUNCTION

FUNCTION Point_Label$ (pt AS Point, label AS STRING)
    Point_Label$ = label + "(" + LTRIM$(STR$(pt.x)) + ", " + LTRIM$(STR$(pt.y)) + ")"
END FUNCTION
```

```text
 3  4  5
p(3, 4)
```

เมื่อตัวแปร พารามิเตอร์ สมาชิกของ array หรือ field มีชนิดเป็น TYPE `T` ที่ไม่มี
field ชื่อนั้น `x.Name(args)` จะเรียก `T_Name(x, args)` ถ้าไม่มีวงเล็บ คำสั่ง
`x.Add "a"` จะเรียก `T_Add x, "a"` และ `x.Clear` เรียก `T_Clear x` ส่วนในนิพจน์
`x.Count` เรียก `T_Count(x)` field จริงมาก่อนเสมอ โปรแกรมเดิมจึงไม่เปลี่ยน และ
method ของ CLASS มาก่อน procedure ชื่อเดียวกัน TYPE ของไลบรารี `List`, `Dict`,
`Set`, `Url` และ `Result` ใช้งานแบบนี้ (`names.Add "Ann"`,
`PRINT names.Join(", ")`) ดู[ไลบรารีมาตรฐาน](stdlib.md)

### CLASS (แปลงเป็นโค้ดธรรมดาก่อนคอมไพล์ ใช้คู่กับ `'$IMPORT:'oop.class'`)

```basic
'$IMPORT:'oop.class'
CLASS Dog
    Name AS STRING * 32
    CONSTRUCTOR (petName AS STRING)
        ME.Name = petName
    END CONSTRUCTOR
END CLASS
```

`CLASS ... END CLASS` ที่มี field, `CONSTRUCTOR`, สมาชิกแบบ
`METHOD`/`SUB`/`FUNCTION`, `EXTENDS` และ `IMPLEMENTS` จะถูกเขียนใหม่เป็น TYPE
กับ procedure ก่อนคอมไพล์ class แม่ต้องประกาศก่อน class ที่ `EXTENDS` มัน ส่วน SUB ใช้ class ที่ประกาศทีหลังได้
ส่วนขยายในหน้านี้ (`TRY`, `FOR EACH`, `$"..."`, `OPTIONAL` และการเรียก method
ของ object อื่น) ใช้ใน method ได้เหมือนใน SUB
เรียก method โดยไม่ใส่วงเล็บได้ (`pet.Speak`, `pet.Feed 3`, `PRINT pet.Weight`)
เมื่อ class ไม่มี field ชื่อเดียวกัน
`ME` เดี่ยวๆ คือตัว object เอง ใช้ส่งต่อได้ เช่น `Show ME`
`oop.class` (และ `oop.interface`) เก็บ runtime ที่โค้ดที่แปลงแล้วใช้ ส่วน
`'$IMPORT:'qbnex'` ก็ import ให้ด้วย

**การสร้าง object การสืบทอด และการเขียนทับ** `NEW Dog(...)` สร้าง object แล้วเรียก
`CONSTRUCTOR` ให้ ส่วน `DIM d AS NEW Dog(...)` และ `DIM d AS Dog = value` ประกาศพร้อม
กำหนดค่าในบรรทัดเดียว class ลูกมี field, method และ constructor ของ class แม่ครบ method
ที่ลูกเขียนใหม่จะแทนของแม่ รวมถึงตอนที่ method ของแม่เป็นฝ่ายเรียก `SUPER.Name` เรียก
ของแม่ และ `SUPER(...)` เรียก constructor ของแม่

<!-- docs-test: output -->
```basic
'$IMPORT:'oop.class'

CLASS Animal
    Name AS STRING
    Age AS INTEGER

    CONSTRUCTOR (petName AS STRING, petAge AS INTEGER)
        ME.Name = petName
        ME.Age = petAge
    END CONSTRUCTOR

    METHOD Sound () AS STRING
        Sound = "..."
    END METHOD

    METHOD Describe () AS STRING
        Describe = ME.Name + " (age" + STR$(ME.Age) + ") says " + ME.Sound
    END METHOD
END CLASS

CLASS Dog EXTENDS Animal
    Breed AS STRING

    CONSTRUCTOR (petName AS STRING, petAge AS INTEGER, petBreed AS STRING)
        SUPER(petName, petAge)
        ME.Breed = petBreed
    END CONSTRUCTOR

    METHOD Sound () AS STRING
        Sound = "Woof!"
    END METHOD

    METHOD Describe () AS STRING
        Describe = SUPER.Describe + " and is a " + ME.Breed
    END METHOD
END CLASS

DIM pets(1 TO 2) AS Animal, i AS LONG
pets(1) = NEW Animal("Someone", 5)
pets(2) = NEW Dog("Buddy", 3, "Collie")
FOR i = 1 TO 2
    PRINT pets(i).Describe; pets(i) IS Dog
NEXT
```

```text
Someone (age 5) says ... 0 
Buddy (age 3) says Woof! and is a Collie-1 
```

method จะแทนกันเมื่อชื่อ ประเภท และชนิดของพารามิเตอร์ตรงกัน ถ้าพารามิเตอร์ต่างกันถือเป็น
คนละ method และตัวที่ทำงานจะขึ้นกับชนิดของตัวแปร

**object เป็นการอ้างอิง** `b = a` ทำให้ตัวแปรทั้งสองชี้ object เดียวกัน เหมือนใน
JavaScript และ Python ถ้าต้องการสำเนาใช้ `a.Clone` (คัดลอก field ส่วน object ที่ field
ชี้อยู่ยังใช้ร่วมกัน) พารามิเตอร์ก็ได้ object ตัวเดียวกัน procedure จึงแก้ field ได้ แต่การให้
พารามิเตอร์ชี้ object อื่นไม่เปลี่ยนตัวแปรของผู้เรียก FUNCTION หรือ METHOD คืน object ได้
เช่น `FUNCTION Make (n AS LONG) AS Dog` และเรียกต่อกันได้ เช่น `list.First.Rename "x"`

<!-- docs-test: output -->
```basic
'$IMPORT:'oop.class'

CLASS Node
    Value AS LONG
    NextNode AS Node
END CLASS

DIM a AS Node, b AS Node, c AS Node
a = NEW Node
a.Value = 1
b = a
b.Value = 2
c = a.Clone
c.Value = 3
PRINT a.Value; c.Value; a = b; a = c
PRINT a.NextNode = NOTHING
a.NextNode = c
PRINT a.NextNode.Value
```

```text
 2  3 -1  0 
-1 
 3 
```

- `NOTHING` คือไม่มี object การใช้ field หรือ method ของมันเป็น error 91
  "The object is NOTHING"
- `a = b` และ `a <> b` ในนิพจน์ หรือ `a IS b` และ `a IS NOT b` บอกว่าชี้ object เดียวกันหรือไม่
  ส่วน `a IS Dog` บอกว่าเป็น `Dog` หรือ class ที่สืบทอดจากมันหรือไม่
- `DIM d AS Dog` ใช้ได้ทันทีเหมือนเดิม object ถูกสร้างเมื่อใช้ครั้งแรกโดยไม่เรียก constructor
  field ที่เป็น class ถูกสร้างพร้อม object ที่มีมัน ยกเว้นแบบที่จะสร้างต่อไม่รู้จบ
  (`NextNode AS Node` ใน `Node`) จะเริ่มเป็น `NOTHING`
- เก็บ object ของ class ลูกในที่ที่ประกาศเป็น class แม่ได้ ส่วนทางกลับกัน `d = a` เมื่อ
  `d AS Dog` และ `a AS Animal` จะตรวจตอนโปรแกรมทำงาน เป็น error 13 ถ้า object นั้นไม่ใช่ `Dog`
- หน่วยความจำของ object ถูกคืนเมื่อไม่มีอะไรชี้มันแล้ว object ที่ชี้กันเป็นวงจะอยู่จนจบโปรแกรม
  ถ้าต้องการคืนก่อนให้กำหนด field ตัวหนึ่งเป็น `NOTHING`
- object ไม่มีที่อยู่และขนาดตายตัว จึงใช้กับ `GET`, `PUT`, `_MEM`, `VARPTR` และ `COMMON` ไม่ได้

**Property และสมาชิก STATIC** `PROPERTY GET` ทำงานเมื่ออ่านค่า และ `PROPERTY SET` ทำงานเมื่อ
กำหนดค่า ถ้าไม่มี `PROPERTY SET` จะอ่านได้อย่างเดียว ถ้าเขียนแค่ `PROPERTY Name AS type` จะเท่ากับ
`PROPERTY GET` field แบบ `STATIC` เป็นของ class ส่วน `STATIC SUB`, `FUNCTION` หรือ `METHOD`
เรียกได้โดยไม่ต้องมี object (ไม่มี `ME`) ใช้ผ่านชื่อ class ส่วน `EXIT METHOD`, `EXIT PROPERTY`
และ `EXIT CONSTRUCTOR` ใช้ออกก่อนจบ

<!-- docs-test: output -->
```basic
'$IMPORT:'oop.class'

CLASS Account
    Amount AS DOUBLE
    STATIC Count AS LONG = 0

    CONSTRUCTOR (start AS DOUBLE)
        ME.Amount = start
        Account.Count = Account.Count + 1
    END CONSTRUCTOR

    PROPERTY GET Balance AS DOUBLE
        Balance = ME.Amount
    END PROPERTY

    PROPERTY SET Balance (value AS DOUBLE)
        IF value < 0 THEN EXIT PROPERTY
        ME.Amount = value
    END PROPERTY

    STATIC FUNCTION Empty () AS Account
        Empty = NEW Account(0)
    END FUNCTION
END CLASS

DIM a AS NEW Account(100), b AS Account
b = Account.Empty
b.Balance = 50
b.Balance = -1
PRINT a.Balance; b.Balance; Account.Count
```

```text
 100  50  2 
```

`QBNEX_ObjectClassName$(pet.Header)` ให้ชื่อ class ของ object และ
`QBNEX_ObjectIs&(pet.Header, "Animal")` ตรวจจากชื่อ

**Interface** `IMPLEMENTS IPet` ใน class บอกว่า class นั้นมี method ของ `IPet`
ตรวจได้ด้วย `QBNEX_Implements&(pet.Header.ClassID, "IPet")`

**Runtime API** (field แรกของทุก object คือ `Header`):

- `QBNEX_RegisterClass&(className$, baseClassID&)` - ลงทะเบียน class
- `QBNEX_FindClass&(className$)` - หา class จากชื่อ
- `QBNEX_RegisterMethod(classID, methodName$, slot)` - ลงทะเบียน method
- `QBNEX_RegisterInterface(classID, interfaceName$)` - ลงทะเบียน interface
- `QBNEX_ObjectInit(header, classID)` - เตรียม object
- `QBNEX_ObjectClassName$(header)` - ชื่อ class ของ object
- `QBNEX_ObjectIs&(header, className$)` - ตรวจว่าเป็น class นี้หรือสืบทอดมา
- `QBNEX_Implements&(classID, interfaceName$)` - ตรวจว่ามี interface นี้
- `QBNEX_FindMethodSlot&(classID, methodName$)` - หาช่องของ method

### `DECLARE LIBRARY`, `_FLOAT`, `_MEM`

ใช้ได้เหมือน QB64 ฟังก์ชันภายนอกถูกเรียกผ่าน
`crates/engine/ffi` (calling convention แบบ Win64, System V x86-64 และ AArch64
รวมถึงแบบ AArch64 ของ Apple จึงใช้ได้บน Windows, Linux และ macOS)
ส่วน `_FLOAT` เป็นเลขทศนิยม 80-bit ที่คำนวณด้วยซอฟต์แวร์ได้ผลตรงเป๊ะ

## วางแผนไว้

ออกแบบแล้วแต่ยังไม่อยู่ในคอมไพเลอร์ (เครื่องมือ editor รู้จักบางคำแล้ว)

<!-- docs-test: compile-error -->
```basic
_THROW 5, "bad argument"
```

<!-- docs-test: compile-error -->
```basic
DIM primes() AS LONG = {2, 3, 5, 7}
```

<!-- docs-test: compile-error -->
```basic
n& = _SPLIT("a,b,c", ",", parts$())
PRINT _JOIN$(parts$(), " | "), _REPLACE$("a-b", "-", "+"), _ULEN("ก")
```

<!-- docs-test: compile-error -->
```basic
x = 1
x += 2
```

- `_THROW code[, message$]` (ตอนนี้ใช้ `ERROR code`)
- array literal และ array ภายใน TYPE (string ความยาวไม่คงที่ใน TYPE ใช้ได้แล้ว:
  `nm AS STRING`)
- ตัวช่วย string `_SPLIT`, `_JOIN$`, `_REPLACE$`, `_STARTSWITH`,
  `_ENDSWITH`, `_FORMAT$` และตัวช่วย UTF-8 `_ULEN`, `_UMID$`, `_UCHR$`,
  `_UASC` (ตอนนี้ใช้โมดูล [`strings`](stdlib.md#strings),
  [`utf8`](stdlib.md#utf8) และ [`regex`](stdlib.md#regex) แทน)
- `_LIST` / `_DICT` ในตัวภาษา (ตอนนี้ใช้โมดูล [`collections`](stdlib.md#collections))
- `_REGEX`, `_RANDOMSEED` และ UUID แบบ built-in
- function pointer (`@SubName`) และ overload ตามชนิด
- `x += 1` (รวม `-=`, `*=`, `/=`), บรรทัด comment แบบ `# comment` และ
  `IMPORT module` ที่ไม่ใช้รูป `'$IMPORT:`
