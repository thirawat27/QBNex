# Graphics and 3D

[Manual index](../README.md) · [ภาษาไทย](../th/graphics-3d.md)

## 2D graphics (Available)

All QBasic and QB64 graphics run on the Rust runtime: `SCREEN` 0-2 and 7-13,
`_NEWIMAGE` 32-bit pages, `PSET`, `LINE`, `CIRCLE`, `PAINT`, `DRAW`,
`VIEW`/`WINDOW`, `GET`/`PUT`, `PCOPY`, `_PUTIMAGE`, `_LOADIMAGE` (the formats
QB64 reads: PNG, JPEG, BMP, PCX, ...), TrueType fonts with `_LOADFONT`, palettes, alpha
blending, `_DISPLAY`, `_LIMIT`, keyboard, mouse and gamepads. The window
uses winit with wgpu or softbuffer; no OpenGL, FreeGLUT or FreeType is needed.

The graphics card draws the picture when the screen is a hardware image (mode 33):

```basic
SCREEN _NEWIMAGE(640, 480, 33)
DO
    LINE (0, 0)-(639, 479), _RGB32(20, 30, 60), BF   ' starts a new picture
    LINE (x, 200)-(x + 80, 280), _RGB32(255, 180, 0), BF
    x = (x + 4) MOD 640
    _DISPLAY
    _LIMIT 60
LOOP UNTIL _KEYHIT = 27
```

`LINE`, `PSET`, `CIRCLE` and `_PUTIMAGE` are collected from a drawing that covers the
whole image and shown by the graphics card at `_DISPLAY`. `_COPYIMAGE(image, 33)` makes a
hardware copy, which can be put on the screen the same way. Everything else works on
these images too; the runtime then draws the collected part itself first, so `POINT`,
`PRINT` or `PAINT` in every frame costs the gain. Without a graphics card the picture is
the same.

## 3D triangles: `_MAPTRIANGLE` (Available)

QB64's 3D form of `_MAPTRIANGLE` works:

```basic
SCREEN _NEWIMAGE(640, 480, 32)
tex& = _LOADIMAGE("brick.png", 32)
_DEPTHBUFFER ON
_MAPTRIANGLE _CLOCKWISE (0, 0)-(63, 0)-(0, 63), tex& TO(-1, 1, -3)-(1, 1, -3)-(-1, -1, -3), , _SMOOTH
_DISPLAY
```

Projection, depth buffer (`_DEPTHBUFFER ON|LOCK|OFF`), culling
(`_CLOCKWISE`/`_ANTICLOCKWISE`), `_SMOOTH*` filtering and alpha follow
QB64. The 3D form draws on 32-bit images only (error 5 otherwise), and each
image keeps its depth buffer until `_DEPTHBUFFER _CLEAR` or until the image is
freed. It has no far plane. With a hardware GPU (a graphics card or an
integrated one) the standard builds collect the 3D triangles and draw them on
the GPU in one batch before the program looks at the image again, which makes
large triangles many times faster; edge pixels can round differently than in
software. Without one (only a software adapter such as WARP, or
`QB_GPU=off`), and on an image whose pixels `_MEMIMAGE` handed out, the
software renderer draws them. A window shows its frames in software until the
program has a use for the GPU: it makes a hardware image (mode 33), or scaling
the picture to the window takes the processor long. From then on wgpu
presents the frames, unless there is no hardware adapter or `QB_GPU=off`.

The GPU is used through Direct3D 12 on Windows, Vulkan on Windows and Linux,
Metal on macOS, and OpenGL (3.3 or ES 3.0 and later) on Windows and Linux. The
program takes the first of them, in this order, that has a hardware adapter, so
a card with only an OpenGL driver is used too. `QB_GPU=opengl`, `vulkan`,
`dx12` or `metal` picks one, and `QB_GPU=opengl,verbose` also prints what is
used. All of them draw the same pictures. `SUB _GL` has an OpenGL context of its
own, whatever is chosen here.

## High-level 3D: models, camera, lights

These statements work on every computer and in a [browser](web.md). The GPU
draws them, or a software adapter (WARP, llvmpipe) when there is no GPU. With
no adapter at all, with `QB_GPU=off` and in a browser the processor draws the
same picture. Only a `_SHADER` needs a GPU: there `_GPU3D` returns 0, and a
mesh with a shader is drawn with the normal lighting. So check `_GPU3D` only in
a program that cannot do without its shaders.

`_LOADMODEL` reads the shapes, base colours and textures of a glTF file, not
its skins and animations. Move a model with `_DRAW3D`.

Errors are the same everywhere: an unknown mesh, light or shader handle is error 258, and bad
arguments are error 5 (for example a `_LIGHT` kind other than 1 or 2, a zero
direction for a directional light, eye = target in `_CAMERA`, a field of
view outside 1-179, or near >= far in `_CAMERARANGE`). Design (in Thai):
[`docs/dev/3d-api.md`](../../dev/3d-api.md).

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

| Statement / function | Meaning |
| --- | --- |
| `_LOADMODEL(file$)` | Load glTF 2.0 (.gltf/.glb); -1 when it cannot be loaded. |
| `_MESHCUBE(size!)`, `_MESHPLANE(w!, d!)` | Primitives. |
| `_MESHBEGIN` · `_MESHVERTEX x!, y!, z! [, u!, v!]` · `_MESHTRIANGLE a&, b&, c&` · `_MESHEND` | Build a mesh; `_MESHEND` returns its handle (-1 without triangles). Vertices are numbered from 0. |
| `_MESHCOLOR m&, colour~&` · `_MESHTEXTURE m&, img&` · `_FREEMESH m&` | Material (texture from a 32-bit image), free. |
| `_DRAW3D m& [, x, y, z] [, rx, ry, rz] [, sx, sy, sz]` | Queue a draw (angles in degrees, order Y-X-Z); drawn at `_DISPLAY`. |
| `_CAMERA (x, y, z) TO (tx, ty, tz) [, fov!]` | Perspective camera (vertical field of view in degrees, default 60). |
| `_CAMERAORTHO (x, y, z) TO (tx, ty, tz), height!` | Orthographic camera. |
| `_CAMERARANGE near!, far!` | Clipping range (default 0.1, 1000). |
| `_AMBIENT colour~& [, intensity!]` | Ambient light. |
| `_LIGHT(kind&, x, y, z, colour~&, intensity! [, range!])` | Light: kind 1 = directional (x, y, z is the direction), 2 = point (x, y, z is the position). |
| `_LIGHTON l&, on&` · `_FREELIGHT l&` | Switch (at most 8 lights on), free. |
| `_CLEAR3D [colour~&]` | Clear colour and depth of the 3D layer. |
| `_GPU3D` | -1 when the GPU draws 3D, so `_SHADER` works; 0 when the processor does. |
| `_SHADER(wgsl$)` · `_SHADERERROR$` | Compile a WGSL function `fn shade(i: ShadeIn) -> vec4<f32>`; -1 when it does not compile, and `_SHADERERROR$` gives the line, column and reason; a runner built without `gpu` (`QBNEX_GPU=0`) returns a handle without checking the code. |
| `_SHADERPARAM sh&, index&, value!` · `_MESHSHADER m&, sh&` · `_FREESHADER sh&` | Set one of 16 parameters, draw a mesh with the shader (0 = normal lighting), free. |
