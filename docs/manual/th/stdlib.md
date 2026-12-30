# ไลบรารีมาตรฐาน

[สารบัญคู่มือ](../README.md) · [English](../en/stdlib.md)

ไลบรารีมาตรฐานเป็นโค้ด BASIC อยู่ใน `compiler/stdlib` และ import ทีละโมดูลด้วยชื่อสั้นๆ

```basic
'$IMPORT:'collections'
'$IMPORT:'regex'
```

วางบรรทัด import ตรงไหนของไฟล์หลักก็ได้ (ดู[ส่วนขยายของภาษา](language.md#โมดูลไลบรารีมาตรฐาน-importname))
แต่ละโมดูลถูกโหลดเพียงครั้งเดียว จะ import ในลำดับใดก็ได้ และแม้โมดูลอื่นจะ
import โมดูลนั้นซ้ำก็ไม่เป็นไร `'$IMPORT:'qbnex'` import ทุกโมดูลของไลบรารีมาตรฐานในครั้งเดียว
(โมดูลของ [package](packages.md) ต้อง import ด้วยชื่อ)

<!-- docs-test: output -->
```basic
'$IMPORT:'qbnex'
DIM words AS List
words.Split "pear fig apple", " "
words.Sort
PRINT words.Join(" "); " "; Str_PadLeft("7", 3, "0"); " "; Path_Ext("game.bas")
```

<!-- expected output -->
```text
apple fig pear 007 .bas
```

procedure ตั้งชื่อแบบ `Module_Name` (`Str_Replace`, `Regex_Test`) ตอนประกาศจะมี
suffix บอกชนิดติดอยู่ (`Str_Replace$`) แต่ตอนเรียกไม่ต้องใส่ หน้านี้จึงเขียนแบบไม่มี
suffix เช่น `Str_Trim(s$)`, `names.Get(0)`, `LastError` จะใส่ suffix ก็ยังได้
ตัวแปรที่รับผลเป็นข้อความต้องเป็นชนิดข้อความ คือประกาศด้วย `DIM name AS STRING`
หรือใส่ `$` ท้ายชื่อ (`name$ = names.Get(0)`)
TYPE ของไลบรารี `List`, `Dict`, `Set`, `Url` และ `Result` ใช้ผ่าน
[การเรียก method](language.md#การเรียก-method-บนค่าของ-type):
`names.Add "Ann"` คือ `List_Add names, "Ann"` และ `names.Count` คือ
`List_Count(names)` เขียนแบบไหนก็ได้ language server จะแสดงบรรทัดประกาศและ
ชื่อโมดูลของ procedure ในไลบรารีเมื่อเอาเมาส์ไปชี้

ชื่อของไลบรารีมีเพียงชื่อที่อยู่ในหน้านี้ คอมไพเลอร์เปลี่ยนชื่อพารามิเตอร์และตัวแปรภายใน
procedure ของไลบรารีเป็น `QBNexLib_<ชื่อ>` โปรแกรมของคุณจึงตั้ง `FUNCTION count`,
`SUB p` หรือ `CONST sep` ของตัวเองได้ไม่ว่าจะ import โมดูลใด ชื่อที่ขึ้นต้นด้วย
`QBNexLib_` สงวนไว้สำหรับเรื่องนี้ โปรแกรมจึงใช้ไม่ได้ ถ้าชื่อของคุณไปซ้ำกับชื่อสาธารณะของ
โมดูลที่ import (`TYPE List`, `FUNCTION Str_Trim$`) ข้อความ error จะบอกว่าเป็นชื่อของโมดูลไหน

สถานะ: ทุกโมดูลในหน้านี้ **ใช้ได้แล้ว** โมดูล native (`regex`, `hash`, `zip`,
`http`, `ws`, `utf8`, `datetime`) เรียกไลบรารี Rust `crates/runtime/ext` (Rust ล้วน
ไม่ใช้ OpenSSL) ซึ่งถูกลิงก์เข้าไปในโปรแกรม native ทุกตัว โมดูลกลุ่มนี้ใช้ไม่ได้ใน
[รุ่นเว็บ](web.md) ส่วนโมดูลที่เขียนด้วย BASIC ใช้ได้ทั้งในโปรแกรม native และในรุ่นเว็บ

โมดูล AI (`tensor`, `nn`, `ml`, `vision`, `onnx`, `llm`, `ai`, `dfai`) และ
`dataframe` ไม่ได้อยู่ในตัวคอมไพเลอร์ แต่เป็น [package](packages.md) ชื่อ `mlkit` และ
`dataframe` ติดตั้งครั้งเดียวด้วย `qbit install mlkit dataframe` แล้ว import แบบเดียวกัน
คำอธิบายยังอยู่ในหน้านี้ โปรแกรมที่ import โมดูลเหล่านี้จะได้ไฟล์ไลบรารีของ package
(`qb_mlkit.dll`, `libqb_mlkit.so`, `libqb_mlkit.dylib`) คัดลอกไปวางข้างโปรแกรมที่ build

ตัวอย่างโปรแกรมเต็มที่ใช้ทุกโมดูล (นับคำ, JSON, อ่าน log ด้วย regex, CSV, สำรองไฟล์เป็น zip
พร้อม checksum, ปฏิทิน, HTTP, neural network, computer vision และอื่นๆ) อยู่ใน [`examples/stdlib`](../../../examples/stdlib/README.md)

## ภาพรวม

| โมดูล | ทำอะไร |
| --- | --- |
| [`core`](#core) | `LastError`: สาเหตุที่การเรียกไลบรารีครั้งล่าสุดล้มเหลว (ใช้ร่วมกันทุกโมดูล) |
| [`collections`](#collections) | `List`, `Dict` และ `Set` ของ string |
| [`strings`](#strings) | ตัวช่วยจัดการข้อความ `Str_*`: มีอยู่ใน, ขึ้นต้น/ลงท้ายด้วย, แทนที่, ตัดช่องว่าง, เติมให้ครบ, ทำซ้ำ |
| [`json`](#json) | JSON ตาม RFC 8259: parse, อ่านด้วย path, สร้าง, แปลงกลับเป็นข้อความ |
| [`url`](#url) | TYPE `Url` (แยกส่วน, query, ประกอบกลับ), encode/decode, การ resolve ตาม RFC 3986 |
| [`path`](#path) | path ของไฟล์: ต่อ path, ชื่อไฟล์, โฟลเดอร์, นามสกุล, ตรวจว่ามีอยู่ |
| [`csv`](#csv) | แปลงแถว CSV หนึ่งแถว (RFC 4180) กับ `List` ไปมา |
| [`math`](#math) | `Math_Min`, `Math_Max`, `Math_Clamp`, `Math_Lerp`, `Math_Pi`, แปลงองศา/เรเดียน |
| [`sys`](#sys) | แพลตฟอร์ม, environment variable, โฟลเดอร์ home, argument ของ command line |
| [`result`](#result) | TYPE `Result`: ค่าหรือ error ที่ส่งกลับจาก SUB ที่เขียนเอง |
| [`regex`](#regex) | regular expression (native) |
| [`hash`](#hash) | MD5, SHA-1/256/512, CRC32, Base64, hex (native) |
| [`zip`](#zip) | อ่าน แตก และสร้างไฟล์ zip (native) |
| [`http`](#http) | HTTP/HTTPS client (native) |
| [`ws`](#ws) | client ของ WebSocket ทั้ง `ws://` และ `wss://` (native) |
| [`utf8`](#utf8) | ข้อความ UTF-8 แบบนับเป็นตัวอักษร, ตัวพิมพ์ใหญ่เล็ก, normalization, CP437 (native) |
| [`datetime`](#datetime) | วันเวลาในรูปมิลลิวินาทีนับจากปี 1970: ISO 8601, จัดรูปแบบ, parse, แยกส่วน (native) |
| [`tensor`](#tensor) | array หลายมิติแบบ NumPy พร้อม autograd แบบ PyTorch เทรนบน GPU ได้ (package `mlkit`) |
| [`nn`](#nn) | neural network: layer (รวม RNN, LSTM, GRU), loss, optimizer, การเทรน, น้ำหนักแบบ safetensors (package `mlkit`) |
| [`ml`](#ml) | machine learning แบบดั้งเดิมสไตล์ scikit-learn: โมเดล, แบ่งข้อมูล, ตัววัดผล (package `mlkit`) |
| [`vision`](#vision) | ภาพและ computer vision แบบ OpenCV และ torchvision ตรวจจับวัตถุด้วย YOLO (package `mlkit`) |
| [`dataframe`](#dataframe) | ตารางที่มีชื่อคอลัมน์แบบ pandas: ไฟล์ CSV และ Excel, กรอง, group by, merge, กราฟ SVG และ PNG, ตัวเลขในรูปข้อความ (package `dataframe`) |
| [`onnx`](#onnx) | รันโมเดลที่ export เป็น ONNX จาก PyTorch, TensorFlow หรือ scikit-learn (package `mlkit`) |
| [`llm`](#llm) | โมเดลภาษา: tokenizer, เทรน GPT, น้ำหนัก GPT-2, สร้างข้อความ (package `mlkit`) |
| [`ai`](#ai) | TYPE `AI`: คุยกับโมเดลในเครื่องหรือบริการออนไลน์ (Anthropic, OpenAI, Gemini, Ollama, ...) ในไม่กี่บรรทัด (package `mlkit`) |
| `dfai` | แปลง data frame กับ tensor ไปมา (package `mlkit` import `tensor` และ `dataframe` ให้) |
| `qbnex` | ทุกโมดูลของไลบรารีมาตรฐานใน import เดียว (package ต้อง import ด้วยชื่อ) |

`ext` เป็นส่วนเชื่อมต่อที่โมดูล native ใช้ร่วมกัน และ `oop.class` /
`oop.interface` เป็น runtime ที่ [CLASS](language.md) ใช้ โปรแกรมไม่ต้องเรียกโมดูลเหล่านี้โดยตรง

## core

ทุกโมดูลแจ้ง error แบบเดียวกัน: การเรียกที่ล้มเหลวจะคืน 0 หรือ string ว่าง
และตั้ง `LastError` เป็นสาเหตุ ส่วนการเรียกแบบเดียวกันที่สำเร็จจะตั้งกลับเป็น "" คำสั่งที่ไม่มีอะไรให้ล้มเหลว
(`Path_Base`, `Str_Trim`, `Utf8_Len`, `Hash_Crc32`, ...) จะไม่แตะค่านี้ จึงควรดู `LastError`
ทันทีหลังคำสั่งที่ต้องการตรวจ ทุกโมดูล import `core`

<!-- docs-test: output -->
```basic
'$IMPORT:'url'
DIM u AS Url
u.Parse "http://example.com:99999/"
PRINT u.port; "["; LastError; "]"
u.Parse "http://example.com:80/"
PRINT u.port; "["; LastError; "]"
```

<!-- expected output -->
```text
 0 [invalid port: 99999]
 80 []
```

## collections

<!-- docs-test: output -->
```basic
'$IMPORT:'collections'
DIM fruit AS List
fruit.Add "pear": fruit.Add "fig"
fruit.Insert 0, "apple"
PRINT fruit.Count; fruit.Get(0); " "; fruit.Get(-1)
fruit.Sort
PRINT fruit.Join(", ")
PRINT fruit.IndexOf("fig"); fruit.Has("kiwi")
last$ = fruit.Pop
PRINT last$; fruit.Count
fruit.Split "a,b,c"
PRINT fruit.Join(" | ")

DIM ages AS Dict
ages.Set "Ann", "42": ages.Set "Bob", "7"
PRINT ages.Get("Ann"); " "; ages.Get("Zed", "?")
PRINT ages.Has("Bob"); ages.Has("Zed")
FOR i = 0 TO ages.Count - 1
    PRINT ages.Key(i); "="; ages.Value(i)
NEXT

DIM seen AS Set
seen.Add "x": seen.Add "y": seen.Add "x"
PRINT seen.Count; seen.Join
```

<!-- expected output -->
```text
 3 apple fig
apple, fig, pear
 1  0
pear 2
a | b | c
42 ?
-1  0
Ann=42
Bob=7
 2 x, y
```

ตัวแปร `List`, `Dict` หรือ `Set` ที่ประกาศใหม่ใช้ได้ทันที (ไม่ต้อง init)
ทุกรายการเป็น string: เก็บตัวเลขด้วย `STR$` และอ่านกลับด้วย `VAL` index
เริ่มที่ 0 และ index ติดลบนับจากท้าย (-1 = รายการสุดท้าย) สำเนา (`b = a`)
คือ collection เดียวกัน เหมือนใน Python เมื่อมีรายการแรกแล้ว
(สำเนาของตัวแปรที่ยังไม่เคยใช้เป็น collection แยกของมันเอง) `Free` คืนหน่วยความจำก่อนเวลา
ถ้าไม่เรียก หน่วยความจำจะอยู่จนจบโปรแกรม list ใช้เป็น field ใน TYPE ที่เขียนเอง
เป็นสมาชิกของ array และเป็นพารามิเตอร์ของ SUB ได้

- **List**: `Add item$`, `Insert index, item$`, `Count`, `Get$(index)` (ได้ ""
  เมื่อ index อยู่นอก list), `Set index, item$`, `Pop$` (เอารายการสุดท้ายออกและ
  คืนค่านั้น `Pop$(0)` คือรายการแรก), `RemoveAt index`, `Remove item$` (รายการแรก
  ที่เท่ากัน), `IndexOf(item$)` (-1 เมื่อไม่มี), `Has(item$)`, `Join$(sep$)`
  (ค่าเริ่มต้น `", "`), `Split text$, sep$` (แทนที่รายการเดิมทั้งหมด ค่าเริ่มต้น
  `","` ถ้าเป็น "" จะแยกทีละตัวอักษร), `Sort` (เรียงตามไบต์ `Sort -1` เรียงจากมาก
  ไปน้อย), `Reverse`, `Clear`, `Free` ทำ stack ได้ด้วย `Add` + `Pop$` ทำ queue
  ด้วย `Add` + `Pop$(0)` และต่อ string ทีละส่วนด้วย `Add` + `Join$("")` การเพิ่ม
  การอ่านด้วย index และการเอาออกที่หัวหรือท้ายใช้เวลาเท่าเดิมไม่ว่า list จะยาวแค่ไหน ส่วน list
  ของข้อความสั้นที่ถูกค้นบ่อยจะได้ดัชนี hash แบบเดียวกับ `Dict`
- **Dict**: `Set key$, value$` (key ใหม่ต่อท้าย key เก็บลำดับตามที่ใส่),
  `Get$(key$, fallback$)`, `Has(key$)`, `Remove key$`, `Count`, `Key$(index)`,
  `Value$(index)`, `Clear`, `Free`
- **Set**: `Add item$` (เพิ่มเฉพาะเมื่อยังไม่มี), `Has(item$)`, `Remove item$`,
  `Count`, `Join$(sep$)` (ตามลำดับที่ใส่), `Clear`, `Free`

## strings

<!-- docs-test: output -->
```basic
'$IMPORT:'strings'
t$ = Str_Trim("   hello world  ")
PRINT "["; t$; "]"
PRINT Str_Has(t$, "lo w"); Str_StartsWith(t$, "he"); Str_EndsWith(t$, "x")
PRINT Str_Replace("a-b-c", "-", "+")
PRINT Str_PadLeft("7", 3, "0"); " "; Str_PadRight("ab", 5, "."); "|"
PRINT Str_Repeat("ab", 3)
```

<!-- expected output -->
```text
[hello world]
-1 -1  0
a+b+c
007 ab...|
ababab
```

`Str_Has` ("" อยู่ในทุกข้อความ), `Str_StartsWith`, `Str_EndsWith`,
`Str_Replace` (แทนที่ทุกจุดที่ตรง), `Str_Trim` (ตัดช่องว่าง tab และขึ้นบรรทัดใหม่
ออกทั้งสองด้าน), `Str_PadLeft` / `Str_PadRight` (ค่าเริ่มต้นเติมด้วยช่องว่าง),
`Str_Repeat` การแยกและต่อข้อความใช้ `List.Split` และ `List.Join`
([collections](#collections)) ส่วนการจัดการข้อความทีละตัวอักษรอยู่ใน [utf8](#utf8)

## json

<!-- docs-test: output -->
```basic
'$IMPORT:'json'
q$ = CHR$(34)                                 ' QBasic strings have no escapes
text$ = "{'name': 'QBNex', 'tags': ['basic', 3], 'user': {'age': 42, 'admin': true}}"
FOR i = 1 TO LEN(text$)                       ' turn every ' into "
    IF MID$(text$, i, 1) = "'" THEN MID$(text$, i, 1) = q$
NEXT
root = Json_Parse(text$)
IF root = 0 THEN PRINT LastError; " at byte"; Json_ErrorPos: END
PRINT Json_Str(root, "name")
PRINT Json_Num(root, "user.age"); Json_Bool(root, "user.admin")
PRINT Json_Type(root, "tags"); Json_Count(root, "tags")
PRINT Json_Str(root, "tags[0]"); " "; Json_Str(root, "tags.1")
PRINT Json_Key(root, 2); Json_Has(root, "user.email")
o = Json_Object
Json_SetStr o, "name", "Ann"
Json_SetNum o, "age", 42
a = Json_Array
Json_PushStr a, "x": Json_PushBool a, 0
Json_Set o, "list", a
PRINT Json_Stringify(o)
Json_Free o: Json_Free root
```

<!-- expected output -->
```text
QBNex
 42 -1
array 2
basic 3
user 0
{"name":"Ann","age":42,"list":["x",false]}
```

ค่าทุกค่าเป็น handle (LONG, 0 = ไม่มี) อ่านค่าด้วย path ที่ประกอบด้วยชื่อสมาชิก
และ index ที่เริ่มจาก 0 เช่น `"user.tags.0"` หรือ `"items[2].id"` (`""` คือค่านั้นเอง)
สมาชิกที่ชื่อมี `.`, `[` หรือ `]` อยู่ในตัว อ่านด้วยชื่อนั้นได้เลย (`"example.com"`)
เว้นแต่อ่านเป็นขั้นตามจุดแล้วเจอค่าเช่นกัน ส่วนสมาชิกที่ชื่อว่างเข้าถึงได้ด้วย `Json_Key` กับ `Json_Count` เท่านั้น

- **Parse**: `Json_Parse(text$)` คืน root หรือคืน 0 พร้อม `LastError` และ
  `Json_ErrorPos` (ตำแหน่งไบต์เริ่มที่ 1) string เป็นไบต์: escape `\uXXXX`
  (รวม surrogate pair) กลายเป็น UTF-8 ตัวเลขตาม grammar อย่างเคร่งครัด ซ้อนได้ลึกสุด
  500 ชั้น และการ parse ที่ล้มเหลวจะไม่เหลือค่าค้างไว้
- **อ่าน**: `Json_Get(v, path$)` (handle), `Json_Str` (string ได้ข้อความของมัน
  ตัวเลขหรือ `true`/`false` ได้ข้อความ JSON ส่วน null หรือไม่มีค่าได้ ""),
  `Json_Num`, `Json_Bool`, `Json_Type` (`"object"`, `"array"`, `"string"`,
  `"number"`, `"boolean"`, `"null"` และ "" เมื่อไม่มีค่า), `Json_Has`,
  `Json_Count`, `Json_Key(v, index[, path$])`
- **สร้าง**: `Json_Object`, `Json_Array`, `Json_Set` (ค่าที่เป็น object หรือ
  array), `Json_SetStr`, `Json_SetNum`, `Json_SetBool`, `Json_SetNull`,
  `Json_Remove`, `Json_Push`, `Json_PushStr`, `Json_PushNum`, `Json_PushBool`
  object เก็บลำดับสมาชิกไว้ การตั้งค่า key ที่มีอยู่แล้วจะแทนค่าเดิม และการเพิ่มค่าที่
  อยู่ใน array หรือ object อื่นอยู่แล้วจะเพิ่มเป็นสำเนา
- **เขียน**: `Json_Stringify(v)` ส่วน `Json_Stringify(v, 2)` ย่อหน้าทีละ 2 ช่อง
  NaN และค่าอนันต์เขียนเป็น `null` ไบต์ที่ไม่ใช่ UTF-8 ที่ถูกต้องเขียนเป็น `\ufffd`
  ตัวเลขที่ parse มาเมื่อแปลงกลับจะได้ข้อความเดิมทุกตัวอักษร
- **หน่วยความจำ**: มีค่าอยู่พร้อมกันได้สูงสุด 16,777,215 ค่า (ค่าละราว 200 ไบต์) ให้เก็บ handle
  ใน `LONG` หรือตัวแปรที่ไม่ระบุชนิด เพราะ `INTEGER` เก็บได้ถึง 32767 เท่านั้น `Json_Free v` คืนค่านั้น
  พร้อมทุกค่าที่อยู่ข้างใน (ถอดออกจาก parent ก่อน) และ `Json_FreeAll` คืนทุกค่า
  เมื่อ pool เต็ม `Json_Parse`, `Json_Object` และ `Json_Array` คืน 0 ส่วน `Json_Set...`
  และ `Json_Push...` จะไม่เพิ่มอะไรเลย (สำเนาได้ครบทั้งก้อนหรือไม่ได้เลย) และ `LastError`
  เป็น "out of JSON value space" `LastError` ยังบอกด้วยเมื่อตั้งสมาชิกบนค่าที่ไม่ใช่ object
  หรือเพิ่มค่าลงในสิ่งที่ไม่ใช่ array

## url

<!-- docs-test: output -->
```basic
'$IMPORT:'url'
DIM u AS Url
u.Parse "https://user@Example.com:8080/a/b.txt?q=1&s=a+b#top"
PRINT u.hostname; u.port; u.pathname; " "; u.hash
PRINT u.Query("s")
u.SetQuery "q", "two words"
PRINT u.Format
PRINT Url_Encode("a b/c"); " "; Url_Decode("a%20b")
PRINT Url_Resolve("http://a/b/c/d;p?q", "../g")
PRINT Url_FromPath("C:\My Files\a.txt")
```

<!-- expected output -->
```text
example.com 8080 /a/b.txt #top
a b
https://user@example.com:8080/a/b.txt?q=two%20words&s=a+b#top
a%20b%2Fc a b
http://a/b/g
file:///C:/My%20Files/a.txt
```

field ของ `Url` ตั้งชื่อตาม `URL` ของ JavaScript: `href`, `protocol`
(`"https:"`), `username`, `password`, `hostname`, `port` (LONG), `pathname`,
`search`, `hash`, `host`, `origin` ทุก field เป็น string ความยาวแปรผัน
ส่วนประกอบยาวเท่าใดก็เก็บได้ครบ method: `Parse text$`, `Query$(key$)` (ถอดรหัส
ให้แล้ว `+` คือช่องว่าง), `SetQuery key$, value$` (แทนค่า key เดิมหรือต่อท้าย
และอัปเดต `search` กับ `href`), `Format$` port ที่ไม่ใช่ตัวเลข 0 ถึง 65535
ถือเป็น error: `port` เป็น 0 และ `LastError` บอกสาเหตุ

`Url_Encode` encode ทุกตัวยกเว้นตัวอักษร unreserved ตาม RFC 3986 (เหมือน
`encodeURIComponent` ของ JavaScript), `Url_Decode` ถอด `%XX`,
`Url_Resolve(base$, ref$)` resolve reference (RFC 3986 หัวข้อ 5.2 เหมือน
`urljoin` ของ Python) และ `Url_FromPath` / `Url_ToPath` แปลงระหว่าง path
ของไฟล์กับ URL แบบ `file:///` (path แบบ relative เริ่มจากโฟลเดอร์ปัจจุบัน ไบต์ที่ใส่ใน path
ของ URL ไม่ได้จะเขียนเป็น `%XX` และ `\\server\share` เป็น `file://server/share`)

## path

<!-- docs-test: output -->
```basic
'$IMPORT:'path'
f$ = Path_Join("docs", "manual", "stdlib.md")   ' docs\manual\stdlib.md on Windows
PRINT Path_Base(f$); " "; Path_Stem(f$); " "; Path_Ext(f$)
PRINT Path_Dir(f$) = Path_Join("docs", "manual")
PRINT f$ = "docs" + Path_Sep + "manual" + Path_Sep + "stdlib.md"
PRINT Path_Exists("no-such-file.txt")
```

<!-- expected output -->
```text
stdlib.md stdlib .md
-1
-1
 0
```

รับได้ทั้ง `/` และ `\` ผลลัพธ์ใช้ตัวคั่นของเครื่อง (`Path_Sep`: `\` บน Windows
และ `/` บนระบบอื่น) `Path_Join` รับ 2 ถึง 4 ส่วน และทำงานเหมือน `os.path.join` ของ Python:
ส่วนที่เริ่มจาก root (`/x`) จะแทนส่วนก่อนหน้า (คง drive ของ Windows ไว้) และบน Windows
ส่วนที่มี drive อื่น (`D:x`) ก็แทนเช่นกัน นอกจากนี้มี `Path_Normalize`
(ใช้ตัวคั่นของเครื่อง ไม่มีตัวคั่นซ้อน) และ `Path_Exists` (-1 เมื่อเป็นไฟล์หรือโฟลเดอร์)

## csv

<!-- docs-test: output -->
```basic
'$IMPORT:'csv'
DIM row AS List
row.Add "plain": row.Add "a,b": row.Add "say " + CHR$(34) + "hi" + CHR$(34)
line$ = Csv_Row(row)
PRINT line$
Csv_Parse row, line$
PRINT row.Count; row.Get(2)
Csv_Parse row, "x;y;z", ";"
PRINT row.Join("/")
```

<!-- expected output -->
```text
plain,"a,b","say ""hi"""
 3 say "hi"
x/y/z
```

`Csv_Row(row[, sep$])` เขียนรายการใน `List` เป็นหนึ่งบรรทัด (ช่องที่มีตัวคั่น
เครื่องหมายคำพูด หรือขึ้นบรรทัดใหม่จะถูกครอบด้วยเครื่องหมายคำพูด),
`Csv_Parse row, text$[, sep$]` แทนรายการเดิมด้วย field ของบรรทัดนั้น และ
`Csv_Quote` ครอบช่องเดียว ตาม RFC 4180 เครื่องหมายคำพูดจะเปิด field แบบครอบเฉพาะเมื่ออยู่ต้น field
`sep$` ยาวเกินหนึ่งตัวอักษรได้ ส่วน `sep$` ว่างเป็น error 5 การ import `csv` จะ import `collections` ให้ด้วย

## math

<!-- docs-test: output -->
```basic
'$IMPORT:'math'
PRINT Math_Min(3, 8); Math_Max(3, 8); Math_Clamp(15, 0, 10)
PRINT Math_Lerp(0, 10, .25); Math_Degrees(Math_Pi); Math_Radians(180) = Math_Pi
```

<!-- expected output -->
```text
 3  8  10
 2.5  180 -1
```

`Math_Lerp(a, b, t)` คือ `a + (b - a) * t` ส่วน `Math_Radians` และ
`Math_Degrees` แปลงมุม ฟังก์ชันอื่นมีในตัวภาษาอยู่แล้ว (`ABS`, `SQR`, `INT`, ...)

## sys

<!-- docs-test: run -->
```basic
'$IMPORT:'sys'
PRINT Sys_Platform; Sys_Is64Bit
PRINT Sys_Env("EDITOR", "notepad")
PRINT Sys_HasEnv("PATH"), Sys_Home
PRINT Sys_ArgCount; "arguments after "; Sys_Arg(0)
FOR i = 1 TO Sys_ArgCount: PRINT Sys_Arg(i): NEXT
```

`Sys_Platform` เป็น `"windows"`, `"linux"` หรือ `"macos"`,
`Sys_Env(name$[, fallback$])` อ่าน environment variable, `Sys_HasEnv`
บอกว่าตั้งค่าไว้หรือไม่, `Sys_Home` คือโฟลเดอร์ home ของผู้ใช้, `Sys_Is64Bit`
เป็น -1 ในโปรแกรม 64-bit, `Sys_ArgCount` นับ argument ที่ตามหลังชื่อโปรแกรม และ
`Sys_Arg(index[, fallback$])` คืน argument ตัวนั้น (0 = ตัวโปรแกรม)

## result

<!-- docs-test: output -->
```basic
'$IMPORT:'result'
DIM r AS Result
LoadConfig r, "missing.ini"
IF r.Failed THEN r.Context "starting": PRINT r.Message; r.Code ELSE PRINT r.Value
LoadConfig r, ""
IF r.Failed THEN PRINT r.Message ELSE PRINT r.Value
SYSTEM

SUB LoadConfig (r AS Result, file AS STRING)
    IF file = "" THEN r.Ok "defaults": EXIT SUB
    IF _FILEEXISTS(file) = 0 THEN r.Fail file + " is missing", 53: EXIT SUB
    r.Ok "loaded " + file
END SUB
```

<!-- expected output -->
```text
starting: missing.ini is missing 53
defaults
```

`Result` ใช้ส่งค่ากลับจาก SUB ที่เขียนเองแทนการยก `ERROR` อ่าน field ได้โดยตรง:
`Failed` (-1 หรือ 0), `Value`, `Message`, `Code` และใช้ method ตั้งค่า:
`Ok [value$]` (สำเร็จ ล้าง error ก่อนหน้า), `Fail message$[, code]` (รหัสเริ่มต้น
คือ 1) และ `Context where$` (เติม `"where: "` หน้าข้อความ error เพื่อบอกว่าเกิดที่ไหน)

## regex

<!-- docs-test: output -->
```basic
'$IMPORT:'regex'
PRINT Regex_Test("^\d{3}-\d{4}$", "555-1234")
m$ = Regex_Find("(\w+)@(\w+)\.com", "mail bob@example.com")
PRINT m$; Regex_Pos; Regex_Group(1); " "; Regex_Group(2)
PRINT Regex_Replace("(\d+)", "a1b22", "<$1>")
PRINT Regex_Replace("\d", "a1b22", "#", -1)
DIM parts AS List
Regex_Split "\s*,\s*", "a , b,c", parts
PRINT parts.Join("|")
Regex_FindAll "\d+", "1 22 333", parts
PRINT parts.Count; parts.Get(-1)
```

<!-- expected output -->
```text
-1
bob@example.com 6 bob example
a<1>b<22>
a#b22
a|b|c
 3 333
```

ใช้ syntax ของ crate `regex` ใน Rust: `\d \w \s`, class, `(group)`,
`(?<name>...)`, `(?i)` เพื่อไม่สนตัวพิมพ์ใหญ่เล็ก ไม่มี backreference และ look-around
ตำแหน่งนับเป็นไบต์เริ่มที่ 1 เหมือน `INSTR`

- `Regex_Test(pattern$, text$)`: -1 เมื่อข้อความมีส่วนที่ตรง
- `Regex_Find(pattern$, text$[, start])`: ส่วนที่ตรงส่วนแรกที่ไบต์ `start` หรือหลังจากนั้น
  ("" เมื่อไม่มี) จากนั้น `Regex_Pos` คือตำแหน่งของมัน (0 = ไม่ตรง) และ
  `Regex_Group(n)` คือ group ของมัน (0 = ทั้งส่วนที่ตรง)
- `Regex_Replace(pattern$, text$, replacement$[, firstOnly])`: แทนทุกจุดที่ตรง
  (เฉพาะจุดแรกเมื่อให้ -1) ใน replacement ใช้ `$1`, `${name}` และ `$$` ได้
- `Regex_Split pattern$, text$, parts` และ `Regex_FindAll pattern$, text$, found`
  ใส่ผลลงใน `List`

pattern ที่ผิดจะได้ 0 หรือ "" และ `LastError` บอกสาเหตุ

## hash

<!-- docs-test: output -->
```basic
'$IMPORT:'hash'
PRINT Hash_Sha256("abc")
PRINT Hash_Md5("abc")
PRINT Hash_Sha1("abc")
PRINT LEFT$(Hash_Sha512("abc"), 16)
PRINT LCASE$(HEX$(Hash_Crc32("123456789")))
b$ = Base64_Encode("bytes?>")
PRINT b$; " "; Base64_Encode("bytes?>", -1); " "; Base64_Decode(b$)
PRINT Hex_Encode("AZ"); " "; Hex_Decode("41 42")
```

<!-- expected output -->
```text
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
900150983cd24fb0d6963f7d28e17f72
a9993e364706816aba3e25717850c26c9cd0d89d
ddaf35a193617aba
cbf43926
Ynl0ZXM/Pg== Ynl0ZXM_Pg bytes?>
415a AB
```

digest เป็น hex ตัวพิมพ์เล็กของไบต์ใน string `Hash_Crc32` คืน CRC32 เป็นตัวเลข
(แบบที่ zip และ PNG ใช้) `Base64_Encode(s$, -1)` ใช้ตัวอักษรแบบ URL-safe
และไม่เติม padding ส่วน `Base64_Decode` อ่านได้ทั้งสองแบบและข้ามการขึ้นบรรทัดใหม่
(ข้อความที่ไม่ถูกต้องได้ "" และ `LastError`) `Hex_Decode` ข้ามช่องว่าง

## zip

<!-- docs-test: output -->
```basic
'$IMPORT:'zip'
z& = Zip_Create("out.zip")
Zip_Write z&, "hello.txt", "hello"
Zip_AddFolder z&, "docs/"
Zip_Write z&, "docs/note.txt", "a note"
Zip_Close z&
DIM names AS List
Zip_List "out.zip", names
PRINT names.Join(", ")
PRINT Zip_Read("out.zip", "docs/note.txt")
Zip_Extract "out.zip", "outdir"
PRINT _FILEEXISTS("outdir/docs/note.txt")
x$ = Zip_Read("out.zip", "missing.txt")
PRINT LastError
```

<!-- expected output -->
```text
hello.txt, docs/, docs/note.txt
a note
-1
missing.txt: specified file not found in archive
```

ชื่อสมาชิกใช้ `/` คั่นโฟลเดอร์ `Zip_Create` คืน handle (0 เมื่อเกิด error)
`Zip_Write` เพิ่มสมาชิกจาก string, `Zip_AddFile z&, member$, file$` เพิ่มจากไฟล์
และ `Zip_AddFolder` เพิ่มโฟลเดอร์ว่าง `Zip_Close` เขียนไฟล์ zip ให้เสร็จ
`Zip_List` ใส่ชื่อสมาชิกลงใน `List`, `Zip_Read` คืนสมาชิกหนึ่งตัว และ
`Zip_Extract` เขียนทุกสมาชิกลงในโฟลเดอร์ ชื่อที่ว่าง ชื่อที่ออกนอกโฟลเดอร์ (`../x`) และชื่อที่มีอยู่แล้ว
จะเขียนลงไฟล์ zip ไม่ได้ และ `Zip_Extract` ก็ไม่ยอมแตกชื่อสองแบบแรก สมาชิกที่เสียหายเป็น error
ที่บอกชื่อ และไม่ทิ้งไฟล์ของสมาชิกนั้นไว้ เมื่อเกิด error `LastError` จะบอกสาเหตุ

## http

```basic
'$IMPORT:'http'
page$ = Http_Get("https://example.com/", 5000)           ' 5 s timeout
IF Http_Status <> 200 THEN PRINT "failed:"; Http_Status; LastError ELSE PRINT LEN(page$); "bytes"
PRINT Http_Header("content-type")
reply$ = Http_Post("https://example.com/api", "{}")      ' sent as application/json
reply$ = Http_Request("PUT", "https://example.com/api", "data", "Authorization: Bearer x")
```

การเรียกแต่ละครั้งคืน body ของคำตอบ (เก็บไบต์ได้ทุกค่า) `Http_Status` คือ
status (200, 404, ...) หรือ -1 เมื่อไม่มีคำตอบกลับมา (URL ผิด, ถูกปฏิเสธ, DNS,
TLS, หมดเวลา: ดู `LastError`) `Http_Header(name$)` คืน header หนึ่งตัวของ
คำตอบล่าสุด (ไม่สนตัวพิมพ์ใหญ่เล็ก) และ `Http_Headers` คืนทั้งหมด
`Http_Post(url$, body$[, contentType$[, timeoutMs]])` และ
`Http_Request(method$, url$[, body$[, headers$[, timeoutMs]]])` (headers เป็น
บรรทัด `"Name: value"`) ครบชุด timeout เป็น 0 หมายถึง 30 วินาทีสำหรับทั้ง request
HTTPS ใช้ rustls กับ root certificate ของ Mozilla

redirect จะตามให้เองแบบเดียวกับเบราว์เซอร์ คือหลัง 303 และหลัง 301 หรือ 302 ของ `POST` จะอ่านที่อยู่ใหม่ด้วย
`GET` เมื่อต้องไปเซิร์ฟเวอร์อื่น จะไม่ส่ง header ที่เก็บความลับ (`Authorization`, `Cookie`, `X-Api-Key`,
`X-Goog-Api-Key` และชื่ออื่นที่ลงท้ายด้วย `api-key`, `auth-key`, `subscription-key`, `token`, `secret` หรือ `auth`) และ `Host` ไปด้วย ถ้าการตามไปต้องส่ง body หรือ method เดิมให้เซิร์ฟเวอร์อื่น (307 และ
308 หรือ 301 และ 302 ของ `PUT`, `PATCH` และ `DELETE`) จะไม่ส่งต่อ `Http_Status` จะเป็นเลข 3xx นั้น และ
`Http_Header("Location")` เป็นที่อยู่ใหม่ ให้โปรแกรมตัดสินใจเอง

## ws

```basic
'$IMPORT:'ws'
c& = Ws_Connect("wss://example.com/socket", "Authorization: Bearer x")
IF c& = 0 THEN PRINT "failed: "; LastError: END
Ws_Send c&, "hello"
DO WHILE Ws_Open(c&)
    IF Ws_Wait(c&, 100) THEN PRINT Ws_Receive(c&)    ' รอไม่เกิน 0.1 วินาที
    ' ... ส่วนอื่นของลูป: เกม หน้าต่าง หรือเซิร์ฟเวอร์ ...
LOOP
PRINT "closed"; Ws_CloseCode(c&); Ws_CloseReason(c&)
Ws_Close c&
```

client ของ WebSocket สำหรับ `ws://` และ `wss://` (RFC 6455 ส่วน TLS ใช้แบบเดียวกับ
`http` คือ rustls กับ root certificate ของ Mozilla) `Ws_Connect(url$[, headers$[,
timeoutMs]])` เปิดการเชื่อมต่อแล้วคืน handle หรือคืน 0 พร้อม `LastError`
(timeout นับรวมทั้งการเปิด และเป็น 30 วินาทีเมื่อใส่ 0)
headers เป็นบรรทัด `"Name: value"` ใช้ส่ง token หรือ cookie ได้ จากนั้นการเชื่อมต่อจะทำงาน
อยู่เบื้องหลัง ตอบ ping และรวมข้อความที่ถูกแบ่งเป็นชิ้นให้เอง และไม่มีอะไรรอเว้นแต่สั่งให้รอ
จึงใช้ในลูปเกม ลูปหน้าต่าง หรือเซิร์ฟเวอร์ webnest ได้

- **ส่ง**: `Ws_Send c, text$` (ข้อความแบบ text คือไบต์ของสตริง ภาษาไทยเป็น UTF-8)
  และ `Ws_SendBinary c, bytes$` ทั้งสองคำสั่งไม่รอ ข้อความจะทยอยออกไปอยู่เบื้องหลัง
  ถ้ามีข้อความค้างเกิน 256 MB เพราะเซิร์ฟเวอร์อ่านช้า ข้อความใหม่จะไม่ถูกส่งและ `LastError` บอกสาเหตุ
  ให้ลองใหม่ภายหลัง เมื่อโปรแกรมจบ ข้อความที่สั่งส่งไว้ยังออกไปจนครบ ตราบที่เซิร์ฟเวอร์รับไปได้บ้างทุก 3 วินาที
- **รับ**: `Ws_Receive(c)` คืนข้อความถัดไป หรือคืน `""` ทันทีถ้ายังไม่มี `Ws_Got` เป็น
  -1 เมื่อรับได้หนึ่งข้อความ (ข้อความว่างก็นับ) และ `Ws_Binary` บอกว่าข้อความนั้นเป็น binary
  `Ws_Pending(c)` นับข้อความที่รออยู่ และ `Ws_Wait(c, ms)` รอข้อความได้นานสุด `ms`
  มิลลิวินาที (คืน -1 เมื่อมีข้อความ โดยยังไม่หยิบออก)
- **สถานะ**: `Ws_Connected(c)` เป็น -1 ขณะยังเชื่อมต่ออยู่ `Ws_Open(c)` เป็น -1
  ต่อไปอีกตราบที่ยังมีข้อความค้างหลังการเชื่อมต่อจบ `DO WHILE Ws_Open` จึงอ่านได้ครบ
  `Ws_CloseCode(c)` บอกว่าจบอย่างไร (1000 ปกติ, 1001 ปลายทางกำลังปิด, 1006 หลุด,
  4000 ขึ้นไปเซิร์ฟเวอร์กำหนดเอง และเป็น 0 ขณะยังเปิด) `Ws_CloseReason(c)` คือเหตุผลที่
  เซิร์ฟเวอร์ให้มา หรือสาเหตุที่การเชื่อมต่อหลุด
- **ปิด**: `Ws_Close c[, code[, reason$]]` ปิด (1000 ถ้าไม่ระบุ) และคืน handle ต้องเรียก
  แม้เซิร์ฟเวอร์จะปิดไปก่อนแล้วก็ตาม

รับข้อความได้ไม่เกิน 64 MB ไม่มีส่วนขยายการบีบอัด และไม่ต่อใหม่ให้เอง (เปิดการเชื่อมต่อใหม่
เมื่อ `Ws_Open` เป็น 0) โมดูลนี้ไม่มีฝั่งเซิร์ฟเวอร์ ถ้าจะให้โปรแกรม BASIC เป็นเซิร์ฟเวอร์
WebSocket ใช้แพ็กเกจ [webnest](https://github.com/thirawat27/webnest)

## utf8

<!-- docs-test: output -->
```basic
'$IMPORT:'utf8'
s$ = "สวัสดี"
PRINT LEN(s$); Utf8_Len(s$)                     ' bytes, characters
w$ = "naïve café"
PRINT Utf8_Mid(w$, 3, 3); " "; Utf8_Left(w$, 5); " "; Utf8_Right(w$, 4)
PRINT Utf8_Upper("straße"); " "; Utf8_Lower("ÀB")
PRINT Utf8_Asc(s$); Utf8_Chr(3647); Utf8_IsValid(s$); Utf8_IsValid(CHR$(255))
PRINT Utf8_Normalize("e" + Utf8_Chr(769)) = Utf8_Chr(233)
PRINT Utf8_FromCp437(CHR$(201) + CHR$(205) + CHR$(187)); " "; Utf8_ToCp437("é") = CHR$(130)
```

<!-- expected output -->
```text
 18  6
ïve naïve café
STRASSE àb
 3626 ฿-1  0
-1
╔═╗ -1
```

string ของ BASIC เป็นไบต์ ฟังก์ชันกลุ่มนี้มองเป็นข้อความ UTF-8 และนับทีละตัวอักษร
ไบต์ที่ไม่ใช่ UTF-8 ที่ถูกต้องนับเป็นหนึ่งตัวอักษรต่อไบต์และถูกเก็บไว้
`Utf8_Mid(s$, start[, count])` ทำงานเหมือน `MID$`, `Utf8_Upper` /
`Utf8_Lower` ใช้การแปลงตัวพิมพ์ของ Unicode เต็มรูปแบบ,
`Utf8_Normalize(s$[, form$])` ให้ `"NFC"` (ค่าเริ่มต้น), `"NFD"`, `"NFKC"` หรือ
`"NFKD"`, `Utf8_Asc(s$[, index])` และ `Utf8_Chr` ทำงานเหมือน `ASC` และ `CHR$`
แต่ใช้ code point, `Utf8_FromCp437` แปลงข้อความ DOS เป็น UTF-8
(`Utf8_FromCp437(s$, -1)` แปลงไบต์ 1-31 และ 127 เป็นสัญลักษณ์ของ PC ด้วย) และ
`Utf8_ToCp437` แปลงกลับ (ได้ `?` เมื่อ CP437 ไม่มีตัวอักษรนั้น)

## datetime

<!-- docs-test: output -->
```basic
'$IMPORT:'datetime'
t# = Date_Parse("2024-03-05T07:08:09Z")
PRINT Date_Iso(t#)
PRINT Date_Format(t#, "%A %d %B %Y, %H:%M")
PRINT Date_Year(t#); Date_Month(t#); Date_Day(t#); Date_Weekday(t#); Date_IsoWeek(t#)
PRINT Date_Iso(Date_AddDays(t#, 10))
PRINT Date_DiffDays(Date_Make(2024, 12, 25), Date_Make(2024, 3, 5))
PRINT Date_Format(Date_Parse("05/03/2024", "%d/%m/%Y"), "%F")
bad# = Date_Parse("not a date")
PRINT Date_IsValid(bad#); Date_IsValid(Date_Now)
```

<!-- expected output -->
```text
2024-03-05T07:08:09.000Z
Tuesday 05 March 2024, 07:08
 2024  3  5  2  10
2024-03-15T07:08:09.000Z
 295
2024-03-05
 0 -1
```

เวลาหนึ่งจุดเป็น DOUBLE: มิลลิวินาทีนับจาก 1970-01-01 00:00:00 UTC เหมือน
`Date.now()` ของ JavaScript ทุกฟังก์ชันทำงานแบบ UTC ถ้าต้องการเขตเวลาของเครื่อง
ให้ส่ง -1 เป็น argument สุดท้าย (`isLocal`) เช่น `Date_Iso(t#, -1)`
(`"2024-03-05T14:08:09.000+07:00"` ในเขตเวลา UTC+7)

- `Date_Now`, `Date_Make(y, month, day[, h, mi, s, ms[, isLocal]])`,
  `Date_Parse(text$[, pattern$[, isLocal]])` (ISO 8601 / RFC 3339 เมื่อ pattern เป็น "")
- `Date_Iso`, `Date_Format(t#[, pattern$[, isLocal]])` (ค่าเริ่มต้น
  `"%Y-%m-%d %H:%M:%S"`)
- แยกส่วน: `Date_Year`, `Date_Month` (1-12), `Date_Day`, `Date_Hour`,
  `Date_Minute`, `Date_Second`, `Date_Millisecond`, `Date_Weekday`
  (0 = วันอาทิตย์), `Date_YearDay`, `Date_IsoWeek`
- `Date_AddDays(t#, days)`, `Date_DiffDays(a#, b#)`, `Date_Offset(t#)`
  (จำนวนวินาทีที่เขตเวลาของเครื่องเร็วกว่า UTC)
- ข้อมูลที่ไม่ถูกต้องได้ NaN (`Date_IsValid(t#)` = 0) และตั้ง `LastError` ส่วนของเวลาที่ pattern
  ไม่ได้ระบุเป็น 0
- ใช้ได้ตั้งแต่ปี -9999 ถึง 9999 ถ้าเป็นเวลาท้องถิ่น ช่วงราวหนึ่งวันสุดท้ายของแต่ละปลายจะอยู่นอกช่วง

รหัสจัดรูปแบบ: `%Y` ปี, `%m` เดือน 01-12, `%d` วัน, `%H` ชั่วโมง 00-23, `%I`
01-12, `%M` นาที, `%S` วินาที, `%3f` มิลลิวินาที, `%p` AM/PM, `%A`/`%a`
ชื่อวัน, `%B`/`%b` ชื่อเดือน, `%j` วันที่ของปี, `%V` สัปดาห์แบบ ISO, `%z`
`+0700`, `%:z` `+07:00`, `%s` วินาทีแบบ Unix, `%F` = `%Y-%m-%d`, `%T` =
`%H:%M:%S`, `%%` เครื่องหมายเปอร์เซ็นต์

## tensor

อยู่ใน package `mlkit` ติดตั้งครั้งเดียวด้วย `qbit install mlkit`

<!-- docs-test: output -->
<!-- docs-test: package mlkit -->
```basic
'$IMPORT:'tensor'
DEFLNG A-Z
Tensor_Device "cpu"
a = Tensor_From("[[1, 2, 3], [4, 5, 6]]")
PRINT Tensor_Shape$(a); Tensor_Total#(a); Tensor_Get#(a, "1, 2")
Tensor_Print Tensor_MatMul(a, Tensor_Transpose(a))
Tensor_Print Tensor_Mean(Tensor_Add(a, Tensor_From("[10, 20, 30]")), 0)
Tensor_Print Tensor_Column(a, -1)
w = Tensor_From("[1, -2, 3]")
Tensor_RequiresGrad w
Tensor_Backward Tensor_Sum(Tensor_Mul(w, w))
Tensor_Print Tensor_Grad(w)
```

<!-- expected output -->
```text
(2, 3) 21  6
[[14, 32],
 [32, 77]]
[12.5, 23.5, 34.5]
[3, 6]
[2, -4, 6]
```

tensor คือ array หลายมิติของค่า SINGLE เหมือน array ของ NumPy หรือ tensor ของ
PyTorch โปรแกรมถือไว้เป็น handle ชนิด LONG (ใช้ `DEFLNG A-Z` หรือ `DIM t AS LONG`)
ทุกฟังก์ชันคืน tensor ตัวใหม่และไม่แก้ตัวที่รับเข้ามา shape เขียนเป็นข้อความ
`"2, 3"`, `"(2, 3)"` และ `"2x3"` มีความหมายเดียวกัน ส่วน `-1` ใน `Tensor_Reshape` หมายถึง
"ที่เหลือทั้งหมด" การคำนวณระหว่าง tensor สองตัว broadcast แบบ NumPy แกนนับจาก 0
และแกนที่ติดลบนับจากท้าย

- สร้าง: `Tensor_From("[[1, 2], [3, 4]]")` (หรือ `"1 2; 3 4"`), `Tensor_Zeros`,
  `Tensor_Ones`, `Tensor_Full(shape$, v)`, `Tensor_Rand` (0 .. 1), `Tensor_Randn`
  (แจกแจงปกติ), `Tensor_Randint(lo, hi, shape$)`, `Tensor_Arange(start, finish[, step])`,
  `Tensor_Linspace`, `Tensor_Eye`, `Tensor_Randperm` และ `Tensor_Seed` เพื่อให้สุ่มได้ผลเดิมทุกครั้ง
  `Tensor_FromSingles(arr()[, shape$])` / `Tensor_FromDoubles` อ่านจาก array ของ BASIC
  และ `Tensor_ToSingles t, arr()` / `Tensor_ToDoubles` เขียนกลับลง array (REDIM เริ่มที่ 0)
- อ่านค่า: `Tensor_Shape$`, `Tensor_Dim(t, axis)`, `Tensor_NDim`, `Tensor_Size`,
  `Tensor_Get#(t, "i, j")`, `Tensor_Set`, `Tensor_At#(t, i)` (ตำแหน่งแบบแบน),
  `Tensor_Item#` (ค่าเดียว), `Tensor_Str$`, `Tensor_Print`
- คำนวณ: `Tensor_Add`, `Sub`, `Mul`, `Div`, `Pow`, `Maximum`, `Minimum`, `MatMul`
  (กฎแบบ NumPy รวมถึงแบบ batch), `Tensor_Compare(a, op$, b)` (ได้ 1 หรือ 0)
  และแบบสเกลาร์ `Tensor_AddS`, `SubS`, `MulS`, `DivS`, `PowS`, `CompareS`, `RSubS`, `RDivS`
- ฟังก์ชัน: `Tensor_Neg`, `Exp`, `Log`, `Sqrt`, `Abs`, `Sin`, `Cos`, `Tanh`, `Sigmoid`,
  `Relu`, `LeakyRelu`, `Gelu`, `Silu`, `Softplus`, `Clip(t, lo, hi)`,
  `Softmax(t[, axis])`, `LogSoftmax`, `Where(cond, a, b)`, `OneHot(t, classes)`
- ลดรูปทั้งก้อนหรือตามแกน (`[, axis[, keepdim]]`): `Tensor_Sum`, `Mean`, `Max`, `Min`,
  `Var`, `Std`, `Prod`, `ArgMax`, `ArgMin`, `CumSum` และ `Tensor_Total#`,
  `Tensor_Average#` ที่คืนเป็นตัวเลข
- รูปร่าง: `Tensor_Reshape`, `Permute(t, "2, 0, 1")`, `Transpose`, `Flatten`, `Squeeze`,
  `Unsqueeze`, `Slice(t, axis, first, last[, step])` (เหมือน `t[first:last:step]`),
  `Row(t, i)`, `Column(t, j)`, `Take(t, axis, i)`, `Select(t, axis, indexTensor)`,
  `Concat(Tensor_List$(a, b, ...)[, axis])`, `Stack`
- Autograd: สั่ง `Tensor_RequiresGrad t` คำนวณอะไรก็ได้ แล้วสั่ง `Tensor_Backward loss`
  จากนั้น `Tensor_Grad(t)` จะให้ d loss / d t ส่วน `Tensor_ZeroGrad`, `Tensor_Detach`
  และ `Tensor_GradMode(0)` (ไม่สร้างกราฟ ใช้ตอนทำนาย) ใช้ประกอบกัน
  `Tensor_Loss(pred, target, kind$)` คำนวณ `"mse"`, `"l1"`, `"cross_entropy"`
  (คะแนนเทียบกับหมายเลขคลาส) หรือ `"bce"`
- ไฟล์: `Tensor_Save t, file$` และ `Tensor_Load(file$)` เลือกรูปแบบจากนามสกุล
  `.npy` เป็นของ NumPy, `.safetensors` เป็นของ PyTorch และ Hugging Face
  (`Tensor_Load(f$, 0, name$)` เลือก tensor ตัวเดียว `Tensor_FileNames$` แสดงรายชื่อ)
  และ `.csv` เป็นตาราง (`Tensor_Load(f$, -1)` ข้ามแถวหัวตาราง `Tensor_CsvHeader$` อ่านหัวตาราง)
  โหลดไฟล์ `idx` ของ MNIST และรูปภาพ (`.png`, `.jpg`, `.bmp`, `.ppm`, `.pgm`) ได้ด้วย

tensor อยู่จนกว่าจะสั่ง `Tensor_Free t` หรือโปรแกรมจบ ในลูปให้ใช้ `m = Tensor_Mark` ...
`Tensor_Release m` เพื่อคืนทุกตัวที่สร้างหลัง mark ยกเว้นตัวที่ `Tensor_Keep` ไว้
`Tensor_Count` บอกว่ายังมีอยู่กี่ตัว

ถ้าการเรียกล้มเหลว (เช่น shape ไม่ตรงกัน) โปรแกรมจะหยุดพร้อมข้อความ "Tensor error: ..."
หลังสั่ง `Tensor_Strict 0` จะคืน 0 แทนและตั้ง `LastError`

**GPU** เทรนบนการ์ดจอได้แบบเดียวกับที่ PyTorch ใช้ CUDA ใช้ได้ทั้งการ์ด NVIDIA, AMD และ Intel
โดยทำงานผ่าน wgpu (ลอง Vulkan ก่อน แล้วจึงเป็น DirectX 12 หรือ Metal) จึงไม่ต้องติดตั้ง CUDA
หรือชุดเครื่องมืออื่น ถ้าไม่มี GPU ที่ใช้ได้ ทุกอย่างจะทำบน CPU และได้ผลเหมือนกัน

<!-- docs-test: skip the output depends on the GPU -->
```basic
'$IMPORT:'nn'
DEFLNG A-Z
Tensor_Device "gpu"              ' new tensors and models are made on the GPU
PRINT Tensor_DeviceName$
model = NN_Model
NN_Linear model, 784, 128: NN_ReLU model: NN_Linear model, 128, 10
PRINT NN_DeviceOf$(model)        ' "gpu", or "cpu" when there is no GPU
x = Tensor_To(Tensor_Load("batch.npy"), "gpu")
PRINT Tensor_DeviceOf$(x); Tensor_GPUMemory&&
NN_To model, "cpu"               ' the weights and the optimizer state move
Tensor_GPUEmptyCache
```

- `Tensor_Device "auto"` (ค่าเริ่มต้น) เก็บ tensor ไว้บน CPU และส่งเฉพาะการคูณเมทริกซ์ขนาดใหญ่
  ไปที่ GPU รวมถึงการคูณภายใน layer `Linear` และ `Conv2d` ส่วน `Tensor_Device "gpu"`
  สร้าง tensor และโมเดลใหม่บน GPU ทำให้การเทรนทั้งขั้นทำบน GPU ทั้งหมด ได้แก่ งานทีละสมาชิก
  การคูณเมทริกซ์ convolution, pooling, softmax, loss, embedding, dropout, layer norm
  และ batch norm รวมถึง optimizer ทุกตัว `"cpu"` ใช้แต่ CPU (ทุกคอร์) ถ้าไม่มี GPU
  `"gpu"` จะทำงานเหมือน `"auto"`
- `Tensor_To(t, device$)` ให้สำเนาของ tensor บน `"gpu"` หรือ `"cpu"` และ
  `Tensor_DeviceOf$(t)` บอกว่า tensor อยู่ที่ไหน เหมือน `t.to(device)` และ `t.device` ของ
  PyTorch ส่วน `NN_To model, device$` ย้ายน้ำหนักของโมเดลพร้อมสถานะของ optimizer
  (`model.to(device)`) และ `NN_DeviceOf$(model)` บอกว่าน้ำหนักอยู่ที่ไหน `NN_Fit#`,
  `NN_Predict` และคำสั่งเทรนของ `llm` ย้ายแต่ละ batch ไปยังอุปกรณ์ที่โมเดลอยู่ให้เอง
- `Tensor_HasGPU` (-1 เมื่อมี GPU ที่ทำงานกับ tensor ได้) และ `Tensor_DeviceName$`
  บอกว่าเจออะไร `Tensor_GPUMemory&&` คือจำนวนไบต์ที่ tensor ใช้บน GPU อยู่ตอนนี้
  tensor ที่คืนแล้ว (`Tensor_Free`, `Tensor_Release`) เก็บหน่วยความจำ GPU ไว้ใช้ซ้ำ
  และ `Tensor_GPUEmptyCache` คืนหน่วยความจำส่วนนั้นให้ไดรเวอร์
- งานบน GPU ทำอยู่เบื้องหลัง: คำสั่งจะกลับมาก่อนที่การ์ดทำเสร็จ และการอ่านค่า (`Tensor_Item#`,
  `Tensor_Get#`, `Tensor_Print`, ค่า loss, การบันทึกไฟล์) จะรอจนเสร็จ ถ้าจะจับเวลางานบน GPU
  ด้วย `TIMER` ให้อ่านค่าสักตัวก่อนจดเวลาสิ้นสุด
- environment variable: `QBNEX_ML_GPU=0` ปิด GPU `QBNEX_ML_GPU_CACHE` คือโฟลเดอร์ที่เก็บ
  โปรแกรม GPU ที่คอมไพล์แล้วไว้ข้ามการรัน ทำให้รันครั้งต่อไปเริ่มเร็วขึ้น (เฉพาะ Vulkan; `0` ปิด)
  ค่าเริ่มต้นคือ `%LOCALAPPDATA%\QBNex\gpu-cache` บน Windows,
  `~/Library/Caches/QBNex/gpu-cache` บน macOS และ `~/.cache/qbnex/gpu-cache`
  (หรือใต้ `$XDG_CACHE_HOME`) บน Linux `QBNEX_ML_GPU_PROFILE=1` จับเวลาการสั่งงาน GPU
  ทีละครั้งให้โปรแกรม benchmark ใน `ml/examples` ของ repo [mlkit](https://github.com/thirawat27/mlkit) ซึ่งทำให้ทุกการรันช้าลง
  จึงไม่ควรตั้งไว้ในเวลาปกติ `QBNEX_ML_GEMM=bm,bn,bk,tm,tn,splits` กำหนดขนาด tile
  ของการคูณเมทริกซ์บน GPU ทุกครั้ง ใช้สำหรับปรับจูนเท่านั้น

**ความเร็ว** การเทรนบน CPU ใช้ทุกคอร์และเร็วพอ ๆ กับ PyTorch บน CPU หรือเร็วกว่า
บนแล็ปท็อปทดสอบเครื่องหนึ่ง (RTX 4050 Laptop GPU) GPT-2 small สร้างได้ 66 token ต่อวินาทีบน CPU
และ 183 บน GPU (แบบ greedy) ส่วน YOLOv8n ใช้ 38.5 ms ต่อภาพขนาด 640x640 บน CPU และ 10.9 ms
บน GPU เครื่องอื่นจะได้ตัวเลขต่างออกไป

## nn

อยู่ใน package `mlkit` ติดตั้งครั้งเดียวด้วย `qbit install mlkit`

<!-- docs-test: output -->
<!-- docs-test: package mlkit -->
```basic
'$IMPORT:'nn'
DEFLNG A-Z
Tensor_Device "cpu"
Tensor_Seed 3
x = Tensor_From("[[0, 0], [0, 1], [1, 0], [1, 1]]")
y = Tensor_From("[0, 1, 1, 0]")
net = NN_Model
NN_Linear net, 2, 16
NN_Tanh net
NN_Linear net, 16, 2
opt = NN_Optimizer(net, "adam", 0.05)
loss# = NN_Fit#(net, opt, x, y, "cross_entropy", 300, 4, 0)
Tensor_Print NN_Classify(net, x)
PRINT NN_ParamCount&&(net); NN_Evaluate#(net, x, y)
NN_Save net, "xor.safetensors"
PRINT Tensor_FileNames$("xor.safetensors")
KILL "xor.safetensors"
```

<!-- expected output -->
```text
[0, 1, 1, 0]
 82  1
0.weight (16, 2)
0.bias (16,)
2.weight (2, 16)
2.bias (2,)
```

โมเดลคือ layer ที่เรียงซ้อนกัน เหมือน `torch.nn.Sequential` หรือ `Sequential` ของ Keras
ทำงานกับข้อมูลเป็น batch: (ตัวอย่าง, feature) สำหรับ `Linear` และ
(ตัวอย่าง, channel, สูง, กว้าง) สำหรับรูปภาพ

- Layer: `NN_Linear model, in, out`, `NN_Conv2d model, inCh, outCh, kernel[, stride[, padding]]`,
  `NN_MaxPool` / `NN_AvgPool model[, size]`, `NN_GlobalAvgPool`, `NN_Flatten`,
  `NN_Dropout model, p`, `NN_BatchNorm model, features` (จำนวน channel หลัง conv),
  `NN_LayerNorm`, `NN_Embedding model, count, dims` และ activation `NN_ReLU`,
  `NN_LeakyReLU`, `NN_ELU`, `NN_GELU`, `NN_SiLU`, `NN_Sigmoid`, `NN_Tanh`, `NN_Softmax`
  `NN_Layer model, spec$` เพิ่ม layer จากข้อความ (`"linear 2 16"`, `"conv2d 1 8 3 1 1"`, `"relu"`)
- Recurrent layer แบบ `nn.RNN`, `nn.LSTM` และ `nn.GRU` ของ PyTorch ที่ตั้ง `batch_first=True`:
  `NN_RNN model, inputSize, hiddenSize[, layers[, nonlinearity$[, bidirectional[, dropRate[, lastOnly]]]]]`,
  `NN_LSTM model, inputSize, hiddenSize[, layers[, bidirectional[, dropRate[, lastOnly]]]]`
  และ `NN_GRU` (argument เหมือน `NN_LSTM`) input คือ (ตัวอย่าง, ลำดับขั้น, inputSize)
  และ output คือลำดับทั้งหมด (ตัวอย่าง, ลำดับขั้น, hiddenSize) ซึ่งกว้างเป็นสองเท่าเมื่อ
  `bidirectional` ไม่ใช่ 0 (ทิศไปข้างหน้ามาก่อน) `layers` ซ้อน layer ได้ 1 ถึง 16 ชั้น
  `dropRate` ทิ้งค่าบางส่วนระหว่างชั้นที่ซ้อนกันตอนเทรน และ `nonlinearity$` เป็น `"tanh"`
  (ค่าเริ่มต้น) หรือ `"relu"` ถ้า `lastOnly` ไม่ใช่ 0 layer จะให้เฉพาะ hidden state สุดท้าย
  (ตัวอย่าง, hiddenSize x จำนวนทิศ) เหมือน `h_n` ของ PyTorch จึงต่อ `NN_Embedding`,
  `NN_LSTM` และ `NN_Linear` เป็นตัวจำแนกข้อความได้ `NN_LastStep model` เก็บเฉพาะขั้นสุดท้าย
  ของลำดับ (`x[:, -1]`) gate และชื่อน้ำหนักเป็นแบบ PyTorch (`0.weight_ih_l0`,
  `0.weight_hh_l0`, `0.bias_ih_l0`, `0.bias_hh_l0` ตามด้วย `_reverse`, `_l1`, ...)
  จึงย้ายน้ำหนักไปมาระหว่างสองฝั่งผ่าน safetensors ได้ เขียนเป็นข้อความได้ว่า
  `"lstm 64 128 layers=2 bidirectional=1 dropout=0.1 last=1"`,
  `"rnn 8 16 relu=1"`, `"gru 8 16 bias=0"`, `"laststep"`
- การเทรน: `opt = NN_Optimizer(model, kind$[, lr[, weightDecay]])` โดย kind เป็น
  `"sgd"`, `"momentum"`, `"nesterov"`, `"adam"`, `"adamw"` หรือ `"rmsprop"`
  จากนั้นใช้ `NN_Fit#(model, opt, x, y, loss$, epochs[, batch[, verbose]])` (สลับลำดับ
  mini-batch ทุก epoch แสดงผลแต่ละ epoch ถ้า verbose ไม่ใช่ 0 คืน loss ล่าสุด)
  หรือ `NN_TrainEpoch#` สำหรับทีละ epoch `NN_SetLR`, `NN_LR#` และ `NN_ClipGrad#`
  (norm ของ gradient) ใช้ปรับการเทรน
- ใช้โมเดล: `NN_Forward(model, x)` (มี gradient), `NN_Predict` (ทีละ batch ไม่มี gradient),
  `NN_Classify` (หมายเลขคลาส), `NN_Evaluate#(model, x, y)` (ความแม่นยำ),
  `NN_Accuracy#(pred, y)`, `NN_Train model, 0` (โหมดประเมินผล: ไม่มี dropout
  และ BatchNorm ใช้ค่าสถิติที่สะสมไว้), `NN_Summary$`, `NN_ParamCount`,
  `NN_Weight(model, "0.weight")`, `NN_To` และ `NN_DeviceOf$` (ดูหัวข้อ GPU ใน [tensor](#tensor))
- เขียนลูปเอง: `NN_OptimizerFor(Tensor_List$(w, b), kind$, lr)` เทรน tensor อะไรก็ได้
  แต่ละรอบคือ `NN_ZeroGrad opt` คำนวณ loss สั่ง `Tensor_Backward loss` แล้ว `NN_Step opt`
- น้ำหนัก: `NN_Save model, "m.safetensors"` และ `NN_Load` ใช้ชื่อและการจัดเรียงแบบ
  PyTorch (`"0.weight"` เป็น (out, in) และน้ำหนัก conv เป็น (out, in, kh, kw))
  `state_dict` ของ `nn.Sequential` ใน PyTorch ที่มี layer เหมือนกันและบันทึกด้วย
  `safetensors.torch.save_file` โหลดได้ทันที และ `safetensors.torch.load_file`
  อ่านไฟล์ของเราได้

## ml

อยู่ใน package `mlkit` ติดตั้งครั้งเดียวด้วย `qbit install mlkit`

<!-- docs-test: output -->
<!-- docs-test: package mlkit -->
```basic
'$IMPORT:'ml'
DEFLNG A-Z
Tensor_Device "cpu"
Tensor_Seed 5
x = Tensor_Randn("50, 2")
y = Tensor_AddS(Tensor_Sub(Tensor_MulS(Tensor_Column(x, 0), 3), Tensor_MulS(Tensor_Column(x, 1), 2)), 1)
model = ML_LinearRegression(x, y)
Tensor_Print ML_Param(model, "coef")
PRINT ML_Info$(model)
yTrue = Tensor_From("[0, 0, 1, 1, 2, 2]")
yPred = Tensor_From("[0, 1, 1, 1, 2, 0]")
PRINT USING "accuracy #.### f1 #.###"; ML_Accuracy#(yTrue, yPred); ML_Metric#("f1", yTrue, yPred)
Tensor_Print ML_Confusion(yTrue, yPred)
```

<!-- expected output -->
```text
[3, -2]
LinearRegression: coef, intercept
accuracy 0.667 f1 0.656
[[1, 1, 0],
 [0, 2, 0],
 [1, 0, 1]]
```

โมเดลสไตล์ scikit-learn X มีรูป (ตัวอย่าง, feature) ส่วน y เป็นหมายเลขคลาส 0, 1, 2, ...
สำหรับตัวจำแนก หรือเป็นค่าตัวเลขสำหรับ regression โมเดลที่ fit แล้วเป็น handle

- โมเดล: `ML_LinearRegression`, `ML_Ridge(x, y[, alpha])`,
  `ML_Logistic(x, y[, lr[, epochs[, l2]]])` (สองคลาสขึ้นไป), `ML_KNN(x, y[, k[, classify]])`,
  `ML_NaiveBayes` (Gaussian), `ML_DecisionTree(x, y[, maxDepth[, minSplit[, classify]]])`,
  `ML_RandomForest(x, y[, trees[, maxDepth[, features[, classify]]]])`, `ML_KMeans(x, k)`,
  `ML_PCA(x, components)`, `ML_StandardScaler`, `ML_MinMaxScaler`
  ถ้า `classify` เป็น 0 KNN และต้นไม้จะทำ regression
- ใช้งาน: `ML_Predict`, `ML_PredictProba`, `ML_Transform` (scaler, PCA, ระยะถึง centroid
  ของ k-means), `ML_InverseTransform`, `ML_Score#(model, x, y)` (ความแม่นยำหรือ R²),
  `ML_Param(model, name$)` (`"coef"`, `"intercept"`, `"centroids"`, `"components"`,
  `"explained_variance_ratio"`, `"feature_importances"`, ... `ML_Info$` แสดงรายชื่อ), `ML_Free`
- ข้อมูลและคะแนน: `ML_Split x, y, testFraction, xTrain, xTest, yTrain, yTest`,
  `ML_Metric#(name$, yTrue, yPred)` ที่ใช้ `"accuracy"`, `"precision"`, `"recall"`, `"f1"`
  (macro เติม `"_micro"` หรือ `"_weighted"` ได้), `"mse"`, `"rmse"`, `"mae"`, `"r2"`,
  `"log_loss"`, `"roc_auc"` รวมถึง `ML_Confusion(yTrue, yPred)` และ
  `ML_CrossVal#(kind$, x, y[, folds, settings...])` (ค่าเฉลี่ยของ k-fold
  `ML_CrossValScores$` ให้คะแนนแต่ละ fold)

## vision

อยู่ใน package `mlkit` ติดตั้งครั้งเดียวด้วย `qbit install mlkit`

<!-- docs-test: output -->
<!-- docs-test: package mlkit -->
```basic
'$IMPORT:'vision'
DEFLNG A-Z
Tensor_Device "cpu"
img = Tensor_Zeros("20, 30, 3")
img = Vision_DrawRect(img, 2, 3, 6, 8, "1, 1, 1", 2)
img = Vision_DrawRect(img, 12, 15, 5, 10, "0, 0, 1", 1)
g = Vision_Gray(img)
labels = Vision_Components(Tensor_Squeeze(Vision_Threshold(g, 0.05), -1), count)
PRINT Tensor_Shape$(g); count
PRINT Tensor_Shape$(Vision_Resize(img, 10, 15)); " "; Tensor_Shape$(Vision_CHW(img))
Vision_Save img, "boxes.png"
PRINT Tensor_Shape$(Vision_Load("boxes.png"))
KILL "boxes.png"
```

<!-- expected output -->
```text
(20, 30, 1) 2
(10, 15, 3) (3, 20, 30)
(20, 30, 3)
```

รูปภาพคือ tensor (สูง, กว้าง, channel) ที่มีค่า 0 .. 1 โดย 1 channel คือภาพเทา 3 คือ RGB
และ 4 คือ RGBA ภาพเทาจะเป็น (สูง, กว้าง) ก็ได้ สีเขียนเป็นข้อความ `"r, g, b"`

<!-- docs-test: skip opens a window -->
```basic
'$IMPORT:'vision'
SCREEN _NEWIMAGE(800, 400, 32)
img = Vision_Load("photo.jpg")
Vision_Show Vision_Resize(img, 300, 400), 0, 0
Vision_Show Vision_Canny(Vision_Gray(img)), 400, 0
shot = Vision_FromImage(_DEST)        ' the screen back as a tensor
```

- ไฟล์และหน้าจอ: `Vision_Load` (PNG, JPEG, BMP, PPM, PGM), `Vision_Save` (`.png`, `.bmp`,
  `.ppm`, `.pgm`), `Vision_Show img[, x, y]` (วาดลงหน้าจอหรือภาพ 32 บิตปัจจุบัน)
  และ `Vision_FromImage(handle[, keepAlpha])` (จาก `_LOADIMAGE`, `_NEWIMAGE` หรือหน้าจอ)
- สี: `Vision_Gray`, `Vision_RGB`, `Vision_HSV`, `Vision_FromHSV`, `Vision_Brightness`,
  `Vision_Contrast`, `Vision_Invert`, `Vision_Normalize(img, means$, stds$)`,
  `Vision_Equalize`, `Vision_Histogram`
- เรขาคณิต: `Vision_Resize(img, h, w[, "nearest"])`, `Vision_Crop`, `Vision_CenterCrop`,
  `Vision_Pad`, `Vision_FlipH`, `Vision_FlipV`, `Vision_Rotate90`, `Vision_Rotate(img, degrees)`
- ฟิลเตอร์: `Vision_Blur(img, sigma)` (Gaussian), `Vision_BoxBlur`, `Vision_Median`,
  `Vision_Sharpen`, `Vision_Filter(img, kernel)`, `Vision_Sobel`, `Vision_SobelXY img, gx, gy`,
  `Vision_Laplacian`, `Vision_Canny(img[, low, high])`
- รูปทรง: `Vision_Threshold`, `Vision_Otsu` / `Vision_OtsuLevel#`, `Vision_AdaptiveThreshold`,
  `Vision_Erode`, `Vision_Dilate`, `Vision_Opening`, `Vision_Closing`,
  `Vision_Components(mask, count)` (ป้ายกำกับ 1 .. count), `Vision_Integral`,
  `Vision_DrawRect`, `Vision_DrawLine`
- สำหรับ network: `Vision_CHW` / `Vision_HWC` แปลงภาพไปและกลับจาก (channel, สูง, กว้าง)
  และ `Vision_Batch(Tensor_List$(a, b, ...))` สร้าง (N, C, H, W) การทำ augmentation:
  `Vision_RandomFlip`, `Vision_RandomCrop`, `Vision_RandomRotate`, `Vision_ColorJitter`
- ชุดข้อมูล: `Vision_LoadFolder(dir$, h, w, labels)` อ่านโฟลเดอร์ที่แยกโฟลเดอร์ย่อยละหนึ่งคลาส
  (`Vision_ClassName$(i)` บอกชื่อคลาส) `Vision_LoadMNIST(imagesFile$, labelsFile$, labels)`
  ให้ (N, 1, 28, 28) และ `Vision_LoadCIFAR10(file$, labels)` ให้ (N, 32, 32, 3)

**การตรวจจับวัตถุ** โมเดล YOLO (YOLOv5, v8 หรือ v11) ที่ export เป็น ONNX รันได้ด้วย
[onnx](#onnx) และ `vision` ทำขั้นตอนก่อนและหลังให้ ได้ผลเหมือน ultralytics และ torchvision
export โมเดลด้วย ultralytics: `yolo export model=yolov8n.pt format=onnx`

<!-- docs-test: skip needs a model file -->
```basic
'$IMPORT:'vision'
'$IMPORT:'onnx'
net = Onnx_Load("yolov8n.onnx")
img = Vision_Load("bus.jpg")
lb = Vision_Letterbox(img, 640)               ' 640x640, aspect ratio kept
info$ = Vision_LetterboxInfo$                 ' its scale and padding
x = Tensor_Unsqueeze(Vision_CHW(lb), 0)       ' (1, 3, 640, 640)
det = Vision_ScaleBoxes(Vision_DecodeYOLO(Onnx_Run(net, x), 0.25, 0.45), info$)
Vision_Save Vision_DrawBoxes(img, det, Vision_CocoNames$), "out.png"
```

กล่องคือแถว x1, y1, x2, y2 หน่วยเป็นพิกเซล และแถวของผลตรวจจับคือ x1, y1, x2, y2,
คะแนน, คลาส ตำแหน่งและหมายเลขคลาสนับจาก 0

- `Vision_Letterbox(img, size[, rgb$[, frameWidth]])` ย่อขยายภาพเป็น `size` x `size`
  (หรือสูง `size` กว้าง `frameWidth`) โดยคงสัดส่วนภาพ แล้วเติมส่วนที่เหลือ (`""` คือสีเทา
  114/255 แบบ ultralytics) `Vision_LetterboxInfo$` ให้ `"scale,left,top,srcH,srcW,dstH,dstW"`
  ของ letterbox ครั้งล่าสุด
- `Vision_DecodeYOLO(raw, conf, iou[, maxDet[, layout$]])` แปลง output ของโมเดลเป็นผลตรวจจับ
  (M, 6) เรียงจากดีที่สุด: เลือกที่คะแนนเกิน `conf` แล้วทำ non-maximum suppression แยกตามคลาส
  ที่ `iou` ถ้า `maxDet` เป็น 0 จะได้ไม่เกิน 300 `layout$` เป็น `"auto"` (ค่าเริ่มต้น:
  (1, 4 + คลาส, N) คือ v8 หรือ v11 และ (1, N, 5 + คลาส) คือ v5 ที่มีคะแนน objectness),
  `"v8"`, `"v8rows"` สำหรับ (1, N, 4 + คลาส) หรือ `"v5"` กล่องที่ได้อยู่ในพิกเซลของภาพที่ผ่าน
  letterbox แล้ว `Vision_ScaleBoxes(boxes[, info$])` แปลงกลับเป็นพิกเซลของภาพต้นฉบับ
  และตัดให้อยู่ในภาพ (`""` ใช้ letterbox ครั้งล่าสุด)
- `Vision_BoxConvert(boxes, from$, to$)` แปลงระหว่าง `"xyxy"` (มุมสองมุม), `"xywh"`
  (มุมซ้ายบนและขนาด) และ `"cxcywh"` (จุดกลางและขนาด) เหมือน `torchvision.ops.box_convert`
  คอลัมน์ที่เกินมาคงไว้ตามเดิม ทางลัด: `Vision_XYWHToXYXY`, `Vision_XYXYToXYWH`,
  `Vision_CenterToCorners`, `Vision_CornersToCenter`
- `Vision_IoU(a, b)` คือเมทริกซ์ (N, M) ของ intersection over union
  `Vision_NMS(boxes, scores, iou[, scoreThreshold[, maxDetections]])` ให้ตำแหน่งของกล่อง
  ที่เก็บไว้ เรียงจากคะแนนสูงสุด เหมือน `torchvision.ops.nms` ส่วน
  `Vision_BatchedNMS(boxes, scores, classes, iou[, ...])` ทำแบบเดียวกันแยกตามคลาส
- การวาด: `Vision_DrawBoxes(img, det[, labels$[, thickness]])` วาดกล่องสีตามคลาสพร้อมแถบ
  ชื่อคลาสและคะแนน (`labels$` มีชื่อบรรทัดละหนึ่งชื่อ ถ้าว่างจะแสดงหมายเลขคลาส)
  `Vision_DrawText(img, x, y, message$[, rgb$[, scale]])` เขียนข้อความด้วยฟอนต์ 5x7
  ในตัว `Vision_CocoNames$` ให้ชื่อคลาส COCO ทั้ง 80 คลาสตามลำดับของ YOLO และ
  `Vision_CocoName$(i)` ให้ชื่อทีละคลาส (0 คือ `"person"`)

## dataframe

อยู่ใน package `dataframe` ติดตั้งครั้งเดียวด้วย `qbit install dataframe`

<!-- docs-test: output -->
<!-- docs-test: package dataframe -->
```basic
'$IMPORT:'dataframe'
'$IMPORT:'dfai'
DEFLNG A-Z
nl$ = CHR$(10)
df = DF_ParseCSV("name,age,city,salary" + nl$ + "Ann,34,Bangkok,50000" + nl$ + "Bob,28,Phuket,42000" + nl$ + "Cat,,Bangkok,61000.5" + nl$ + "Dan,45,Bangkok," + nl$)
DF_Print df
PRINT DF_Shape$(df)
DF_Print DF_Filter(df, "age > 30 and city = 'Bangkok'")
DF_Print DF_GroupBy(df, "city", "salary:mean, name:count")
filled = DF_FillNA(DF_FillNA(df, "median", "age"), "mean", "salary")
DF_Print filled
Tensor_Print DF_ToTensor(DF_DropNA(df), "age, salary")
```

<!-- expected output -->
```text
  name   age     city   salary
0  Ann  34.0  Bangkok  50000.0
1  Bob  28.0   Phuket  42000.0
2  Cat   NaN  Bangkok  61000.5
3  Dan  45.0  Bangkok      NaN
(4, 4)
  name  age     city   salary
0  Ann   34  Bangkok  50000.0
3  Dan   45  Bangkok      NaN
      city  salary_mean  name_count
0  Bangkok     55500.25           3
1   Phuket     42000.00           1
  name  age     city        salary
0  Ann   34  Bangkok  50000.000000
1  Bob   28   Phuket  42000.000000
2  Cat   34  Bangkok  61000.500000
3  Dan   45  Bangkok  51000.166667
[[34, 50000],
 [28, 42000]]
```

data frame คือตารางที่แต่ละคอลัมน์มีชื่อ เหมือน `DataFrame` ของ pandas ใช้โหลดไฟล์ CSV
ทำความสะอาดและสำรวจข้อมูล แล้วแปลงตัวเลขเป็น tensor ให้ `ml` และ `nn` (ด้วย module `dfai`
ของ package `mlkit`) คอลัมน์หนึ่งเก็บตัวเลข
(ค่าที่หายไปคือ NaN) หรือข้อความ (ค่าที่หายไปคือข้อความว่าง) frame เป็น handle ชนิด LONG
ทุกฟังก์ชันคืน frame ใหม่โดยไม่แตะของเดิม มีเพียง `DF_Set` และ `DF_SetText` ที่แก้ช่องในที่เดิม
frame ที่กรองหรือเรียงแล้วยังคงเลขแถวเดิมเหมือน pandas (`DF_ResetIndex` เริ่มนับ 0 ใหม่)
คอลัมน์ที่เป็นจำนวนเต็มล้วนพิมพ์โดยไม่มีทศนิยม เว้นแต่มีค่าที่หายไปอยู่

รายชื่อคอลัมน์เขียนเป็นข้อความ `"age, salary"` (ชื่อที่มีจุลภาคหรือช่องว่างใส่ไว้ใน backtick)
นิพจน์ของการกรองและการคำนวณรู้จักตัวเลข ข้อความในเครื่องหมายคำพูด ชื่อคอลัมน์ `+ - * / % ^`,
`abs sqrt log log10 exp round floor ceil min max`, `= <> != < <= > >=`, `and or not`,
วงเล็บ, `isna(col)`, `notna(col)` และ `col in ('a', 'b')` การเปรียบเทียบกับค่าที่หายไป
เป็นเท็จ (ยกเว้น `<>` เป็นจริง)

- ไฟล์และข้อความ: `DF_ReadCSV(file$[, delimiter$[, header]])` (RFC 4180; `";"`, `"tab"`
  หรืออักขระใดก็ได้; ช่องว่าง `NA`, `NaN`, `null`, `N/A` และ `None` คือค่าที่หายไป),
  `DF_ParseCSV(text$[, ...])`, `DF_SaveCSV df, file$[, delimiter$]`, `DF_ToCSV$`
- ดูข้อมูล: `DF_Print df[, maxRows]` และ `DF_Str$` (เกิน `maxRows` ซึ่งค่าเริ่มต้นคือ 10
  จะแสดงแถวต้นและท้าย; 0 แสดงทั้งหมด), `DF_Rows`, `DF_Cols`, `DF_Shape$`, `DF_Names$`,
  `DF_Name$(df, i)`, `DF_Type$(df, col$)`, `DF_Head(df[, n])`, `DF_Tail`,
  `DF_Unique$(df, col$)` (บรรทัดละค่า), `DF_ValueCounts`, `DF_Describe` (count, mean,
  std, min, ควอไทล์, max คำนวณแบบเดียวกับ pandas)
- คอลัมน์และแถว: `DF_Select(df, cols$)`, `DF_Drop`, `DF_Rename(df, old$, new$)`,
  `DF_Filter(df, condition$)`, `DF_WhereValues(df, mask$)`,
  `DF_Sort(df, "dept, age desc"[, descending])` (ค่าที่หายไปอยู่ท้าย ค่าเท่ากันคงลำดับเดิม),
  `DF_DropDuplicates`
- สถิติ: `DF_GroupBy(df, keys$, aggs$)` เขียนเป็น `"col:func"` (`sum mean count size min max
  std median first nunique` ได้คอลัมน์ชื่อ `col_func` หรือตั้งชื่อเองด้วย
  `"salary:mean as avg_pay"`)
- ค่าที่หายไปและชนิด: `DF_FillNA(df, how$[, cols$])` (`"mean"`, `"median"`, `"mode"`
  หรือค่าที่ต้องการ), `DF_DropNA(df[, cols$])`,
  `DF_AsType(df, col$, "number" | "text" | "coerce")`
- คอลัมน์ใหม่และตัวเลขเป็นข้อความ: `DF_Compute(df, newCol$, expr$)`,
  `DF_SetColumnValues(df, col$, values$)`, `DF_ColumnValues$(df, col$)`,
  `DF_Values$(df[, cols$])`, `DF_FromValues(values$[, names$])` (บรรทัดแรกคือ shape
  เช่น `"20, 3"` ตามด้วยแถวละบรรทัด ค่าคั่นด้วยจุลภาค ค่าที่หายไปคือ `NaN`),
  `DF_GetDummies(df[, cols$[, dropFirst]])` (one-hot ชื่อ `col_value`),
  `DF_LabelEncode(df, col$)` (ชื่อคลาสได้จาก `DF_Classes$`)
- รวมตาราง: `DF_Merge(a, b, on$[, how$])` (`"inner"`, `"left"`, `"outer"`; key ที่หายไป
  ไม่จับคู่กับอะไร), `DF_Concat(a, b)`
- ช่อง: `DF_Get#(df, row, col$)`, `DF_GetText$`, `DF_IsNA`, `DF_Set df, row, col$, value`,
  `DF_SetText` (แถวเริ่มนับจาก 0)
- ไฟล์ Excel (รุ่น 0.2.0): `DF_SaveXLSX df, file$[, sheet$[, widths$]]` (แถวหัวตารางเป็นตัวหนา
  ตัวเลขเก็บเป็นตัวเลข ข้อความเป็น shared string แบบ UTF-8 ความกว้างคอลัมน์เป็นจำนวนอักขระ เช่น
  `"12, 30"` หรือ `""` ให้พอดีกับข้อความ), `DF_AddSheet df, sheet$[, widths$]` กับ
  `DF_SaveSheets file$` (หลายชีตในไฟล์เดียว), `DF_XLSXSheets$(file$)` (ชื่อชีตบรรทัดละชื่อ),
  `DF_ReadXLSX(file$[, sheet$[, header]])` (ชีตแรกหรือชีตที่ระบุชื่อ อ่าน shared string,
  inline string, ตัวเลข, `TRUE`/`FALSE` เป็นข้อความ ช่องว่างและช่อง error เป็นค่าที่หายไป
  วันที่ยังเป็นตัวเลข)
- กราฟ (รุ่น 0.2.0) บันทึกเป็น SVG หรือ PNG: `DF_Plot df, kind$, xCol$, yCols$, file$[, title$]`
  ในคำสั่งเดียว หรือ `c = DF_Chart(kind$[, title$])` โดย `kind$` คือ `"line"`, `"bar"`,
  `"stacked"`, `"scatter"`, `"pie"`, `"hist"` ใส่ข้อมูลด้วย `DF_ChartFrame c, df, xCol$, yCols$`
  (คอลัมน์ x ที่เป็นข้อความคือชื่อกลุ่ม คอลัมน์ตัวเลขคือตำแหน่งของจุด), `DF_ChartSeries c, name$, values()`
  หรือ `DF_ChartXY c, name$, xs(), ys()` (array ของ DOUBLE) แล้วใช้ `DF_ChartTitle`,
  `DF_ChartLabels c, xLabel$, yLabel$`, `DF_ChartCategories c, names$` (บรรทัดละชื่อ),
  `DF_ChartColors c, "#4e79a7, red"`, `DF_ChartLegend c, show`, `DF_ChartBins c, n` (10),
  `DF_ChartSize c, w, h` (640 x 400), `DF_ChartSave c, file$` (`.svg` หรือ `.png`),
  `DF_ChartSVG$(c)`, `DF_ChartFree c` แกนได้ขีดบอกค่าเป็นเลขกลม (1, 2 หรือ 5 คูณกำลังของสิบ)
  ข้อความใน SVG เป็น `<text>` แบบ UTF-8 จึงแสดงภาษาไทยได้ ส่วน PNG ใช้ฟอนต์ 8 x 16 ในตัว
  (ตัวอักษร code page 437 เท่านั้น ตัวอื่นเป็น `?`)
- `DF_Copy`, `DF_ResetIndex(df[, keep])`, `DF_Free` ข้อผิดพลาดหยุดโปรแกรม
  `DF_Strict 0` ทำให้ call ที่ล้มเหลวคืน 0 และตั้ง `LastError` แทน
- tensor (module `dfai` ของ package `mlkit` ซึ่ง import ทั้ง `tensor` และ `dataframe`):
  `DF_ToTensor(df[, cols$])`, `DF_FromTensor(t[, names$])`, `DF_Column(df, col$)`,
  `DF_SetColumn(df, col$, tensor)`, `DF_Where(df, maskTensor)` ตัวเลขส่งผ่านเป็นข้อความ
  จึงไม่มีค่าใดหาย

## onnx

อยู่ใน package `mlkit` ติดตั้งครั้งเดียวด้วย `qbit install mlkit`

เทรนใน Python แล้วรันใน BASIC โดย export โมเดลจาก PyTorch:

```python
torch.onnx.export(model.eval(), (torch.randn(1, 4),), "iris.onnx",
                  input_names=["x"], output_names=["scores"],
                  dynamic_axes={"x": {0: "batch"}, "scores": {0: "batch"}})
```

<!-- docs-test: skip needs a model file -->
```basic
'$IMPORT:'onnx'
DEFLNG A-Z
model = Onnx_Load("iris.onnx")
PRINT Onnx_Info$(model)
x = Tensor_From("[[5.1, 3.5, 1.4, 0.2], [6.7, 3.0, 5.2, 2.3]]")
scores = Onnx_Run(model, x)
Tensor_Print Tensor_ArgMax(scores, -1)
Onnx_Free model
```

ONNX คือรูปแบบไฟล์ที่ PyTorch (`torch.onnx.export`), TensorFlow (`tf2onnx`),
scikit-learn (`skl2onnx`) และ framework ส่วนใหญ่ใช้ export โมเดลที่เทรนแล้ว
`'$IMPORT:'onnx'` รันไฟล์เหล่านี้ได้ (ใช้งานอย่างเดียว ไม่เทรน) input และ output เป็น tensor
การคูณเมทริกซ์และ convolution ขนาดใหญ่ทำบน GPU เมื่อมีการ์ดจอให้ใช้ หลังสั่ง
`Tensor_Device "gpu"` input จะถูกส่งไปที่ GPU และ operator ที่มี kernel บน GPU จะเก็บผลไว้บน GPU
จนกว่าจะอ่าน output

- `model = Onnx_Load(fileName$)` (น้ำหนักที่เก็บแยกไฟล์จะอ่านจากโฟลเดอร์เดียวกัน; โมเดลที่ใช้
  operator ที่ไลบรารียังไม่รองรับจะหยุดตรงนี้และบอกชื่อ operator), `Onnx_Free model`
- input เดียว output เดียว: `y = Onnx_Run(model, x)`
- หลายตัว: `Onnx_SetInput model, inputName$, t` ทีละ input (`""` คือตัวแรก) แล้ว
  `Onnx_RunAll model` จากนั้น `Onnx_Output(model, outputName$)` หรือ
  `Onnx_OutputAt(model, index)`
- ดูข้างใน: `Onnx_Info$(model)` (input, output, opset, โปรแกรมที่สร้าง, operator),
  `Onnx_InputCount` / `Onnx_OutputCount`, `Onnx_InputName$` / `Onnx_OutputName$(model, index)`,
  `Onnx_InputShape$` / `Onnx_OutputShape$` (ขนาดที่เป็นชื่อ เช่น `batch` กำหนดตอนรัน)
- ค่าเป็น `SINGLE` input และ output ที่เป็นจำนวนเต็ม (เลข token, เลขคลาส, ข้อมูล quantized
  8 บิต) เป็นจำนวนเต็มที่แม่นยำถึง 16,777,216 น้ำหนักแบบ float16, bfloat16 และ double
  อ่านเป็น `SINGLE`
- operator: 156 ตัวของ opset 7 ถึง 21 และอีก 8 ตัวจาก domain `com.microsoft` ของ onnxruntime
  (`Attention`, `BiasGelu`, `FastGelu`, `FusedMatMul`, `Gelu`, `QuickGelu`,
  `SkipLayerNormalization`, `SkipSimplifiedLayerNormalization`) ครอบคลุม MLP, CNN
  (แบบ ResNet และ MobileNet รวม depthwise และ grouped convolution, convolution และ pooling
  แบบ 1 มิติและ 3 มิติ), ตัวตรวจจับวัตถุ YOLO, Transformer encoder (รวมถึงที่ผ่านการรวม
  operator ด้วย optimizer ของ onnxruntime), โมเดลที่มีลูปและเงื่อนไขจาก `torch.jit.script`
  (`If`, `Loop`, `Scan`) และโมเดล quantized (แบบ QDQ และ QOperator, int8 และ uint8,
  scale ต่อ tensor, ต่อ channel และแบบ block) ถ้าโมเดลใช้ operator ที่ไม่อยู่ในนี้
  `Onnx_Load` จะบอกชื่อ
- operator แบบสุ่มใช้ตัวสุ่มของไลบรารี (`Tensor_Seed` ทำให้ได้ผลเดิม) เว้นแต่ node นั้นมี
  `seed` ของตัวเอง
- ยังไม่รองรับ: tensor แบบ int4, float8 และข้อความ, `Scan` ของ opset 8, `Attention` ที่มี
  cache ของ key/value ก่อนหน้า, ชนิด sequence และ optional (`SequenceConstruct`,
  `Optional`, ...) และ operator อื่นของ `com.microsoft` ส่วน `GridSample` และ `RoiAlign`
  รับภาพ 2 มิติเท่านั้น และผลรวมจำนวนเต็มของ operator แบบ quantized แม่นยำตราบที่ไม่เกิน
  16,777,216

## llm

อยู่ใน package `mlkit` ติดตั้งครั้งเดียวด้วย `qbit install mlkit`

<!-- docs-test: output -->
<!-- docs-test: package mlkit -->
```basic
'$IMPORT:'llm'
DEFLNG A-Z
Tensor_Device "cpu"
Tensor_Seed 31
FOR i = 1 TO 40: txt$ = txt$ + "abc": NEXT
tok = LLM_CharTokenizer(txt$)
ids = LLM_Encode(tok, txt$)
PRINT LLM_VocabSize(tok); Tensor_Size&&(ids)
model = LLM_GPT(LLM_VocabSize(tok), 8, 1, 2, 16)
opt = NN_Optimizer(model, "adamw", 0.01)
FOR i = 1 TO 30: loss# = LLM_TrainText#(model, opt, ids, 2, 8): NEXT
PRINT LLM_Generate$(model, tok, "abc", 6, 0)
PRINT LLM_Decode$(tok, LLM_Encode(tok, "cab"))
```

<!-- expected output -->
```text
 3  120
abcabc
cab
```

โมเดลภาษาแบบ `transformers` ของ Hugging Face และ nanoGPT: tokenizer, โมเดล GPT ที่สร้างจาก
Transformer block, การเทรนบนข้อความ, น้ำหนัก GPT-2, Llama, Mistral, Qwen, Gemma และ Phi-3
และการสร้างข้อความ โมเดลเป็นโมเดลของ
`nn` จึงใช้ `NN_Optimizer`, `NN_Save`, `NN_Load`, `NN_Forward` และ `NN_Summary$` ได้
เลข token เป็น tensor

- tokenizer: `LLM_CharTokenizer(txt$)` (อักขระละหนึ่ง token),
  `LLM_TrainBPE(txt$, vocabSize[, minCount])` (byte-level BPE แบบ GPT-2 ที่เรียนจากข้อความ),
  `LLM_LoadTokenizer(folder$)` (`vocab.json` + `merges.txt`, `tokenizer.json` ของ
  Hugging Face หรือไฟล์ `.gguf`; tokenizer ของ GPT-2 ให้เลขตรงกับ Python), `LLM_SaveTokenizer tok, folder$`,
  `LLM_Encode(tok, txt$)`, `LLM_Decode$(tok, ids)`, `LLM_VocabSize`,
  `LLM_TokenText$(tok, id)`, `LLM_TokenId(tok, piece$)` (-1 ถ้าไม่ใช่ token เดียว),
  `LLM_FreeTokenizer` และ `LLM_ReadFile$(file$)` อ่านไฟล์ข้อความทั้งไฟล์
- GPT ใหม่: `LLM_GPT(vocab, context, layers, heads, dims[, dropout])` (embedding ของ
  token และตำแหน่ง, Transformer block ที่มี causal multi-head attention, น้ำหนัก output
  ใช้ร่วมกับ embedding) รับเลข token (N, T) ให้คะแนน (N, T, vocab) `LLM_Context(model)`
  คือ T ที่ยาวที่สุด สร้างเองทีละชั้นได้ด้วย `LLM_Positions`, `LLM_Attention`, `LLM_Block`,
  `LLM_TiedHead` ร่วมกับ `NN_Embedding` และ `NN_LayerNorm`
- การเทรน: `LLM_TrainText#(model, opt, ids[, iters[, batch[, context[, clip]]]])` เทรน
  `iters` รอบบนช่วงข้อความที่สุ่มจาก `ids` แล้วคืนค่า loss เฉลี่ย, `LLM_EvalText#` วัดโดยไม่เทรน,
  `LLM_Batch ids, batch, context, x, y` ให้ช่วงข้อความสำหรับลูปที่เขียนเอง
- การสร้างข้อความ: `LLM_Generate$(model, tok, prompt$, maxTokens[, temperature[, topK[, topP[, repeatPenalty]]]])`
  คืนข้อความที่ต่อจาก prompt (temperature 0 เลือก token ที่น่าจะเป็นที่สุด; หยุดที่ token
  จบข้อความของโมเดล และได้ผลเดิมเมื่อใช้ `Tensor_Seed` เดิม; `tok` เป็น 0 = ใช้ tokenizer ของโมเดล) เก็บ key และ value ของ token
  ก่อนหน้าไว้ token ใหม่แต่ละตัวจึงคำนวณแค่ขั้นเดียว `LLM_GenerateIds` ทำงานกับ tensor ของ
  token และ `LLM_Logits(model, ids)` ให้คะแนน
- การโหลด: `LLM_Load(path$[, options$])` อ่านโฟลเดอร์ Hugging Face (`config.json` +
  `model.safetensors`) หรือไฟล์ `.gguf` แล้วแนบ tokenizer ที่มากับโมเดลให้เอง ฟังก์ชันที่รับ
  `tok` จึงส่ง `0` ได้ (`LLM_Tokenizer(model)` คืน tokenizer นั้น, `LLM_SetTokenizer model, tok`
  แนบให้โมเดลที่สร้างเอง) options เป็นคำคั่นด้วยช่องว่าง: `q8_0` quantize น้ำหนักของโฟลเดอร์
  ตอนโหลด, `cpu` หรือ `gpu` เลือกอุปกรณ์ และท้ายสุด `mmproj=file` เพิ่มส่วนดูภาพของโมเดล GGUF ที่แยกไว้ในไฟล์ของมัน
  โมเดลที่ดูใหญ่เกินหน่วยความจำว่างยังโหลดต่อ
  โดยมีคำเตือนอยู่ใน `LastError` ส่วน `LLM_SaveGPT2 model, folder$` เขียน GPT เป็นโฟลเดอร์ที่
  `GPT2LMHeadModel.from_pretrained` อ่านได้ ผลที่ได้ตรงกับ `transformers` ของ PyTorch
- `LLM_Info$(model)` บอกข้อมูลโมเดลในบรรทัดเดียว (ตระกูล, จำนวนชั้น, head, ความกว้าง,
  จำนวน token, context, ชนิดน้ำหนัก, ขนาด, อุปกรณ์ และ `chat template` หรือ
  `fallback chat format`) `LLM_ChatPrompt$(model, system$, text$)` แสดงข้อความที่เทมเพลตแชต
  ของโมเดลสร้างจาก system และข้อความหนึ่งข้อความ โมเดลที่ไม่มีเทมเพลตใช้รูปแบบสำรอง
  `system` บรรทัดว่าง `User: text` แล้ว `Assistant:` อยากคุยกับโมเดล ใช้ `DIM bot AS AI`
  แล้ว `bot.UseModel m` (ดูหัวข้อ ai)

โมเดลที่โหลดได้:

| ตระกูล | `model_type` / สถาปัตยกรรมใน GGUF | ตัวอย่าง |
| --- | --- | --- |
| GPT-2 | `gpt2` | gpt2, distilgpt2, gpt2-medium |
| Llama | `llama` | Llama 2, Llama 3.x, TinyLlama, SmolLM |
| LLaVA | `llava` | LLaVA 1.5 (7B, 13B) คือ Llama ที่เห็นภาพ (`bot.Image`) ส่วน GGUF แยกส่วนดูภาพไว้ในไฟล์ `mmproj` ที่โหลดด้วย `mmproj=file` |
| Mistral | `mistral` | Mistral 7B |
| Mixtral | `mixtral` (GGUF: `llama` ที่มี experts) | Mixtral 8x7B |
| Qwen | `qwen2`, `qwen3` | Qwen2.5, Qwen3 |
| Qwen2-VL | `qwen2_vl` | Qwen2-VL (2B, 7B) เห็นภาพได้ทุกสัดส่วน (`bot.Image`) ส่วน GGUF แยกส่วนดูภาพไว้ในไฟล์ `mmproj` ที่โหลดด้วย `mmproj=file` |
| Qwen2.5-VL | `qwen2_5_vl` | Qwen2.5-VL (3B, 7B, 32B, 72B) เห็นภาพได้ทุกสัดส่วนแบบ Qwen2-VL แต่ส่วนดูภาพเร็วกว่าเมื่อภาพใหญ่ (บล็อกส่วนใหญ่ดูเฉพาะในหน้าต่างเล็ก ๆ) ส่วน GGUF (`qwen2vl`) แยกส่วนดูภาพไว้ในไฟล์ `mmproj` ที่โหลดด้วย `mmproj=file` |
| Gemma | `gemma`, `gemma2`, `gemma3`, `gemma3_text` | Gemma 2B และ 7B, Gemma 2, Gemma 3 โดย Gemma 3 ขนาด 4B ขึ้นไปเห็นภาพได้ด้วย (`bot.Image`) โฟลเดอร์มีส่วนนี้อยู่ในตัว ส่วน GGUF แยกไว้ในไฟล์ `mmproj` ที่โหลดด้วย `mmproj=file` |
| Phi-3 | `phi3` | Phi-3, Phi-3.5 mini |
| DeepSeek | `deepseek_v2`, `deepseek_v3` (GGUF: `deepseek2`) | DeepSeek-V2-Lite, DeepSeek-V3 |
| Falcon | `falcon` | Falcon 7B, 40B และ 180B, falcon-rw (ตำแหน่งแบบ ALiBi) |
| Mamba | `mamba`, `falcon_mamba`, `mamba2` (GGUF: `mamba`, `mamba2`) | Mamba 1 และ 2, FalconMamba ยังเทรนไม่ได้ |
| RWKV | `rwkv` | RWKV-4 (โฟลเดอร์ Hugging Face เท่านั้น เพราะ llama.cpp ไม่มี RWKV-4) ยังเทรนไม่ได้ |
| T5 | `t5` (GGUF: `t5`) | T5, T5 v1.1 และ Flan-T5 พร้อม tokenizer แบบ Unigram ของ SentencePiece พรอมต์คือข้อความล่าสุดที่ส่งให้ bot เท่านั้น (ไม่มีรูปแบบแชตและไม่จำรอบก่อน) ยังเทรนและใส่ adapter ไม่ได้ |

ไฟล์ GGUF เก็บน้ำหนักเป็น F32, F16, BF16, ชนิด Q4_0 ถึง Q8_0, ชนิด K (Q2_K ถึง Q8_K) หรือชนิด IQ ได้ และคงชนิดนั้น
ไว้ในหน่วยความจำ น้ำหนักของโฟลเดอร์ (F32, F16, BF16) เป็น Q8_0 ได้ด้วยตัวเลือก `q8_0`
ซึ่งเล็กลงราวหนึ่งในสี่
บน GPU น้ำหนักทุกชนิดข้างบนก็คงชนิดเดิมเช่นกัน ถ้าไม่ได้ระบุ `cpu` หรือ `gpu` โมเดลที่มีพารามิเตอร์ไม่ถึงราว
4 ล้านตัวจะอยู่บน CPU เพราะ CPU ทำงานกับโมเดลเล็กขนาดนั้นได้เร็วกว่า GPU

<!-- docs-test: skip needs a model file -->
```basic
'$IMPORT:'llm'
m = LLM_Load("qwen2.5-0.5b-instruct-q8_0.gguf")   ' หรือโฟลเดอร์: LLM_Load("gpt2")
PRINT LLM_Info$(m)
PRINT LLM_ChatPrompt$(m, "Be brief.", "Hi!")
Tensor_Seed 1
PRINT LLM_Generate$(m, 0, "The meaning of life is", 40, 0.7, 50, 0.9)
```

## ai

อยู่ใน package `mlkit` ติดตั้งครั้งเดียวด้วย `qbit install mlkit`

<!-- docs-test: skip needs an API key or a model download -->
```basic
'$IMPORT:'ai'
DIM bot AS AI
bot.Say "สวัสดี แนะนำตัวหน่อย"
```

คำสั่งชุดเดียวใช้ได้กับ AI ทุกแบบ ทั้งโมเดลที่รันในเครื่องนี้และบริการออนไลน์ `bot.Say`
ถามแล้วพิมพ์คำตอบออกมาทีละคำ ถ้าไม่ได้สั่ง `bot.Use` บอตจะใช้ตัวแปรสภาพแวดล้อม
`QBNEX_AI` ถ้าไม่มีก็ใช้บริการแรกที่มี key ในสภาพแวดล้อม (`ANTHROPIC_API_KEY` ต่อด้วย
`OPENAI_API_KEY` คู่กับ `OPENAI_MODEL` แล้วจึง `GEMINI_API_KEY`/`GOOGLE_API_KEY`)
ไม่มีการโหลดหรือเชื่อมต่อใดๆ จนกว่าจะถามคำถามแรก (หรือสั่ง `bot.Load`)

เลือกว่าใครตอบด้วย `bot.Use spec$`:

| `spec$` | ใครตอบ |
| --- | --- |
| `"anthropic"`, `"openai:gpt-x"`, `"gemini"` | บริการออนไลน์ เขียน `บริการ:โมเดล` โดยแยกที่ `:` ตัวแรก |
| `"openrouter"`, `"groq"`, `"mistral"`, `"deepseek"` | บริการออนไลน์อื่น (แบบเดียวกับ OpenAI) |
| `"ollama:llama3.2:3b"`, `"lmstudio"`, `"llamacpp"` | เซิร์ฟเวอร์ในเครื่องนี้ |
| `"qwen-0.5b"`, `"qwen-1.5b"`, `"llama-1b"`, `"llama-3b"` | โมเดลเล็ก ดาวน์โหลดครั้งเดียวแล้วรันในเครื่อง (`AI_Models` บอกรายชื่อ) |
| `"hf:owner/repo/file.gguf"` | ไฟล์โมเดลใดก็ได้บน Hugging Face ดาวน์โหลดครั้งเดียว |
| `"C:\models\x.gguf"` หรือโฟลเดอร์ | ไฟล์โมเดลหรือโฟลเดอร์แบบ Hugging Face ในเครื่อง |

`bot.UseModel m` ใช้โมเดลจาก `LLM_Load` หรือโมเดลที่เทรนเองด้วย `llm` ไฟล์ที่ดาวน์โหลด
เก็บใน `QBNEX_MODELS` (ค่าเริ่มต้นคือโฟลเดอร์ `qbnex/models` ใน cache ของผู้ใช้) แสดงความคืบหน้า
โหลดต่อได้เมื่อขาดกลางทาง และใช้ `HF_TOKEN` กับโมเดลที่ต้องขอสิทธิ์ `AI_Download$(name$)`
ดาวน์โหลดไว้ล่วงหน้า

| คำสั่ง | ทำอะไร |
| --- | --- |
| `bot.Say q$` | ถามแล้วพิมพ์คำตอบตามที่ได้มา |
| `a$ = bot.Ask(q$)` | ถามแล้วรอคำตอบทั้งหมด |
| `bot.Start q$` แล้ว `DO WHILE bot.More: PRINT bot.Piece;: LOOP` | รับคำตอบทีละชิ้นในลูปของตัวเอง |
| `bot.Last` | คำตอบเต็มล่าสุด |
| `bot.System t$` | บอกว่า AI ควรเป็นใครหรือทำอะไร ตลอดการสนทนา |
| `bot.Temperature v#`, `bot.MaxTokens n` | 0 = ตอบเหมือนเดิมทุกครั้ง; ความยาวคำตอบสูงสุด |
| `bot.Key k$`, `bot.Server url$`, `bot.Timeout s` | API key, ที่อยู่เซิร์ฟเวอร์, เวลารอเป็นวินาที |
| `bot.Option name$, value$` | `top_k`, `top_p`, `repetition_penalty` (โมเดลในเครื่อง: 1 คือปิด, 1.1 ช่วยให้โมเดลเล็กเลิกพูดวน), `device` (`cpu`/`gpu`), `quantize` (`q8_0`), `progress` (`off`) สำหรับ `bot.Serve`: `listen`, `api_key` และสำหรับ `bot.Train`: `lora_rank`, `lora_alpha`, `lora_targets`, `learning_rate`, `batch` |
| `bot.Image path$` | แนบรูป (PNG, JPEG, GIF, WebP ไม่เกิน 7.5 MB หรือ URL `http(s)`) ไปกับคำถามถัดไป เรียกซ้ำเพื่อแนบหลายรูป โมเดลในเครื่องรับไฟล์ PNG, JPEG หรือ BMP และต้องเป็นโมเดลที่เห็นภาพได้ (Gemma 3 ขนาด 4B ขึ้นไป, LLaVA 1.5, Qwen2-VL หรือ Qwen2.5-VL) |
| `bot.Add role$, t$` | เพิ่มบรรทัดตัวอย่าง (`user` หรือ `ai`) โดยไม่ถาม |
| `bot.Forget`, `h$ = bot.History`, `bot.Restore h$` | เริ่มใหม่; เก็บบทสนทนาเป็น JSON แล้วใส่คืน |
| `bot.Info`, `bot.TokensIn`, `bot.TokensOut` | ใครตอบ; จำนวน token ของคำถามและคำตอบล่าสุด |
| `bot.Error`, `bot.Free` | สาเหตุที่คำสั่งล่าสุดไม่สำเร็จ (`""` = สำเร็จ); ปล่อยทิ้ง |

ข้อผิดพลาดไม่ทำให้โปรแกรมหยุด: `Ask` คืน `""`, `Say` พิมพ์ `[AI error] ...` และ
`bot.Error` กับ `LastError` เก็บข้อความไว้ API key จะไม่ปรากฏใน error, `bot.Info` หรือ
history บอตแต่ละตัวมีบทสนทนาของตัวเอง `DIM team(1 TO 2) AS AI` จึงได้บอตสองตัวที่คุยกันเองได้
ใช้ไม่ได้ใน web build

### ให้ AI เรียกโปรแกรมของเรา

<!-- docs-test: skip needs an API key or a model download -->
```basic
bot.Tool "weather", "อากาศตอนนี้ของเมืองที่ระบุ", "city"
a$ = bot.Ask("ที่เชียงใหม่ฝนตกไหม")
DO WHILE bot.ToolCalled
    IF bot.ToolName = "weather" THEN bot.ToolResult "ฝนตกเล็กน้อย 24 องศา"
    a$ = bot.Continue
LOOP
PRINT a$
```

`bot.Tool name$, description$, params$` เสนอเครื่องมือให้ AI ใช้กับทุกคำถามต่อจากนี้
`params$` เป็นชื่ออาร์กิวเมนต์คั่นด้วยจุลภาค (ทุกตัวเป็นสตริง) หรือ JSON schema เต็มที่ขึ้นต้นด้วย `{`
หรือเว้นว่างถ้าไม่มีอาร์กิวเมนต์ เมื่อ AI ขอใช้เครื่องมือแทนการตอบ `bot.ToolCalled` จะเป็น -1
`bot.ToolName`, `bot.ToolArg(name$)` และ `bot.ToolArgs` (JSON) บอกว่าขออะไร
`bot.ToolResult t$` ส่งผลของเครื่องมือนั้น (ถ้าขอหลายตัว ตัวถัดไปจะแสดงแทน) แล้ว `bot.Continue`
ส่งผลทั้งหมดกลับไปและรอคำตอบ ซึ่งอาจขอเครื่องมืออีกก็ได้ `bot.Say` ที่ได้คำขอเครื่องมือจะพิมพ์
`[AI wants tool name]` ถ้าถามคำถามใหม่โดยไม่ส่งผล AI จะได้รับข้อความว่าโปรแกรมไม่ได้ส่งผลให้
ใช้ได้กับ Anthropic, OpenAI (และบริการแบบเดียวกัน), Gemini และโมเดลในเครื่องที่ chat template
รับ tools ได้ เช่น Qwen 2.5 และ Llama 3.1 ส่วนโมเดลอื่นตอบ `this model was not trained to call tools`
ดูตัวอย่างเต็มใน [`ai_tools.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_tools.bas)

### เปิดโมเดลในเครื่องให้โปรแกรมอื่นใช้

<!-- docs-test: skip waits for ESC and needs a model download -->
```basic
bot.Use "qwen-0.5b"
bot.Serve 9931
```

`bot.Serve port&` (ถ้าไม่ใส่คือ 9931) ตอบตาม chat API ของ OpenAI ที่ `http://127.0.0.1:port/v1`
จนกว่าจะกด ESC: `POST /v1/chat/completions` (รับ `stream`, `temperature`, `top_p`, `repetition_penalty`,
`max_completion_tokens` หรือ `max_tokens` และ `tools` ถ้าโมเดลรับได้ ส่วนคิด `<think>` ของ Qwen 3 หรือ DeepSeek-R1
แยกไปอยู่ใน `reasoning_content` แบบที่ llama.cpp ส่ง) กับ `GET /v1/models`
พิมพ์หนึ่งบรรทัดต่อทุก request แต่ละ request มีบทสนทนาของตัวเอง บทสนทนาของบอตเองไม่เปลี่ยน
โปรแกรม QBNex อื่นเรียกได้ด้วย `bot.Use "llamacpp"` (เพิ่ม `bot.Server` ถ้าใช้พอร์ตอื่นหรืออยู่คนละเครื่อง)
เครื่องนี้เท่านั้นที่ต่อได้ ตั้ง `bot.Option "listen", "0.0.0.0"` เพื่อเปิดให้เครื่องอื่นในเครือข่าย (จะมีคำเตือน)
และ `bot.Option "api_key", k$` เพื่อบังคับให้ทุก request ส่ง `Authorization: Bearer k$`
ใช้ได้กับโมเดลในเครื่องเท่านั้น

### สอนเรื่องใหม่ให้โมเดลในเครื่อง

<!-- docs-test: skip needs a model download and minutes of training -->
```basic
bot.Use "qwen-0.5b"
bot.Example "ร้านเปิดกี่โมง", "เปิด 9 โมงถึง 2 ทุ่มทุกวันค่ะ"
bot.ExamplesFrom "faq.jsonl"
bot.Train 3
bot.SaveSkill "shop_skill"
' ครั้งหน้า: bot.Use "qwen-0.5b+shop_skill"
```

`bot.Example q$, a$` เก็บคำถามกับคำตอบที่อยากให้โมเดลเรียน (ใช้ข้อความ `bot.System` ตอนนั้นด้วย)
`bot.ExamplesFrom path$` อ่านไฟล์ JSON Lines บรรทัดละหนึ่งตัวอย่าง: `{"q": "...", "a": "..."}`
หรือ `{"messages": [...]}` ที่ข้อความสุดท้ายเป็นคำตอบ `bot.Train epochs&` (ถ้าไม่ใส่คือ 3) วนเรียนตัวอย่าง
ทั้งหมดตามจำนวนรอบ หลัง step แรกจะพิมพ์เวลาโดยประมาณ และพิมพ์ loss ทุกรอบ (ยิ่งต่ำยิ่งดี) จากนั้นบอต
ตอบด้วยสิ่งที่เรียนแล้ว โมเดลเรียนเฉพาะคำตอบ ส่วนคำถามเป็นสิ่งที่ให้ไว้ `bot.SaveSkill folder$` บันทึก
สิ่งที่เรียนเป็น LoRA adapter (`adapter_model.safetensors` กับ `adapter_config.json` แบบเดียวกับที่
PEFT และเครื่องมืออื่นอ่าน) แล้ว `bot.Use "model+folder"` โหลดโมเดลพร้อม adapter นั้น
`LLM_Load(path$, "lora=folder")` ทำแบบเดียวกันสำหรับ `llm` (ใส่ `lora=` ไว้ท้ายสุด path ของโฟลเดอร์
มีช่องว่างได้) adapter ที่เทรนที่อื่นด้วย PEFT ก็โหลดแบบนี้ได้

น้ำหนักของโมเดลเองไม่เปลี่ยนและคงชนิดที่เก็บไว้ (GGUF แบบ q4 หรือ q8 เทรนได้ทั้งอย่างนั้น) ที่เรียนคือ
เมทริกซ์เล็กๆ ที่เพิ่มบน projection ตั้งค่าได้ด้วย `bot.Option`: `lora_rank` (8), `lora_alpha` (16),
`learning_rate` (0.0002; ถ้ามีตัวอย่างน้อย 0.001 ขึ้นไปจะเรียนเร็วกว่า), `batch` (4 ตัวอย่างต่อ step),
`lora_targets` (ทุก projection ของ attention ที่โมเดลมี: `q_proj,k_proj,v_proj,o_proj` ส่วน DeepSeek ใช้
`q_a_proj,q_b_proj,kv_a_proj_with_mqa,kv_b_proj` แทน `q_proj,k_proj,v_proj`; เพิ่ม `gate_proj,up_proj,down_proj`
เพื่อเรียนได้มากขึ้น) การเทรนและการตอบด้วย adapter ทำที่เดียวกับที่โมเดลอยู่ คือบน GPU ถ้าโหลดไว้ที่นั่น
ไม่อย่างนั้นก็บน CPU เทรนได้กับ Llama, Mistral, Mixtral, Qwen 2 และ 3, Gemma 1 ถึง 3, Phi-3, DeepSeek V2
กับ V3 และ Falcon ในโมเดลแบบ mixture of experts `gate_proj,up_proj,down_proj` ใส่ adapter ให้ทุก expert (gate กับ up
อยู่ในเมทริกซ์เดียวกันจึงต้องเลือกทั้งคู่หรือไม่เลือกเลย) และให้ shared expert ของ DeepSeek โดยบันทึกแบบที่
`target_parameters` ของ PEFT เขียน ส่วน Phi-3 บันทึกบน `qkv_proj` กับ `gate_up_proj` ที่รวมกันอยู่ แบบเดียวกับ PEFT
และ Falcon บันทึกบน `query_key_value`, `dense`, `dense_h_to_4h` และ `dense_4h_to_h` ของมันเอง (Falcon ไม่มี `up_proj`)
step แรกจะเตือนถ้าการเทรนดูจะใช้หน่วยความจำเกินที่ว่างอยู่ และเตือนโมเดลที่ใหญ่กว่าราว 1.5 พันล้าน
พารามิเตอร์ซึ่งเทรนบน CPU ช้ามาก บริการออนไลน์ตอบ `only models on this computer can be trained`
ดูตัวอย่างใน [`ai_teach.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_teach.bas)
