# กราฟิกและ 3 มิติ

[สารบัญคู่มือ](../README.md) · [English](../en/graphics-3d.md)

## กราฟิก 2 มิติ (ใช้ได้แล้ว)

กราฟิกทั้งหมดของ QBasic และ QB64 รันบน runtime ภาษา Rust ได้แก่
`SCREEN` 0-2 และ 7-13, หน้า 32-bit ของ `_NEWIMAGE`, `PSET`, `LINE`, `CIRCLE`,
`PAINT`, `DRAW`, `VIEW`/`WINDOW`, `GET`/`PUT`, `PCOPY`, `_PUTIMAGE`,
`_LOADIMAGE` (รูปแบบไฟล์ที่ QB64 อ่านได้: PNG, JPEG, BMP, PCX ...),
ฟอนต์ TrueType ด้วย `_LOADFONT`, palette, alpha blending, `_DISPLAY`,
`_LIMIT`, คีย์บอร์ด เมาส์ และจอยเกม หน้าต่างใช้ winit กับ wgpu หรือ softbuffer
ไม่ต้องมี OpenGL, FreeGLUT หรือ FreeType

ถ้าหน้าจอเป็นภาพแบบ hardware (โหมด 33) การ์ดจอจะเป็นตัววาด

```basic
SCREEN _NEWIMAGE(640, 480, 33)
DO
    LINE (0, 0)-(639, 479), _RGB32(20, 30, 60), BF   ' เริ่มภาพใหม่
    LINE (x, 200)-(x + 80, 280), _RGB32(255, 180, 0), BF
    x = (x + 4) MOD 640
    _DISPLAY
    _LIMIT 60
LOOP UNTIL _KEYHIT = 27
```

`LINE`, `PSET`, `CIRCLE` และ `_PUTIMAGE` จะถูกรวบรวมไว้ตั้งแต่คำสั่งที่วาดทับทั้งภาพ
แล้วการ์ดจอวาดให้ตอน `_DISPLAY` ส่วน `_COPYIMAGE(image, 33)` ได้สำเนาแบบ hardware
ที่นำไปวางบนหน้าจอได้แบบเดียวกัน คำสั่งอื่นใช้กับภาพเหล่านี้ได้ครบ แต่ runtime ต้องวาด
ส่วนที่รวบรวมไว้เองก่อน ถ้าใช้ `POINT`, `PRINT` หรือ `PAINT` ทุกเฟรมจึงไม่เร็วขึ้น
เครื่องที่ไม่มีการ์ดจอได้ภาพเหมือนกัน

## สามเหลี่ยม 3 มิติ: `_MAPTRIANGLE` (ใช้ได้แล้ว)

`_MAPTRIANGLE` แบบ 3 มิติของ QB64 ใช้ได้

```basic
SCREEN _NEWIMAGE(640, 480, 32)
tex& = _LOADIMAGE("brick.png", 32)
_DEPTHBUFFER ON
_MAPTRIANGLE _CLOCKWISE (0, 0)-(63, 0)-(0, 63), tex& TO(-1, 1, -3)-(1, 1, -3)-(-1, -1, -3), , _SMOOTH
_DISPLAY
```

การฉายภาพ, depth buffer (`_DEPTHBUFFER ON|LOCK|OFF`), การตัดด้านหลัง
(`_CLOCKWISE`/`_ANTICLOCKWISE`), การกรองแบบ `_SMOOTH*` และ alpha ทำงาน
เหมือน QB64 รูปแบบ 3 มิติวาดได้เฉพาะ
ภาพ 32-bit (ภาพแบบอื่นได้ error 5) และแต่ละภาพเก็บ depth buffer ไว้จนกว่าจะ
สั่ง `_DEPTHBUFFER _CLEAR` หรือคืนภาพนั้น และไม่มีระนาบไกล (far plane)
ถ้ามี GPU แบบฮาร์ดแวร์ (การ์ดจอหรือ GPU ในตัวซีพียู) build มาตรฐานจะเก็บ
สามเหลี่ยม 3 มิติไว้แล้ววาดบน GPU ทีเดียวก่อนที่โปรแกรมจะดูภาพนั้นอีก
ซึ่งทำให้สามเหลี่ยมใหญ่เร็วขึ้นหลายเท่า พิกเซลที่ขอบอาจปัดต่างจากแบบซอฟต์แวร์เล็กน้อย
ถ้าไม่มี (มีแค่ adapter แบบ software เช่น WARP หรือตั้ง `QB_GPU=off`) และกับภาพที่
`_MEMIMAGE` ส่งพิกเซลออกไปแล้ว จะวาดด้วย renderer แบบ software
หน้าต่างแสดงผลเฟรมแบบซอฟต์แวร์จนกว่าโปรแกรมจะได้ใช้ GPU จริง คือสร้างภาพแบบฮาร์ดแวร์
(โหมด 33) หรือการย่อขยายภาพให้พอดีหน้าต่างใช้ซีพียูนาน จากนั้นจึงแสดงผลด้วย wgpu
เว้นแต่ไม่มีการ์ดจอแบบฮาร์ดแวร์หรือตั้ง `QB_GPU=off`

GPU ใช้ผ่าน Direct3D 12 บน Windows, Vulkan บน Windows และ Linux, Metal บน macOS
และ OpenGL (3.3 หรือ ES 3.0 ขึ้นไป) บน Windows และ Linux โปรแกรมเลือกตัวแรกตามลำดับนี้
ที่มีการ์ดจอแบบฮาร์ดแวร์ การ์ดจอที่มีแค่ไดรเวอร์ OpenGL จึงใช้งานได้ด้วย
ตั้ง `QB_GPU=opengl`, `vulkan`, `dx12` หรือ `metal` เพื่อเลือกเอง และ
`QB_GPU=opengl,verbose` จะพิมพ์บอกด้วยว่าใช้อะไร ทุกแบบวาดภาพได้เหมือนกัน
ส่วน `SUB _GL` มี OpenGL context ของตัวเอง ไม่ขึ้นกับค่านี้

## 3 มิติระดับสูง: model, กล้อง, แสง

คำสั่งเหล่านี้ใช้ได้บนทุกเครื่องและใน[เบราว์เซอร์](web.md) โดยวาดด้วย GPU
หรือด้วย adapter แบบ software (WARP, llvmpipe) เมื่อไม่มี GPU
ถ้าไม่มี adapter เลย ตั้ง `QB_GPU=off` หรือรันในเบราว์เซอร์ CPU จะวาดภาพเดียวกันให้
มีแค่ `_SHADER` ที่ต้องใช้ GPU: ในกรณีเหล่านี้ `_GPU3D` คืน 0 และ mesh ที่ใช้ shader
จะวาดด้วยแสงปกติ จึงควรเช็ก `_GPU3D` เฉพาะในโปรแกรมที่ขาด shader ไม่ได้

`_LOADMODEL` อ่านรูปทรง สีพื้น และ texture ของไฟล์ glTF แต่ไม่อ่าน skin และ animation
ให้ขยับ model ด้วย `_DRAW3D`

error เหมือนกันทุกที่ คือ handle ของ
mesh, แสง หรือ shader ที่ไม่มีอยู่ได้ error 258 และอาร์กิวเมนต์ผิดได้ error 5
(เช่น kind ของ `_LIGHT` ที่ไม่ใช่ 1 หรือ 2, ทิศของแสงแบบทิศทางเป็นเวกเตอร์ศูนย์,
eye = target ใน `_CAMERA`, มุมมองนอกช่วง 1-179 หรือ near >= far ใน
`_CAMERARANGE`) เอกสารออกแบบ: [`docs/dev/3d-api.md`](../../dev/3d-api.md)

```basic
SCREEN _NEWIMAGE(800, 600, 32)

box& = _MESHCUBE(1)
floor& = _MESHPLANE(20, 20)
_MESHCOLOR floor&, _RGBA32(80, 120, 80, 255)
tex& = _NEWIMAGE(64, 64, 32)
_MESHTEXTURE box&, tex&

' a mesh from vertices (numbered from 0 in the order given)
_MESHBEGIN
_MESHVERTEX 0, 1, 0, 0.5, 0
_MESHVERTEX -1, 0, 0, 0, 1
_MESHVERTEX 1, 0, 0, 1, 1
_MESHTRIANGLE 0, 1, 2
tri& = _MESHEND

_CAMERA (0, 3, 8) TO (0, 0, 0), 60         ' eye TO target, vertical field of view
_CAMERARANGE 0.1, 1000
_AMBIENT _RGB32(255, 255, 255), 0.2
sun& = _LIGHT(1, -1, -2, -1, _RGB32(255, 250, 240), 1)       ' 1 = directional
lamp& = _LIGHT(2, 2, 2, 0, _RGB32(255, 200, 120), 2, 6)       ' 2 = point, range 6

FOR frame = 1 TO 3
    a! = a! + 1
    _CLEAR3D _RGB32(20, 20, 40)
    _DRAW3D floor&
    _DRAW3D box&, 0, 0.5, 0, 0, a!, 0                 ' position, rotation (degrees)
    _DRAW3D tri&, 3, 1, 0, 0, -a!, 0, 0.5, 0.5, 0.5   ' ... and scale
    _DISPLAY
NEXT
_FREEMESH box&: _FREELIGHT lamp&
```

| คำสั่ง / ฟังก์ชัน | ความหมาย |
| --- | --- |
| `_LOADMODEL(file$)` | โหลด glTF 2.0 (.gltf/.glb) คืน -1 ถ้าโหลดไม่ได้ |
| `_MESHCUBE(size!)`, `_MESHPLANE(w!, d!)` | รูปทรงพื้นฐาน |
| `_MESHBEGIN` · `_MESHVERTEX x!, y!, z! [, u!, v!]` · `_MESHTRIANGLE a&, b&, c&` · `_MESHEND` | สร้าง mesh เอง `_MESHEND` คืน handle (-1 ถ้าไม่มีสามเหลี่ยม) จุดยอดนับจาก 0 |
| `_MESHCOLOR m&, colour~&` · `_MESHTEXTURE m&, img&` · `_FREEMESH m&` | วัสดุ (texture จากภาพ 32-bit), คืนหน่วยความจำ |
| `_DRAW3D m& [, x, y, z] [, rx, ry, rz] [, sx, sy, sz]` | เข้าคิววาด (มุมเป็นองศา ลำดับ Y-X-Z) แล้ววาดจริงตอน `_DISPLAY` |
| `_CAMERA (x, y, z) TO (tx, ty, tz) [, fov!]` | กล้องแบบ perspective (มุมมองแนวตั้งเป็นองศา ค่าเริ่มต้น 60) |
| `_CAMERAORTHO (x, y, z) TO (tx, ty, tz), height!` | กล้องแบบ orthographic |
| `_CAMERARANGE near!, far!` | ระยะตัดภาพ (ค่าเริ่มต้น 0.1, 1000) |
| `_AMBIENT colour~& [, intensity!]` | แสงโดยรอบ |
| `_LIGHT(kind&, x, y, z, colour~&, intensity! [, range!])` | แหล่งแสง: kind 1 = ทิศทาง (x, y, z คือทิศ), 2 = จุด (x, y, z คือตำแหน่ง) |
| `_LIGHTON l&, on&` · `_FREELIGHT l&` | เปิดปิด (เปิดพร้อมกันได้สูงสุด 8 ดวง), คืนหน่วยความจำ |
| `_CLEAR3D [colour~&]` | ล้างสีและ depth ของชั้น 3 มิติ |
| `_GPU3D` | คืน -1 เมื่อ GPU วาด 3 มิติ (ใช้ `_SHADER` ได้) และ 0 เมื่อ CPU วาดแทน |
| `_SHADER(wgsl$)` · `_SHADERERROR$` | คอมไพล์ฟังก์ชัน WGSL `fn shade(i: ShadeIn) -> vec4<f32>` คืน -1 เมื่อคอมไพล์ไม่ผ่าน และ `_SHADERERROR$` บอกบรรทัด คอลัมน์ และเหตุผล ส่วน runner ที่ build โดยไม่มี `gpu` (`QBNEX_GPU=0`) จะคืน handle โดยไม่ตรวจโค้ด |
| `_SHADERPARAM sh&, index&, value!` · `_MESHSHADER m&, sh&` · `_FREESHADER sh&` | ตั้งพารามิเตอร์ 1 ใน 16 ตัว, วาด mesh ด้วย shader นั้น (0 = แสงปกติ), คืนหน่วยความจำ |
