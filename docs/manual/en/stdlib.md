# Standard library

[Manual index](../README.md) · [ภาษาไทย](../th/stdlib.md)

The standard library is BASIC source under `compiler/stdlib`, imported per
module by its short name:

```basic
'$IMPORT:'collections'
'$IMPORT:'regex'
```

The import line can be anywhere in the main file (see
[language](language.md#standard-library-modules-importname)). Each module is
loaded once, whatever the order, even when another module imports it too.
`'$IMPORT:'qbnex'` imports every module of the standard library at once (the
modules of [packages](packages.md) are imported by name):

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

Procedures are named `Module_Name` (`Str_Replace`, `Regex_Test`). They are
declared with a type suffix (`Str_Replace$`), but a call does not need it, so
this page writes them without: `Str_Trim(s$)`, `names.Get(0)`, `LastError`.
The suffix is still allowed. A variable that takes a string result needs a
string type, from `DIM name AS STRING` or a `$` suffix (`name$ = names.Get(0)`).
The library types `List`, `Dict`, `Set`, `Url` and `Result` are
used with [method calls](language.md#method-calls-on-type-values):
`names.Add "Ann"` is `List_Add names, "Ann"` and `names.Count` is
`List_Count(names)`. Both forms work. The language server shows the
declaration and the module of every library procedure on hover.

Only the names on this page belong to the library. The compiler renames the
parameters and local variables inside library procedures to
`QBNexLib_<name>`, so your program can have its own `FUNCTION count`,
`SUB p` or `CONST sep` next to any import. Names that start with `QBNexLib_`
are kept for this and cannot be used in a program. If one of your names is
also a public name of an imported module (`TYPE List`, `FUNCTION Str_Trim$`),
the error says which module has it.

Status: all modules on this page are **Available**. The native modules
(`regex`, `hash`, `zip`, `http`, `ws`, `utf8`, `datetime`) call the Rust library
`crates/runtime/ext` (pure Rust, no OpenSSL), which is linked into every
native program; they are not available in the [web build](web.md). The BASIC modules work in native programs and in the web build.

The AI modules (`tensor`, `nn`, `ml`, `vision`, `onnx`, `llm`, `ai`,
`dfai`) and `dataframe` are not part of the compiler: they are the
[packages](packages.md) `mlkit` and `dataframe`, installed once with
`qbit install mlkit dataframe` and then imported the same way. Their sections
stay on this page. A program that imports one copies the package's library
(`qb_mlkit.dll`, `libqb_mlkit.so`, `libqb_mlkit.dylib`) next to the program it builds.

Complete programs that use every module (word counts, JSON, log scanning
with regex, CSV, a zip backup with checksums, a calendar, HTTP, neural
networks, computer vision and more) are
in [`examples/stdlib`](../../../examples/stdlib/README.md).

## Overview

| Module | What |
| --- | --- |
| [`core`](#core) | `LastError`: why the last library call failed (every module) |
| [`collections`](#collections) | `List`, `Dict` and `Set` of strings |
| [`strings`](#strings) | `Str_*` text helpers: contains, starts/ends with, replace, trim, pad, repeat |
| [`json`](#json) | RFC 8259 JSON: parse, read by path, build, stringify |
| [`url`](#url) | `Url` TYPE (parse, query, format), encode/decode, RFC 3986 resolution |
| [`path`](#path) | File paths: join, base name, folder, extension, exists |
| [`csv`](#csv) | One CSV row (RFC 4180) to and from a `List` |
| [`math`](#math) | `Math_Min`, `Math_Max`, `Math_Clamp`, `Math_Lerp`, `Math_Pi`, degrees/radians |
| [`sys`](#sys) | Platform, environment variables, home folder, command-line arguments |
| [`result`](#result) | `Result` TYPE: a value or an error from your own SUBs |
| [`regex`](#regex) | Regular expressions (native) |
| [`hash`](#hash) | MD5, SHA-1/256/512, CRC32, Base64, hex (native) |
| [`zip`](#zip) | Read, extract and create zip archives (native) |
| [`http`](#http) | HTTP/HTTPS client (native) |
| [`ws`](#ws) | WebSocket client, `ws://` and `wss://` (native) |
| [`utf8`](#utf8) | UTF-8 text by character, case, normalization, CP437 (native) |
| [`datetime`](#datetime) | Dates as milliseconds since 1970: ISO 8601, formatting, parsing, parts (native) |
| [`tensor`](#tensor) | N-dimensional arrays like NumPy, with autograd like PyTorch; training on the GPU (package `mlkit`) |
| [`nn`](#nn) | Neural networks: layers (also RNN, LSTM, GRU), losses, optimizers, training, safetensors weights (package `mlkit`) |
| [`ml`](#ml) | Classic machine learning like scikit-learn: models, splits, metrics (package `mlkit`) |
| [`vision`](#vision) | Images and computer vision like OpenCV and torchvision; YOLO object detection (package `mlkit`) |
| [`dataframe`](#dataframe) | Tables of named columns like pandas: CSV and Excel files, filter, group by, merge, charts as SVG and PNG, numbers as text (package `dataframe`) |
| [`onnx`](#onnx) | Run models exported from PyTorch, TensorFlow or scikit-learn as ONNX (package `mlkit`) |
| [`llm`](#llm) | Language models: tokenizers, GPT training, GPT-2 weights, text generation (package `mlkit`) |
| [`ai`](#ai) | `AI` TYPE: chat with a model on this computer or an online service (Anthropic, OpenAI, Gemini, Ollama, ...) in a few lines (package `mlkit`) |
| `dfai` | Data frames to and from tensors (package `mlkit`, imports `tensor` and `dataframe`) |
| `qbnex` | Every standard library module in one import (packages are imported by name) |

`ext` is the plumbing the native modules share, and `oop.class` /
`oop.interface` are the runtime used by [CLASS](language.md); programs do not
call them directly.

## core

Every module reports errors the same way: a call that fails returns 0 or an
empty string and sets `LastError` to the reason; a call of the same kind that
works sets it back to "". Calls that have nothing to report (`Path_Base`,
`Str_Trim`, `Utf8_Len`, `Hash_Crc32`, ...) leave it as it is, so look at it right
after the call you ask about. Every module imports `core`.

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

A new `List`, `Dict` or `Set` variable is ready to use (no init). Items are
strings: store numbers with `STR$` and read them with `VAL`. Indexes start at
0 and a negative index counts from the end (-1 = the last item). A copy
(`b = a`) is the same collection, as in Python, once the first item is in it
(a copy of a variable never used is a collection of its own). `Free` gives the memory back
early; otherwise it lasts until the program ends. Lists work as fields of
your own TYPEs, as array elements and as SUB parameters.

- **List**: `Add item$`, `Insert index, item$`, `Count`, `Get$(index)` (""
  outside the list), `Set index, item$`, `Pop$` (removes and returns the
  last item; `Pop$(0)` the first), `RemoveAt index`, `Remove item$` (the
  first equal item), `IndexOf(item$)` (-1 when missing), `Has(item$)`,
  `Join$(sep$)` (default `", "`), `Split text$, sep$` (replaces the items;
  default `","`; "" splits into characters), `Sort` (by bytes; `Sort -1`
  descending), `Reverse`, `Clear`, `Free`. A stack is `Add` + `Pop$`, a queue
  `Add` + `Pop$(0)`, a string builder `Add` + `Join$("")`. Adding, reading by
  index and removing at either end take the same time however long the list
  is; a list of short items that is searched often gets a hash index, as a `Dict` has.
- **Dict**: `Set key$, value$` (a new key goes at the end; keys keep their
  order), `Get$(key$, fallback$)`, `Has(key$)`, `Remove key$`, `Count`,
  `Key$(index)`, `Value$(index)`, `Clear`, `Free`.
- **Set**: `Add item$` (only when it is not there yet), `Has(item$)`,
  `Remove item$`, `Count`, `Join$(sep$)` (in the order added), `Clear`,
  `Free`.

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

`Str_Has` ("" is in every text), `Str_StartsWith`, `Str_EndsWith`,
`Str_Replace` (every match), `Str_Trim` (spaces, tabs and line breaks off
both ends), `Str_PadLeft` / `Str_PadRight` (default fill: a space),
`Str_Repeat`. Splitting and joining are `List.Split` and `List.Join`
([collections](#collections)); text by character is [utf8](#utf8).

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

A value is a handle (a LONG, 0 = none). Read with a path of member names
and 0-based indexes: `"user.tags.0"` or `"items[2].id"` (`""` is the value
itself). A member whose own name has a `.`, `[` or `]` is read by that name
(`"example.com"`) unless the steps lead somewhere too. A member with an empty
name is reached only with `Json_Key` and `Json_Count`.

- **Parse**: `Json_Parse(text$)` returns the root, or 0 with `LastError`
  and `Json_ErrorPos` (1-based byte). Strings are bytes: `\uXXXX` escapes
  (with surrogate pairs) become UTF-8. Numbers are strict, nesting is
  limited to 500 levels, and a parse that fails keeps nothing.
- **Read**: `Json_Get(v, path$)` (the handle), `Json_Str` (a string as its
  text, a number or `true`/`false` as JSON text, null or missing as ""),
  `Json_Num`, `Json_Bool`, `Json_Type` (`"object"`, `"array"`,
  `"string"`, `"number"`, `"boolean"`, `"null"`; "" when missing),
  `Json_Has`, `Json_Count`, `Json_Key(v, index[, path$])`.
- **Build**: `Json_Object`, `Json_Array`, `Json_Set` (an object or array
  value), `Json_SetStr`, `Json_SetNum`, `Json_SetBool`, `Json_SetNull`,
  `Json_Remove`, `Json_Push`, `Json_PushStr`, `Json_PushNum`,
  `Json_PushBool`. Objects keep member order; setting a key that is there
  replaces its value; adding a value that already belongs to an array or
  object adds a copy.
- **Write**: `Json_Stringify(v)`; `Json_Stringify(v, 2)` indents by 2.
  Parsed numbers are written back exactly as they were; NaN and infinities are
  written as `null`, and a byte that is not valid UTF-8 as `\ufffd`.
- **Memory**: up to 16,777,215 values exist at a time (about 200 bytes each). Keep
  handles in a `LONG` or a variable without a type: an `INTEGER` holds them only up to
  32767. `Json_Free v` gives back a value and everything in it (first removing it
  from its parent); `Json_FreeAll` gives back every value. When the pool is full,
  `Json_Parse`, `Json_Object` and `Json_Array` return 0 and `Json_Set...` and
  `Json_Push...` add nothing (a copy is made whole or not at all), with
  `LastError` "out of JSON value space". `LastError` also says when a member is
  set on what is not an object, or a value is pushed to what is not an array.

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

The fields of a `Url` are named as in JavaScript's `URL`: `href`,
`protocol` (`"https:"`), `username`, `password`, `hostname`, `port` (a LONG),
`pathname`, `search`, `hash`, `host`, `origin`; they are variable-length
strings, so a component of any length is kept whole. Methods: `Parse text$`,
`Query$(key$)` (decoded; `+` is a space), `SetQuery key$, value$` (replaces
the key or adds it at the end, and updates `search` and `href`), `Format$`.
A port that is not a number from 0 to 65535 is an error: `port` stays 0 and
`LastError` says why.

`Url_Encode` encodes everything except the RFC 3986 unreserved characters
(JavaScript `encodeURIComponent`), `Url_Decode` decodes `%XX`,
`Url_Resolve(base$, ref$)` resolves a reference (RFC 3986 section 5.2,
Python `urljoin`), and `Url_FromPath` / `Url_ToPath` convert between file
paths and `file:///` URLs (a relative path starts at the current folder, a byte
a URL path may not hold is written `%XX`, and `\\server\share` is `file://server/share`).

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

`/` and `\` are both accepted; results use the separator of the computer
(`Path_Sep`: `\` on Windows, `/` elsewhere). `Path_Join` takes 2 to 4
parts; as in Python's `os.path.join`, a part that starts at the root (`/x`) replaces
the parts before it (keeping a Windows drive), and on Windows so does a part with
another drive (`D:x`). Also `Path_Normalize` (the computer's separator, no doubled
separators) and `Path_Exists` (-1 for a file or a folder).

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

`Csv_Row(row[, sep$])` writes the items of a `List` as one line (a cell
with a separator, quote or line break is quoted), `Csv_Parse row, text$[,
sep$]` replaces the items with the fields of one line, and `Csv_Quote`
quotes one cell. As RFC 4180 says, only a quote at the start of a field opens a
quoted field; `sep$` may be more than one character, and an empty one is error 5.
Importing `csv` imports `collections`.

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

`Math_Lerp(a, b, t)` is `a + (b - a) * t`; `Math_Radians` and
`Math_Degrees` convert angles. Everything else is built into the language
(`ABS`, `SQR`, `INT`, ...).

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

`Sys_Platform` is `"windows"`, `"linux"` or `"macos"`. `Sys_Env(name$[,
fallback$])` reads an environment variable, `Sys_HasEnv` tells whether it is
set, `Sys_Home` is the user's home folder, `Sys_Is64Bit` is -1 in a 64-bit
program. `Sys_ArgCount` counts the arguments after the program name and
`Sys_Arg(index[, fallback$])` returns one (0 = the program).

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

A `Result` is returned from your own SUBs instead of raising `ERROR`. Read
its fields directly: `Failed` (-1 or 0), `Value`, `Message`, `Code`. The
methods set them: `Ok [value$]` (success; clears an earlier error),
`Fail message$[, code]` (default code 1) and `Context where$` (puts
`"where: "` in front of the message of an error).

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

Rust `regex` syntax: `\d \w \s`, classes, `(groups)`, `(?<name>...)`,
`(?i)` for case-insensitive matching; no backreferences or look-around.
Positions are 1-based bytes, like `INSTR`.

- `Regex_Test(pattern$, text$)`: -1 when the text has a match.
- `Regex_Find(pattern$, text$[, start])`: the first match at or after byte
  `start` ("" when none); then `Regex_Pos` is its position (0 = no match)
  and `Regex_Group(n)` its groups (0 = the whole match).
- `Regex_Replace(pattern$, text$, replacement$[, firstOnly])`: every match
  (only the first with -1); `$1`, `${name}` and `$$` in the replacement.
- `Regex_Split pattern$, text$, parts` and `Regex_FindAll pattern$, text$,
  found` fill a `List`.

A bad pattern gives 0 or "" and `LastError` says why.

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

Digests are lower-case hex of the bytes of a string. `Hash_Crc32` returns
the CRC32 as a number (as used by zip and PNG). `Base64_Encode(s$, -1)` uses
the URL-safe alphabet without padding; `Base64_Decode` reads either kind
and ignores line breaks (invalid text gives "" and `LastError`).
`Hex_Decode` ignores spaces.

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

Member names use `/` between folders. `Zip_Create` returns a handle (0 on
error); `Zip_Write` adds a member from a string, `Zip_AddFile z&, member$,
file$` from a file and `Zip_AddFolder` an empty folder; `Zip_Close` writes
the archive. `Zip_List` fills a `List` with the member names, `Zip_Read`
returns one member and `Zip_Extract` writes every member under a folder. A
name that is empty or leads out of the folder (`../x`), or that the archive has
already, is refused when writing, and `Zip_Extract` refuses the first two as
well. A damaged member is an error that names it, and no file of it is left.
Errors leave `LastError` set.

## http

```basic
'$IMPORT:'http'
page$ = Http_Get("https://example.com/", 5000)           ' 5 s timeout
IF Http_Status <> 200 THEN PRINT "failed:"; Http_Status; LastError ELSE PRINT LEN(page$); "bytes"
PRINT Http_Header("content-type")
reply$ = Http_Post("https://example.com/api", "{}")      ' sent as application/json
reply$ = Http_Request("PUT", "https://example.com/api", "data", "Authorization: Bearer x")
```

A call returns the body of the answer (binary-safe). `Http_Status` is the
status (200, 404, ...) or -1 when no answer came back (bad URL, refused,
DNS, TLS, timeout: see `LastError`). `Http_Header(name$)` returns one
header of the last answer (any letter case) and `Http_Headers` all of them.
`Http_Post(url$, body$[, contentType$[, timeoutMs]])` and
`Http_Request(method$, url$[, body$[, headers$[, timeoutMs]]])` (headers:
`"Name: value"` lines) complete the set. A timeout of 0 means 30 seconds for
the whole request. HTTPS uses rustls with the Mozilla root certificates.

Redirects are followed, as a browser does: after 303, and after 301 or 302 of a
`POST`, the new address is read with `GET`. On the way to another server the
headers that hold secrets (`Authorization`, `Cookie`, `X-Api-Key`,
`X-Goog-Api-Key` and other names that end in `api-key`, `auth-key`, `subscription-key`, `token`, `secret` or `auth`) and `Host` are left out. A request whose body or method
would have to go to another server (307 and 308, or 301 and 302 of `PUT`,
`PATCH` and `DELETE`) is not sent on: `Http_Status` is then that 3xx number and
`Http_Header("Location")` the address, for the program to decide.

## ws

```basic
'$IMPORT:'ws'
c& = Ws_Connect("wss://example.com/socket", "Authorization: Bearer x")
IF c& = 0 THEN PRINT "failed: "; LastError: END
Ws_Send c&, "hello"
DO WHILE Ws_Open(c&)
    IF Ws_Wait(c&, 100) THEN PRINT Ws_Receive(c&)    ' waits at most 0.1 s
    ' ... the rest of the loop: a game, a window, a server ...
LOOP
PRINT "closed"; Ws_CloseCode(c&); Ws_CloseReason(c&)
Ws_Close c&
```

A WebSocket client for `ws://` and `wss://` (RFC 6455; TLS as in `http`:
rustls with the Mozilla root certificates). `Ws_Connect(url$[, headers$[,
timeoutMs]])` opens a connection and returns its handle, or 0 with `LastError`
(the timeout is for the whole opening, 30 seconds when it is 0);
headers are `"Name: value"` lines, for a token or a cookie. The connection then
works in the background: it answers pings and joins fragmented messages by
itself, and nothing waits unless asked to, so it fits a game loop, a window loop
or a webnest server.

- **Send**: `Ws_Send c, text$` (a text message: the bytes of the string, UTF-8
  for Thai) and `Ws_SendBinary c, bytes$`. Neither waits: the message goes out
  in the background. When over 256 MB wait because the server reads too slowly, the
  message is not sent and `LastError` says so; try again later. When the program
  ends, what was sent still goes out, as long as the server takes some of it every
  3 seconds.
- **Receive**: `Ws_Receive(c)` returns the next message, or `""` at once when
  none has come; `Ws_Got` is -1 when it took one (an empty message too) and
  `Ws_Binary` when that one was binary. `Ws_Pending(c)` counts the messages
  waiting and `Ws_Wait(c, ms)` waits up to `ms` milliseconds for one (-1 when
  one is there; it is not taken).
- **State**: `Ws_Connected(c)` is -1 while the connection is up; `Ws_Open(c)`
  also while messages are still waiting after it ended, so `DO WHILE Ws_Open`
  reads everything. `Ws_CloseCode(c)` is how it ended (1000 normal, 1001 going
  away, 1006 broken, 4000 and up chosen by the server; 0 while open) and
  `Ws_CloseReason(c)` the reason the server gave, or what broke the
  connection.
- **Close**: `Ws_Close c[, code[, reason$]]` closes (1000 unless given) and
  frees the handle; call it for a connection the server closed too.

Messages up to 64 MB are taken; no compression extension and no automatic
reconnect (open a new connection when `Ws_Open` is 0). A server side is not part
of the module: the [webnest](https://github.com/thirawat27/webnest) package
serves WebSockets from a BASIC program.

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

BASIC strings are bytes; these functions treat them as UTF-8 text, by
character. Bytes that are not valid UTF-8 count as one character each and
are kept. `Utf8_Mid(s$, start[, count])` works like `MID$`;
`Utf8_Upper` / `Utf8_Lower` use the full Unicode case mapping;
`Utf8_Normalize(s$[, form$])` gives `"NFC"` (default), `"NFD"`, `"NFKC"` or
`"NFKD"`; `Utf8_Asc(s$[, index])` and `Utf8_Chr` work like `ASC` and
`CHR$` with code points. `Utf8_FromCp437` turns DOS text into UTF-8
(`Utf8_FromCp437(s$, -1)` also maps bytes 1-31 and 127 to the PC symbols)
and `Utf8_ToCp437` turns it back (`?` where CP437 has no glyph).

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

A point in time is a DOUBLE: milliseconds since 1970-01-01 00:00:00 UTC, like
JavaScript's `Date.now()`. Every function works in UTC; pass -1 as the last
argument (`isLocal`) for the computer's time zone, as in
`Date_Iso(t#, -1)` (`"2024-03-05T14:08:09.000+07:00"` in UTC+7).

- `Date_Now`, `Date_Make(y, month, day[, h, mi, s, ms[, isLocal]])`,
  `Date_Parse(text$[, pattern$[, isLocal]])` (ISO 8601 / RFC 3339 when the
  pattern is "").
- `Date_Iso`, `Date_Format(t#[, pattern$[, isLocal]])` (default
  `"%Y-%m-%d %H:%M:%S"`).
- Parts: `Date_Year`, `Date_Month` (1-12), `Date_Day`, `Date_Hour`,
  `Date_Minute`, `Date_Second`, `Date_Millisecond`, `Date_Weekday`
  (0 = Sunday), `Date_YearDay`, `Date_IsoWeek`.
- `Date_AddDays(t#, days)`, `Date_DiffDays(a#, b#)`, `Date_Offset(t#)`
  (seconds the local zone is ahead of UTC).
- Invalid input gives NaN (`Date_IsValid(t#)` = 0) and sets `LastError`. Parts a
  pattern leaves out of the clock time are 0.
- Years go from -9999 to 9999; in local time the last day or so of each end is out
  of range.

Format codes: `%Y` year, `%m` month 01-12, `%d` day, `%H` hour 00-23, `%I`
01-12, `%M` minute, `%S` second, `%3f` milliseconds, `%p` AM/PM, `%A`/`%a`
weekday name, `%B`/`%b` month name, `%j` day of the year, `%V` ISO week, `%z`
`+0700`, `%:z` `+07:00`, `%s` Unix seconds, `%F` = `%Y-%m-%d`, `%T` =
`%H:%M:%S`, `%%` a percent sign.

## tensor

Package `mlkit`: install it once with `qbit install mlkit`.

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

A tensor is an n-dimensional array of SINGLE values, like a NumPy array or
a PyTorch tensor. A program holds it as a LONG handle (`DEFLNG A-Z` or
`DIM t AS LONG`). Every function returns a new tensor and leaves its inputs
alone. Shapes are text: `"2, 3"`, `"(2, 3)"` and `"2x3"` are the same, and
`-1` in `Tensor_Reshape` means "the rest". Operations between two tensors
broadcast like NumPy. Axes count from 0, and negative axes count from the end.

- Make: `Tensor_From("[[1, 2], [3, 4]]")` (also `"1 2; 3 4"`),
  `Tensor_Zeros`, `Tensor_Ones`, `Tensor_Full(shape$, v)`, `Tensor_Rand`
  (0 .. 1), `Tensor_Randn` (normal), `Tensor_Randint(lo, hi, shape$)`,
  `Tensor_Arange(start, finish[, step])`, `Tensor_Linspace`, `Tensor_Eye`,
  `Tensor_Randperm`, and `Tensor_Seed` for repeatable random numbers.
  `Tensor_FromSingles(arr()[, shape$])` / `Tensor_FromDoubles` read a BASIC
  array, and `Tensor_ToSingles t, arr()` / `Tensor_ToDoubles` write one
  (REDIMmed from 0).
- Read: `Tensor_Shape$`, `Tensor_Dim(t, axis)`, `Tensor_NDim`,
  `Tensor_Size`, `Tensor_Get#(t, "i, j")`, `Tensor_Set`, `Tensor_At#(t, i)`
  (flat index), `Tensor_Item#` (one value), `Tensor_Str$`, `Tensor_Print`.
- Arithmetic: `Tensor_Add`, `Sub`, `Mul`, `Div`, `Pow`, `Maximum`,
  `Minimum`, `MatMul` (NumPy rules, batched), `Tensor_Compare(a, op$, b)`
  (1 or 0), and the scalar forms `Tensor_AddS`, `SubS`, `MulS`, `DivS`,
  `PowS`, `CompareS`, `RSubS`, `RDivS`.
- Functions: `Tensor_Neg`, `Exp`, `Log`, `Sqrt`, `Abs`, `Sin`, `Cos`,
  `Tanh`, `Sigmoid`, `Relu`, `LeakyRelu`, `Gelu`, `Silu`, `Softplus`,
  `Clip(t, lo, hi)`, `Softmax(t[, axis])`, `LogSoftmax`, `Where(cond, a, b)`,
  `OneHot(t, classes)`.
- Reductions over all values or one axis (`[, axis[, keepdim]]`):
  `Tensor_Sum`, `Mean`, `Max`, `Min`, `Var`, `Std`, `Prod`, `ArgMax`,
  `ArgMin`, `CumSum`, plus `Tensor_Total#` and `Tensor_Average#` as numbers.
- Shape: `Tensor_Reshape`, `Permute(t, "2, 0, 1")`, `Transpose`, `Flatten`,
  `Squeeze`, `Unsqueeze`, `Slice(t, axis, first, last[, step])` (like
  `t[first:last:step]`), `Row(t, i)`, `Column(t, j)`, `Take(t, axis, i)`,
  `Select(t, axis, indexTensor)`, `Concat(Tensor_List$(a, b, ...)[, axis])`,
  `Stack`.
- Autograd: `Tensor_RequiresGrad t`, then any calculation, then
  `Tensor_Backward loss`. After that, `Tensor_Grad(t)` gives d loss / d t.
  `Tensor_ZeroGrad`, `Tensor_Detach` and `Tensor_GradMode(0)` (no graph, for
  prediction) complete it. `Tensor_Loss(pred, target, kind$)` gives `"mse"`,
  `"l1"`, `"cross_entropy"` (scores against class numbers) or `"bce"`.
- Files: `Tensor_Save t, file$` and `Tensor_Load(file$)` choose the format
  from the extension. `.npy` is NumPy, `.safetensors` is PyTorch and Hugging
  Face (`Tensor_Load(f$, 0, name$)` picks one tensor; `Tensor_FileNames$`
  lists them), and `.csv` is a table (`Tensor_Load(f$, -1)` skips a header
  row; `Tensor_CsvHeader$` reads it). MNIST `idx` files and images
  (`.png`, `.jpg`, `.bmp`, `.ppm`, `.pgm`) load too.

Tensors live until `Tensor_Free t` or the end of the program. In a loop,
`m = Tensor_Mark` ... `Tensor_Release m` frees everything made since the
mark, except what `Tensor_Keep` kept. `Tensor_Count` tells how many are alive.

A call that fails stops the program with "Tensor error: ..." (a wrong shape,
for example). After `Tensor_Strict 0` it returns 0 instead and sets
`LastError`.

**GPU.** Training runs on the graphics card the way PyTorch does with CUDA,
on NVIDIA, AMD and Intel cards alike. It goes through wgpu (Vulkan first,
then DirectX 12 or Metal), so there is no CUDA or other toolkit to install.
With no usable GPU, everything runs on the CPU and gives the same results.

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

- `Tensor_Device "auto"` (the default) keeps tensors on the CPU and sends
  only large matrix products to the GPU, including those inside `Linear`
  and `Conv2d` layers. `Tensor_Device "gpu"` makes new tensors and models
  on the GPU, so a whole training step runs there: element-wise work,
  matrix products, convolutions, pooling, softmax, losses, embeddings,
  dropout, layer and batch norm, and every optimizer. `"cpu"` uses only
  the CPU (all cores). Without a GPU, `"gpu"` acts like `"auto"`.
- `Tensor_To(t, device$)` gives a copy of a tensor on `"gpu"` or `"cpu"`
  and `Tensor_DeviceOf$(t)` tells where it is, like PyTorch's
  `t.to(device)` and `t.device`. `NN_To model, device$` moves a model's
  weights and its optimizers' state (`model.to(device)`), and
  `NN_DeviceOf$(model)` tells where they are. `NN_Fit#`, `NN_Predict` and
  the `llm` training calls move each batch to the model's device.
- `Tensor_HasGPU` (-1 when a GPU can run tensor work) and
  `Tensor_DeviceName$` tell what was found. `Tensor_GPUMemory&&` is the
  number of bytes tensors hold on the GPU now. Freed tensors
  (`Tensor_Free`, `Tensor_Release`) keep their GPU memory for reuse, and
  `Tensor_GPUEmptyCache` gives it back to the driver.
- GPU work runs in the background: a call returns before the card has
  finished, and reading a value (`Tensor_Item#`, `Tensor_Get#`,
  `Tensor_Print`, a loss, saving) waits for it. To time GPU work with
  `TIMER`, read a value before you take the end time.
- Environment variables: `QBNEX_ML_GPU=0` turns the GPU off.
  `QBNEX_ML_GPU_CACHE` is the folder where compiled GPU programs are kept
  between runs, so later runs start sooner (Vulkan only; `0` turns it off).
  By default it is `%LOCALAPPDATA%\QBNex\gpu-cache` on Windows,
  `~/Library/Caches/QBNex/gpu-cache` on macOS and
  `~/.cache/qbnex/gpu-cache` (or under `$XDG_CACHE_HOME`) on Linux.
  `QBNEX_ML_GPU_PROFILE=1` times every GPU dispatch on its own for the
  benchmark programs in `ml/examples` of the [mlkit](https://github.com/thirawat27/mlkit) repository; it slows every run,
  so leave it unset otherwise. `QBNEX_ML_GEMM=bm,bn,bk,tm,tn,splits` fixes
  the tile of every GPU matrix product, for tuning only.

**Speed.** Training on the CPU uses every core and runs at about the speed
of PyTorch on the CPU, or faster. On one test laptop (RTX 4050 Laptop GPU),
GPT-2 small made 66 tokens a second on the CPU and 183 on the GPU (greedy),
and YOLOv8n took 38.5 ms per 640x640 image on the CPU and 10.9 ms on the
GPU. Other machines give other numbers.

## nn

Package `mlkit`: install it once with `qbit install mlkit`.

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

A model is a stack of layers, like `torch.nn.Sequential` or a Keras
`Sequential`. It works on batches: (samples, features) for `Linear` and
(samples, channels, height, width) for images.

- Layers: `NN_Linear model, in, out`,
  `NN_Conv2d model, inCh, outCh, kernel[, stride[, padding]]`,
  `NN_MaxPool` / `NN_AvgPool model[, size]`, `NN_GlobalAvgPool`,
  `NN_Flatten`, `NN_Dropout model, p`, `NN_BatchNorm model, features`
  (channels after a conv), `NN_LayerNorm`, `NN_Embedding model, count, dims`,
  and the activations `NN_ReLU`, `NN_LeakyReLU`, `NN_ELU`, `NN_GELU`,
  `NN_SiLU`, `NN_Sigmoid`, `NN_Tanh`, `NN_Softmax`. `NN_Layer model, spec$`
  adds one from text (`"linear 2 16"`, `"conv2d 1 8 3 1 1"`, `"relu"`).
- Recurrent layers, PyTorch's `nn.RNN`, `nn.LSTM` and `nn.GRU` with
  `batch_first=True`:
  `NN_RNN model, inputSize, hiddenSize[, layers[, nonlinearity$[, bidirectional[, dropRate[, lastOnly]]]]]`,
  `NN_LSTM model, inputSize, hiddenSize[, layers[, bidirectional[, dropRate[, lastOnly]]]]`
  and `NN_GRU` (the same arguments as `NN_LSTM`). The input is
  (samples, steps, inputSize) and the output is the whole sequence
  (samples, steps, hiddenSize), twice as wide when `bidirectional` is not 0
  (forward first). `layers` stacks 1 to 16 layers, `dropRate` drops values
  between stacked layers while training, and `nonlinearity$` is `"tanh"`
  (the default) or `"relu"`. With `lastOnly` not 0 the layer gives only
  the final hidden state (samples, hiddenSize x directions), like PyTorch's
  `h_n`, so `NN_Embedding`, `NN_LSTM` and `NN_Linear` make a text
  classifier. `NN_LastStep model` keeps the last step of a sequence
  (`x[:, -1]`). The gates and weight names are PyTorch's (`0.weight_ih_l0`,
  `0.weight_hh_l0`, `0.bias_ih_l0`, `0.bias_hh_l0`, then `_reverse`,
  `_l1`, ...), so weights move both ways through safetensors. As text:
  `"lstm 64 128 layers=2 bidirectional=1 dropout=0.1 last=1"`,
  `"rnn 8 16 relu=1"`, `"gru 8 16 bias=0"`, `"laststep"`.
- Training: `opt = NN_Optimizer(model, kind$[, lr[, weightDecay]])` with
  kind `"sgd"`, `"momentum"`, `"nesterov"`, `"adam"`, `"adamw"` or
  `"rmsprop"`. Then use
  `NN_Fit#(model, opt, x, y, loss$, epochs[, batch[, verbose]])` (shuffled
  mini-batches, prints each epoch unless verbose is 0, returns the last
  loss) or `NN_TrainEpoch#` for one epoch. `NN_SetLR`, `NN_LR#` and
  `NN_ClipGrad#` (gradient norm) adjust training.
- Using a model: `NN_Forward(model, x)` (with gradients), `NN_Predict`
  (in batches, no gradients), `NN_Classify` (class numbers),
  `NN_Evaluate#(model, x, y)` (accuracy), `NN_Accuracy#(pred, y)`,
  `NN_Train model, 0` (evaluation mode: no dropout, BatchNorm uses its
  running statistics), `NN_Summary$`, `NN_ParamCount`,
  `NN_Weight(model, "0.weight")`, `NN_To` and `NN_DeviceOf$` (see GPU
  under [tensor](#tensor)).
- Your own loop: `NN_OptimizerFor(Tensor_List$(w, b), kind$, lr)` trains
  any tensors. Each step is `NN_ZeroGrad opt`, the loss,
  `Tensor_Backward loss`, then `NN_Step opt`.
- Weights: `NN_Save model, "m.safetensors"` and `NN_Load`. The names and
  layouts are PyTorch's (`"0.weight"` is (out, in), and conv weights are
  (out, in, kh, kw)). The `state_dict` of a PyTorch `nn.Sequential` with
  the same layers, saved with `safetensors.torch.save_file`, loads directly.
  `safetensors.torch.load_file` reads our files.

## ml

Package `mlkit`: install it once with `qbit install mlkit`.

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

Models in the style of scikit-learn. X is (samples, features), and y holds
class numbers 0, 1, 2, ... for classifiers or values for regressors. A
fitted model is a handle.

- Models: `ML_LinearRegression`, `ML_Ridge(x, y[, alpha])`,
  `ML_Logistic(x, y[, lr[, epochs[, l2]]])` (two or more classes),
  `ML_KNN(x, y[, k[, classify]])`, `ML_NaiveBayes` (Gaussian),
  `ML_DecisionTree(x, y[, maxDepth[, minSplit[, classify]]])`,
  `ML_RandomForest(x, y[, trees[, maxDepth[, features[, classify]]]])`,
  `ML_KMeans(x, k)`, `ML_PCA(x, components)`, `ML_StandardScaler`,
  `ML_MinMaxScaler`. With `classify` 0, KNN and the trees do regression.
- Use: `ML_Predict`, `ML_PredictProba`, `ML_Transform` (scalers, PCA,
  distances to k-means centroids), `ML_InverseTransform`,
  `ML_Score#(model, x, y)` (accuracy or R²), `ML_Param(model, name$)`
  (`"coef"`, `"intercept"`, `"centroids"`, `"components"`,
  `"explained_variance_ratio"`, `"feature_importances"`, ...; `ML_Info$`
  lists them), `ML_Free`.
- Data and scores: `ML_Split x, y, testFraction, xTrain, xTest, yTrain, yTest`,
  `ML_Metric#(name$, yTrue, yPred)` with `"accuracy"`, `"precision"`,
  `"recall"`, `"f1"` (macro; add `"_micro"` or `"_weighted"`), `"mse"`,
  `"rmse"`, `"mae"`, `"r2"`, `"log_loss"`, `"roc_auc"`, plus
  `ML_Confusion(yTrue, yPred)` and
  `ML_CrossVal#(kind$, x, y[, folds, settings...])` (k-fold mean;
  `ML_CrossValScores$` gives each fold).

## vision

Package `mlkit`: install it once with `qbit install mlkit`.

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

An image is a tensor (height, width, channels) with values 0 .. 1: 1
channel is gray, 3 is RGB and 4 is RGBA. A gray image may also be
(height, width). Colors are text `"r, g, b"`.

<!-- docs-test: skip opens a window -->
```basic
'$IMPORT:'vision'
SCREEN _NEWIMAGE(800, 400, 32)
img = Vision_Load("photo.jpg")
Vision_Show Vision_Resize(img, 300, 400), 0, 0
Vision_Show Vision_Canny(Vision_Gray(img)), 400, 0
shot = Vision_FromImage(_DEST)        ' the screen back as a tensor
```

- Files and screen: `Vision_Load` (PNG, JPEG, BMP, PPM, PGM),
  `Vision_Save` (`.png`, `.bmp`, `.ppm`, `.pgm`),
  `Vision_Show img[, x, y]` (onto the current 32-bit screen or image), and
  `Vision_FromImage(handle[, keepAlpha])` (from `_LOADIMAGE`, `_NEWIMAGE`
  or the screen).
- Color: `Vision_Gray`, `Vision_RGB`, `Vision_HSV`, `Vision_FromHSV`,
  `Vision_Brightness`, `Vision_Contrast`, `Vision_Invert`,
  `Vision_Normalize(img, means$, stds$)`, `Vision_Equalize`,
  `Vision_Histogram`.
- Geometry: `Vision_Resize(img, h, w[, "nearest"])`, `Vision_Crop`,
  `Vision_CenterCrop`, `Vision_Pad`, `Vision_FlipH`, `Vision_FlipV`,
  `Vision_Rotate90`, `Vision_Rotate(img, degrees)`.
- Filters: `Vision_Blur(img, sigma)` (Gaussian), `Vision_BoxBlur`,
  `Vision_Median`, `Vision_Sharpen`, `Vision_Filter(img, kernel)`,
  `Vision_Sobel`, `Vision_SobelXY img, gx, gy`, `Vision_Laplacian`,
  `Vision_Canny(img[, low, high])`.
- Shapes: `Vision_Threshold`, `Vision_Otsu` / `Vision_OtsuLevel#`,
  `Vision_AdaptiveThreshold`, `Vision_Erode`, `Vision_Dilate`,
  `Vision_Opening`, `Vision_Closing`,
  `Vision_Components(mask, count)` (labels 1 .. count), `Vision_Integral`,
  `Vision_DrawRect`, `Vision_DrawLine`.
- For networks: `Vision_CHW` / `Vision_HWC` turn an image to and from
  (channels, height, width), and `Vision_Batch(Tensor_List$(a, b, ...))`
  makes (N, C, H, W). Augmentation: `Vision_RandomFlip`,
  `Vision_RandomCrop`, `Vision_RandomRotate`, `Vision_ColorJitter`.
- Datasets: `Vision_LoadFolder(dir$, h, w, labels)` reads one subfolder of
  images per class (`Vision_ClassName$(i)` names them).
  `Vision_LoadMNIST(imagesFile$, labelsFile$, labels)` gives
  (N, 1, 28, 28) and `Vision_LoadCIFAR10(file$, labels)` gives
  (N, 32, 32, 3).

**Object detection.** A YOLO model (YOLOv5, v8 or v11) exported to ONNX
runs with [onnx](#onnx), and `vision` does the steps around it with the
same results as ultralytics and torchvision. Export one with ultralytics:
`yolo export model=yolov8n.pt format=onnx`.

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

Boxes are rows x1, y1, x2, y2 in pixels, and a detection row is x1, y1,
x2, y2, score, class. Indices and classes count from 0.

- `Vision_Letterbox(img, size[, rgb$[, frameWidth]])` resizes to
  `size` x `size` (or `size` high and `frameWidth` wide) without changing
  the aspect ratio and fills the rest (`""` is the gray 114/255 of
  ultralytics). `Vision_LetterboxInfo$` gives
  `"scale,left,top,srcH,srcW,dstH,dstW"` of the last letterbox.
- `Vision_DecodeYOLO(raw, conf, iou[, maxDet[, layout$]])` turns the
  model's output into detections (M, 6), best first: scores above `conf`,
  then non-maximum suppression per class at `iou`. `maxDet` 0 means 300.
  `layout$` is `"auto"` (the default: (1, 4 + classes, N) is v8 or v11,
  (1, N, 5 + classes) is v5 with its objectness score), `"v8"`,
  `"v8rows"` for (1, N, 4 + classes), or `"v5"`. The boxes are in pixels
  of the letterboxed picture; `Vision_ScaleBoxes(boxes[, info$])` maps
  them back to the original image and clips them (`""` uses the last
  letterbox).
- `Vision_BoxConvert(boxes, from$, to$)` between `"xyxy"` (corners),
  `"xywh"` (top-left corner and size) and `"cxcywh"` (center and size),
  like `torchvision.ops.box_convert`; extra columns are kept. Shortcuts:
  `Vision_XYWHToXYXY`, `Vision_XYXYToXYWH`, `Vision_CenterToCorners`,
  `Vision_CornersToCenter`.
- `Vision_IoU(a, b)` is the (N, M) matrix of intersection over union.
  `Vision_NMS(boxes, scores, iou[, scoreThreshold[, maxDetections]])` gives
  the indices of the boxes kept, best score first, like
  `torchvision.ops.nms`; `Vision_BatchedNMS(boxes, scores, classes, iou[, ...])`
  does it within each class.
- Drawing: `Vision_DrawBoxes(img, det[, labels$[, thickness]])` draws a
  box in a color per class with a strip holding the class name and the
  score (`labels$` has one name per line; empty shows the class number).
  `Vision_DrawText(img, x, y, message$[, rgb$[, scale]])` writes text in a
  built-in 5x7 font. `Vision_CocoNames$` lists the 80 COCO classes in YOLO
  order, and `Vision_CocoName$(i)` is one of them (0 is `"person"`).

## dataframe

Package `dataframe`: install it once with `qbit install dataframe`.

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

A data frame is a table of named columns, like a pandas `DataFrame`: load a
CSV file, clean and explore it, and turn the numbers into tensors for `ml`
and `nn` (with the `dfai` module of the `mlkit` package). A column holds
numbers (missing values are NaN) or text (missing values are empty). A frame is a LONG handle. Every function returns a new
frame and leaves its input alone; only `DF_Set` and `DF_SetText` change a
cell in place. A filtered or sorted frame keeps its row numbers, as pandas
does (`DF_ResetIndex` starts again at 0). A column of whole numbers prints
without decimals unless it holds a missing value.

Lists of columns are text: `"age, salary"` (a name with a comma or spaces
goes between backticks). Filter and compute expressions know numbers, texts
in quotes, column names, `+ - * / % ^`, `abs sqrt log log10 exp round floor
ceil min max`, `= <> != < <= > >=`, `and or not`, parentheses, `isna(col)`,
`notna(col)` and `col in ('a', 'b')`. A comparison with a missing value is
false (`<>` is true).

- Files and text: `DF_ReadCSV(file$[, delimiter$[, header]])` (RFC 4180;
  `";"`, `"tab"` or any character; an empty field, `NA`, `NaN`, `null`,
  `N/A` and `None` are missing), `DF_ParseCSV(text$[, ...])`,
  `DF_SaveCSV df, file$[, delimiter$]`, `DF_ToCSV$`.
- Look: `DF_Print df[, maxRows]` and `DF_Str$` (more than `maxRows`, 10 by
  default, show the first and last rows; 0 shows all), `DF_Rows`, `DF_Cols`,
  `DF_Shape$`, `DF_Names$`, `DF_Name$(df, i)`, `DF_Type$(df, col$)`,
  `DF_Head(df[, n])`, `DF_Tail`, `DF_Unique$(df, col$)` (one per line),
  `DF_ValueCounts`, `DF_Describe` (count, mean, std, min, quartiles, max, as
  pandas computes them).
- Columns and rows: `DF_Select(df, cols$)`, `DF_Drop`,
  `DF_Rename(df, old$, new$)`, `DF_Filter(df, condition$)`,
  `DF_WhereValues(df, mask$)`, `DF_Sort(df, "dept, age desc"[, descending])`
  (missing values last, ties keep their order), `DF_DropDuplicates`.
- Statistics: `DF_GroupBy(df, keys$, aggs$)` with `"col:func"` items (`sum
  mean count size min max std median first nunique`; columns named
  `col_func`, or `"salary:mean as avg_pay"`).
- Missing values and types: `DF_FillNA(df, how$[, cols$])` (`"mean"`,
  `"median"`, `"mode"` or a value), `DF_DropNA(df[, cols$])`,
  `DF_AsType(df, col$, "number" | "text" | "coerce")`.
- New columns and numbers as text: `DF_Compute(df, newCol$, expr$)`,
  `DF_SetColumnValues(df, col$, values$)`, `DF_ColumnValues$(df, col$)`,
  `DF_Values$(df[, cols$])`, `DF_FromValues(values$[, names$])` (the shape on
  the first line, `"20, 3"`, then one row per line, values split by commas,
  `NaN` for a missing value),
  `DF_GetDummies(df[, cols$[, dropFirst]])` (one-hot `col_value`),
  `DF_LabelEncode(df, col$)` (class names from `DF_Classes$`).
- Combine: `DF_Merge(a, b, on$[, how$])` (`"inner"`, `"left"`, `"outer"`;
  missing keys never match), `DF_Concat(a, b)`.
- Cells: `DF_Get#(df, row, col$)`, `DF_GetText$`, `DF_IsNA`,
  `DF_Set df, row, col$, value`, `DF_SetText` (rows count from 0).
- Excel files (version 0.2.0): `DF_SaveXLSX df, file$[, sheet$[, widths$]]` (a bold
  header row, numbers as numbers, text in UTF-8 shared strings, column widths in
  characters, `"12, 30"`, or fitted to the text when `""`), `DF_AddSheet df, sheet$[,
  widths$]` and `DF_SaveSheets file$` (several sheets in one file),
  `DF_XLSXSheets$(file$)` (one name per line), `DF_ReadXLSX(file$[, sheet$[,
  header]])` (the first sheet or the one named; shared and inline strings, numbers,
  `TRUE`/`FALSE` as text, empty and error cells missing, dates as numbers).
- Charts (version 0.2.0), saved as SVG or PNG: `DF_Plot df, kind$, xCol$, yCols$,
  file$[, title$]` in one call, or `c = DF_Chart(kind$[, title$])` with `kind$` one of
  `"line"`, `"bar"`, `"stacked"`, `"scatter"`, `"pie"`, `"hist"`; data from
  `DF_ChartFrame c, df, xCol$, yCols$` (a text x column names the categories, a number
  column places the points), `DF_ChartSeries c, name$, values()` or
  `DF_ChartXY c, name$, xs(), ys()` (arrays of DOUBLE); then `DF_ChartTitle`,
  `DF_ChartLabels c, xLabel$, yLabel$`, `DF_ChartCategories c, names$` (one per
  line), `DF_ChartColors c, "#4e79a7, red"`, `DF_ChartLegend c, show`,
  `DF_ChartBins c, n` (10), `DF_ChartSize c, w, h` (640 x 400), `DF_ChartSave c,
  file$` (`.svg` or `.png`), `DF_ChartSVG$(c)`, `DF_ChartFree c`. Axes get round
  ticks (1, 2 or 5 times a power of ten). SVG text is UTF-8 `<text>`, so Thai shows;
  PNG text uses the built-in 8 x 16 font (code page 437 letters, `?` for others).
- `DF_Copy`, `DF_ResetIndex(df[, keep])`, `DF_Free`. Errors stop the program;
  `DF_Strict 0` makes failed calls return 0 and set `LastError` instead.
- Tensors (module `dfai` of the `mlkit` package, which imports `tensor` and
  `dataframe`): `DF_ToTensor(df[, cols$])`, `DF_FromTensor(t[, names$])`,
  `DF_Column(df, col$)`, `DF_SetColumn(df, col$, tensor)`,
  `DF_Where(df, maskTensor)`. The numbers travel as text, so every value is
  kept.

## onnx

Package `mlkit`: install it once with `qbit install mlkit`.

Train in Python, run in BASIC. Export the model from PyTorch:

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

ONNX is the file format PyTorch (`torch.onnx.export`), TensorFlow
(`tf2onnx`), scikit-learn (`skl2onnx`) and most other frameworks export
trained models to. `'$IMPORT:'onnx'` runs them (inference only); inputs and
outputs are tensors. Large matrix products and convolutions run on the GPU
when one is available. After `Tensor_Device "gpu"` the inputs go to the
GPU, and the operators with GPU kernels keep their results there until the
outputs are read.

- `model = Onnx_Load(fileName$)` (weights stored in separate files are read
  from the same folder; a model with an operator the library does not run
  fails here and the message names it), `Onnx_Free model`.
- One input, one output: `y = Onnx_Run(model, x)`.
- Several: `Onnx_SetInput model, inputName$, t` for each input (`""` is the
  first), `Onnx_RunAll model`, then `Onnx_Output(model, outputName$)` or
  `Onnx_OutputAt(model, index)`.
- Looking inside: `Onnx_Info$(model)` (inputs, outputs, opset, producer,
  operators), `Onnx_InputCount` / `Onnx_OutputCount`, `Onnx_InputName$` /
  `Onnx_OutputName$(model, index)`, `Onnx_InputShape$` /
  `Onnx_OutputShape$` (a name such as `batch` is chosen when the model runs).
- Values are `SINGLE`; integer inputs and outputs (token ids, class numbers,
  8-bit quantized data) are whole numbers, exact up to 16,777,216. float16,
  bfloat16 and double weights are read as `SINGLE`.
- Operators: 156 of opsets 7 to 21, plus 8 of onnxruntime's `com.microsoft`
  domain (`Attention`, `BiasGelu`, `FastGelu`, `FusedMatMul`, `Gelu`,
  `QuickGelu`, `SkipLayerNormalization`, `SkipSimplifiedLayerNormalization`).
  That covers exported MLPs, CNNs (ResNet and MobileNet style, depthwise and
  grouped convolutions, 1-D and 3-D convolutions and pooling), YOLO
  detectors, Transformer encoders (also after the onnxruntime optimizer
  fused them), models with `torch.jit.script` loops and branches (`If`,
  `Loop`, `Scan`), and quantized models (QDQ and QOperator form, int8 and
  uint8, per-tensor, per-channel and blocked scales). `Onnx_Load` names any
  operator a model uses that is not among them.
- Random operators draw from the library's generator (`Tensor_Seed` makes
  them repeat) unless the node has its own `seed`.
- Not supported: int4, float8 and string tensors, `Scan` of opset 8,
  `Attention` with a past key/value cache, sequence and optional types
  (`SequenceConstruct`, `Optional`, ...) and other `com.microsoft`
  operators. `GridSample` and `RoiAlign` take 2-D images, and quantized
  integer sums are exact while they stay below 16,777,216.

## llm

Package `mlkit`: install it once with `qbit install mlkit`.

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

Language models, like Hugging Face `transformers` and nanoGPT: tokenizers,
GPT models built from Transformer blocks, training on a text, GPT-2, Llama,
Mistral, Qwen, Gemma and Phi-3 weights and text generation. A model is an `nn` model, so `NN_Optimizer`,
`NN_Save`, `NN_Load`, `NN_Forward` and `NN_Summary$` work on it. Token
numbers are tensors.

- Tokenizers: `LLM_CharTokenizer(txt$)` (one token per character),
  `LLM_TrainBPE(txt$, vocabSize[, minCount])` (GPT-2's byte-level BPE
  learned from a text), `LLM_LoadTokenizer(folder$)` (`vocab.json` +
  `merges.txt`, a Hugging Face `tokenizer.json`, or a `.gguf` file; a GPT-2
  tokenizer gives the same numbers as Python), `LLM_SaveTokenizer tok, folder$`,
  `LLM_Encode(tok, txt$)`, `LLM_Decode$(tok, ids)`, `LLM_VocabSize`,
  `LLM_TokenText$(tok, id)`, `LLM_TokenId(tok, piece$)` (-1 when it is not
  one token), `LLM_FreeTokenizer`. `LLM_ReadFile$(file$)` reads a text file.
- A new GPT: `LLM_GPT(vocab, context, layers, heads, dims[, dropout])`
  (token and position embeddings, Transformer blocks with causal
  multi-head attention, tied output weights); it takes token numbers
  (N, T) and gives scores (N, T, vocab). `LLM_Context(model)` is the
  longest T. Your own stack: `LLM_Positions`, `LLM_Attention`, `LLM_Block`,
  `LLM_TiedHead` with `NN_Embedding` and `NN_LayerNorm`.
- Training: `LLM_TrainText#(model, opt, ids[, iters[, batch[, context[, clip]]]])`
  runs `iters` steps on random windows of `ids` and returns the mean loss;
  `LLM_EvalText#` measures without training; `LLM_Batch ids, batch,
  context, x, y` gives windows for a loop of your own.
- Generation: `LLM_Generate$(model, tok, prompt$, maxTokens[, temperature[, topK[, topP[, repeatPenalty]]]])`
  returns the text after the prompt (temperature 0 takes the most likely
  token; it stops at the model's end-of-text token and repeats with
  `Tensor_Seed`; `tok` 0 uses the model's own tokenizer).
  Earlier tokens' keys and values are kept, so each new token costs one
  step. `LLM_GenerateIds` works on token tensors, `LLM_Logits(model, ids)`
  gives the scores.
- Loading: `LLM_Load(path$[, options$])` reads a Hugging Face folder
  (`config.json` + `model.safetensors`) or a `.gguf` file and attaches the
  tokenizer that comes with it, so functions that take `tok` accept `0`
  (`LLM_Tokenizer(model)` gives it; `LLM_SetTokenizer model, tok` attaches
  one to a model you made). Options are words: `q8_0` quantizes a folder's
  weights while loading, `cpu` or `gpu` chooses the device, and last
  `mmproj=file` adds the picture part of a GGUF model kept in its own file. A model that
  looks too big for the free memory still loads, with the warning in
  `LastError`. `LLM_SaveGPT2 model, folder$` writes a GPT that
  `GPT2LMHeadModel.from_pretrained` reads. The results match PyTorch's
  `transformers`.
- `LLM_Info$(model)` describes a model in one line (family, layers, heads,
  width, tokens, context, weight type, size, device, and `chat template` or
  `fallback chat format`). `LLM_ChatPrompt$(model, system$, text$)` shows the
  prompt the model's chat template makes of a system text and one message; a
  model without a template uses `system`, a blank line, `User: text` and
  `Assistant:`. To chat with a model, use `DIM bot AS AI` and
  `bot.UseModel m` (see the ai section).

Models it loads:

| Family | `model_type` / GGUF architecture | Examples |
| --- | --- | --- |
| GPT-2 | `gpt2` | gpt2, distilgpt2, gpt2-medium |
| Llama | `llama` | Llama 2, Llama 3.x, TinyLlama, SmolLM |
| LLaVA | `llava` | LLaVA 1.5 (7B, 13B): a Llama that sees pictures (`bot.Image`); a GGUF keeps the picture part in its own `mmproj` file loaded with `mmproj=file` |
| Mistral | `mistral` | Mistral 7B |
| Mixtral | `mixtral` (GGUF: `llama` with experts) | Mixtral 8x7B |
| Qwen | `qwen2`, `qwen3` | Qwen2.5, Qwen3 |
| Qwen2-VL | `qwen2_vl` | Qwen2-VL (2B, 7B): sees pictures of any shape (`bot.Image`); a GGUF keeps the picture part in its own `mmproj` file loaded with `mmproj=file` |
| Qwen2.5-VL | `qwen2_5_vl` | Qwen2.5-VL (3B, 7B, 32B, 72B): sees pictures of any shape like Qwen2-VL, its picture part faster on big pictures (attention within small windows in most blocks); a GGUF (`qwen2vl`) keeps the picture part in its own `mmproj` file loaded with `mmproj=file` |
| Gemma | `gemma`, `gemma2`, `gemma3`, `gemma3_text` | Gemma 2B and 7B, Gemma 2, Gemma 3; Gemma 3 4B and larger also see pictures (`bot.Image`): a folder holds that part itself, a GGUF keeps it in its own `mmproj` file loaded with `mmproj=file` |
| Phi-3 | `phi3` | Phi-3, Phi-3.5 mini |
| DeepSeek | `deepseek_v2`, `deepseek_v3` (GGUF: `deepseek2`) | DeepSeek-V2-Lite, DeepSeek-V3 |
| Falcon | `falcon` | Falcon 7B, 40B and 180B, falcon-rw (ALiBi positions) |
| Mamba | `mamba`, `falcon_mamba`, `mamba2` (GGUF: `mamba`, `mamba2`) | Mamba 1 and 2, FalconMamba; they cannot be trained yet |
| RWKV | `rwkv` | RWKV-4 (Hugging Face folders only; llama.cpp has no RWKV-4); they cannot be trained yet |
| T5 | `t5` (GGUF: `t5`) | T5, T5 v1.1 and Flan-T5 with their SentencePiece Unigram tokenizer; the prompt is the bot's latest message alone (no chat format, no earlier turns); they cannot be trained or take an adapter yet |

GGUF files may hold F32, F16, BF16, the Q4_0 to Q8_0 kinds, the K kinds (Q2_K to Q8_K) or the IQ kinds of weights;
they keep that type in memory. A folder's weights (F32, F16, BF16) become
Q8_0 with the `q8_0` option, about a quarter of the size.
On the GPU, every one of these types stays in its type too. Without `cpu`
or `gpu`, a model of under about 4 million parameters stays on the CPU,
which runs one that small faster than the GPU can.

<!-- docs-test: skip needs a model file -->
```basic
'$IMPORT:'llm'
m = LLM_Load("qwen2.5-0.5b-instruct-q8_0.gguf")   ' or a folder: LLM_Load("gpt2")
PRINT LLM_Info$(m)
PRINT LLM_ChatPrompt$(m, "Be brief.", "Hi!")
Tensor_Seed 1
PRINT LLM_Generate$(m, 0, "The meaning of life is", 40, 0.7, 50, 0.9)
```

## ai

Package `mlkit`: install it once with `qbit install mlkit`.

<!-- docs-test: skip needs an API key or a model download -->
```basic
'$IMPORT:'ai'
DIM bot AS AI
bot.Say "Hello, introduce yourself"
```

One set of commands for every AI: a model on this computer or an online
service. `bot.Say` asks and prints the answer word by word. Without
`bot.Use`, the bot takes the `QBNEX_AI` environment variable, else the first
service with a key in the environment (`ANTHROPIC_API_KEY`, then
`OPENAI_API_KEY` with `OPENAI_MODEL`, then `GEMINI_API_KEY`/`GOOGLE_API_KEY`).
Nothing loads or connects until the first question (or `bot.Load`).

Choosing who answers, `bot.Use spec$`:

| `spec$` | Who answers |
| --- | --- |
| `"anthropic"`, `"openai:gpt-x"`, `"gemini"` | An online service; `service:model`, split at the first `:` |
| `"openrouter"`, `"groq"`, `"mistral"`, `"deepseek"` | More online services (OpenAI-compatible) |
| `"ollama:llama3.2:3b"`, `"lmstudio"`, `"llamacpp"` | A server on this computer |
| `"qwen-0.5b"`, `"qwen-1.5b"`, `"llama-1b"`, `"llama-3b"` | A small model, downloaded once, runs here (`AI_Models` lists them) |
| `"hf:owner/repo/file.gguf"` | Any model file on Hugging Face, downloaded once |
| `"C:\models\x.gguf"`, a folder | A model file or Hugging Face folder on disk |

`bot.UseModel m` uses a model from `LLM_Load` or one you trained with `llm`.
Downloads go to `QBNEX_MODELS` (default: a `qbnex/models` folder in the
user's cache), show their progress, resume after a cut, and use `HF_TOKEN`
for gated models; `AI_Download$(name$)` downloads ahead of time.

| Command | What it does |
| --- | --- |
| `bot.Say q$` | Asks and prints the answer as it comes |
| `a$ = bot.Ask(q$)` | Asks and waits for the whole answer |
| `bot.Start q$` then `DO WHILE bot.More: PRINT bot.Piece;: LOOP` | The answer piece by piece, in your own loop |
| `bot.Last` | The last whole answer |
| `bot.System t$` | What the AI should be or do, for the whole conversation |
| `bot.Temperature v#`, `bot.MaxTokens n` | 0 = the same answer each time; the longest answer |
| `bot.Key k$`, `bot.Server url$`, `bot.Timeout s` | API key, server address, seconds to wait |
| `bot.Option name$, value$` | `top_k`, `top_p`, `repetition_penalty` (a model on this computer: 1 is off, 1.1 stops a small model repeating itself), `device` (`cpu`/`gpu`), `quantize` (`q8_0`), `progress` (`off`); for `bot.Serve`: `listen`, `api_key`; for `bot.Train`: `lora_rank`, `lora_alpha`, `lora_targets`, `learning_rate`, `batch` |
| `bot.Image path$` | Attaches a picture (PNG, JPEG, GIF, WebP up to 7.5 MB, or an `http(s)` URL) to the next question; call again for more. A model on this computer takes PNG, JPEG or BMP files, and only one that sees pictures (Gemma 3, 4B or larger, LLaVA 1.5, Qwen2-VL or Qwen2.5-VL) |
| `bot.Add role$, t$` | Adds an example line (`user` or `ai`) without asking |
| `bot.Forget`, `h$ = bot.History`, `bot.Restore h$` | Start over; keep the conversation as JSON and put it back |
| `bot.Info`, `bot.TokensIn`, `bot.TokensOut` | Who answers; tokens the last question and answer used |
| `bot.Error`, `bot.Free` | Why the last call failed (`""` = it worked); let go |

Errors never stop the program: `Ask` returns `""`, `Say` prints
`[AI error] ...`, and `bot.Error` and `LastError` hold the message. The API
key never appears in an error, `bot.Info` or the history. Each bot keeps its
own conversation, so `DIM team(1 TO 2) AS AI` gives two bots that can talk to
each other. Not available in the web build.

### Letting the AI call your program

<!-- docs-test: skip needs an API key or a model download -->
```basic
bot.Tool "weather", "The weather of a city now", "city"
a$ = bot.Ask("Does it rain in Chiang Mai?")
DO WHILE bot.ToolCalled
    IF bot.ToolName = "weather" THEN bot.ToolResult "light rain, 24 C"
    a$ = bot.Continue
LOOP
PRINT a$
```

`bot.Tool name$, description$, params$` offers a tool with every later
question. `params$` is argument names separated by commas (each a string), a
whole JSON schema starting with `{`, or empty for none. When the AI asks for a
tool instead of answering, `bot.ToolCalled` is -1; `bot.ToolName`,
`bot.ToolArg(name$)` and `bot.ToolArgs` (JSON) say what it wants.
`bot.ToolResult t$` gives that tool's result (when it asked for several, the
next one shows), and `bot.Continue` sends the results and waits for the answer,
which may ask for a tool again. `bot.Say` prints `[AI wants tool name]` for a
tool request. Asking a new question without giving results tells the AI that
the program gave none. Works with Anthropic, OpenAI (and the services like
it), Gemini, and local models whose chat template takes tools, such as Qwen 2.5
and Llama 3.1; others answer `this model was not trained to call tools`. See
[`ai_tools.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_tools.bas) for a whole program.

### Serving a local model to other programs

<!-- docs-test: skip waits for ESC and needs a model download -->
```basic
bot.Use "qwen-0.5b"
bot.Serve 9931
```

`bot.Serve port&` (9931 when left out) answers OpenAI's chat API at
`http://127.0.0.1:port/v1` until ESC is pressed: `POST /v1/chat/completions`
(with `stream`, `temperature`, `top_p`, `repetition_penalty`, `max_completion_tokens` or
`max_tokens`, and `tools` when the model takes them; the `<think>` reasoning of
Qwen 3 or DeepSeek-R1 comes apart in `reasoning_content`, as llama.cpp sends it) and `GET /v1/models`. It
prints one line for each request. Each request carries its own conversation;
the bot's own stays as it was. Another QBNex program reaches it with
`bot.Use "llamacpp"` (add `bot.Server` for another port or computer). Only this
computer can connect; `bot.Option "listen", "0.0.0.0"` opens it to the network
(with a warning), and `bot.Option "api_key", k$` makes every request send
`Authorization: Bearer k$`. Local models only.

### Teaching a local model something new

<!-- docs-test: skip needs a model download and minutes of training -->
```basic
bot.Use "qwen-0.5b"
bot.Example "When does the shop open?", "Every day from 9 am to 8 pm."
bot.ExamplesFrom "faq.jsonl"
bot.Train 3
bot.SaveSkill "shop_skill"
' next time: bot.Use "qwen-0.5b+shop_skill"
```

`bot.Example q$, a$` keeps a question and the answer the model should learn
(with the current `bot.System` text); `bot.ExamplesFrom path$` reads a JSON
Lines file, one example a line: `{"q": "...", "a": "..."}` or
`{"messages": [...]}` whose last message is the answer. `bot.Train epochs&`
(3 when left out) goes over the examples that many times, prints about how
long it will take after the first step and the loss after each pass (lower
is better), and from then on the bot answers with what it learned. Only the
answers are learned; the questions are given. `bot.SaveSkill folder$` writes
what was learned as a LoRA adapter (`adapter_model.safetensors` and
`adapter_config.json`, the files PEFT and other tools read), and
`bot.Use "model+folder"` loads the model with it; `LLM_Load(path$, "lora=folder")`
does the same for `llm` (put `lora=` last; the folder's path may have spaces).
Adapters made elsewhere with PEFT load the same way.

The model's own weights do not change and stay in the kind they are stored in
(a q4 or q8 GGUF trains as it is); only small added matrices on its
projections learn. Settings with `bot.Option`: `lora_rank` (8), `lora_alpha`
(16), `learning_rate` (0.0002; a few examples learn faster with 0.001 or
more), `batch` (4 examples a step), `lora_targets` (every attention projection the
model has: `q_proj,k_proj,v_proj,o_proj`, and for DeepSeek `q_a_proj,q_b_proj,kv_a_proj_with_mqa,kv_b_proj`
in place of `q_proj,k_proj,v_proj`; add `gate_proj,up_proj,down_proj` to learn
more). Training and answering with an adapter run where the model is: on
the GPU when it was loaded there, otherwise on the CPU. Llama, Mistral,
Mixtral, Qwen 2 and 3, Gemma 1 to 3, Phi-3, DeepSeek V2 and V3 and Falcon train. In a
mixture of experts `gate_proj,up_proj,down_proj` put adapters on every
expert (gate and up together, as one matrix holds them: choose both or
neither) and on DeepSeek's shared experts, saved as PEFT's
`target_parameters` writes them; Phi-3's are saved on its joined `qkv_proj`
and `gate_up_proj`, as PEFT does, and Falcon's on its joined `query_key_value`, `dense`, `dense_h_to_4h` and `dense_4h_to_h` (it has no `up_proj`). The first step
warns when the training looks too big for the free memory, and for models
over about 1.5 billion parameters, which train very slowly on a CPU. Online
services answer `only models on this computer can be trained`. See
[`ai_teach.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_teach.bas).
