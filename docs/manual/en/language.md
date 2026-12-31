# Language extensions

[Manual index](../README.md) · [ภาษาไทย](../th/language.md)

QBNex accepts QBasic / QuickBASIC 4.5 programs and the QB64 dialect
(`_` keywords, `$` metacommands, `_UNSIGNED`, `_INTEGER64`, `_FLOAT`,
`_MEM`, `DECLARE LIBRARY`, ...). This page lists what QBNex adds. Each item
has a status (see the [labels](../README.md#status-labels--ป้ายสถานะ)).
Existing programs are unaffected: the new words start with `_` or are only
recognised where QBasic would have reported a syntax error.

The examples on this page are compiled and run by `tests/docs/check_docs.ps1`
(the expected output is shown under each one).

## Available

### `_IIF`: inline IF

<!-- docs-test: output -->
```basic
x = 7
PRINT _IIF(x > 5, "big", "small"); _IIF(x < 5, 1, 2)
```

<!-- expected output -->
```text
big 2
```

Only the chosen value is evaluated. Both values are strings, or both are
numbers.

### `_ANDALSO`, `_ORELSE`: short-circuit logic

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

The right side runs only when needed. The result is -1 or 0.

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

Numbers are written like `LTRIM$(STR$(x))` (the `_TOSTR$` function).
`{{` and `}}` are literal braces. An expression inside `{}` may contain
string literals: `$"Hi {name$ + "!"}"`.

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

Every element from LBOUND to UBOUND; arrays with more dimensions are walked
with the first index outermost. The loop variable is a copy of the element; one of a CLASS (declare it with `DIM`)
names the object of the element.
`FOR EACH` may follow `THEN` or `ELSE`, a line number, or `:` on the line.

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

Members become integer `CONST`s, counting up from 0 or from the last
`= value`. Members on one line are apart by commas or colons. `ENUM` without
a name works too.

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

Built on `ON ERROR`: `CATCH e` stores the error number in `e`; without
`CATCH` the error is raised again after `FINALLY`. An error in a `SUB`,
`FUNCTION` or `GOSUB` that the body calls, and that has no handler of its own,
leaves the procedure and goes to `CATCH` too. TRY works inside SUBs
and in `$INCLUDE` files, and its keywords may share a line with other
statements (`TRY: ERROR 6: CATCH e: PRINT e: END TRY`). Integer division by
zero (`\` and `MOD`) is error 11 and can be caught. `ON ERROR GOTO` keeps
working as before: the handler that was set before a `TRY` is in force again
when its body ends, also when the body is left with `EXIT FOR`, `EXIT DO`,
`EXIT WHILE`, `_CONTINUE`, `EXIT SUB`, `EXIT FUNCTION`, `RETURN`, or a `GOTO`,
`THEN 100` or `ON n GOTO` to a label outside it. `FINALLY` is not run then (nor
when `CATCH` is left that way): do its work before the `EXIT` or `GOTO`. When
the body has a label in it, a `RETURN` in the body is taken as the end of a
`GOSUB` routine that is in the body too, and the `TRY` stays in force: keep such
routines outside the body.

An error in `CATCH` or `FINALLY` goes to the `TRY` around this one; `FINALLY` is
run before an error of `CATCH` goes there.

### `OPTIONAL` parameters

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

Trailing arguments may be left out; the default is any expression valid
where the procedure is called.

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

Skips to the next iteration of the innermost `FOR`, `DO` or `WHILE` loop.

### `$ASSERTS` and `_ASSERT`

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

### Source files in CP437 or UTF-8

Files saved by QBasic (CP437 bytes, box drawing in strings) compile as they
are; the bytes are kept. UTF-8 files (with or without BOM) work too.

### Standard library modules: `'$IMPORT:'name'`

<!-- docs-test: output -->
```basic
'$IMPORT:'url'
PRINT Url_Encode("a b&c")
```

<!-- expected output -->
```text
a%20b%26c
```

The line may appear anywhere in the main file. Each module's declarations
are placed before the program and its procedures after it, so a module's
`DIM SHARED`, TYPEs and SUBs work wherever the import line is. See
[Standard library](stdlib.md).

### Method calls on TYPE values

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

For a variable, parameter, array element or field whose type is a TYPE `T`
without a field of that name, `x.Name(args)` calls `T_Name(x, args)`. Without
brackets, a statement `x.Add "a"` calls `T_Add x, "a"` and `x.Clear` calls
`T_Clear x`; inside an expression `x.Count` calls `T_Count(x)`. A real field
always wins, so existing programs are unchanged, and a CLASS method wins over
a procedure of the same name. This is how the library types `List`, `Dict`,
`Set`, `Url` and `Result` are used (`names.Add "Ann"`,
`PRINT names.Join(", ")`); see [Standard library](stdlib.md).

### CLASS (text lowering, with `'$IMPORT:'oop.class'`)

```basic
'$IMPORT:'oop.class'
CLASS Dog
    Name AS STRING * 32
    CONSTRUCTOR (petName AS STRING)
        ME.Name = petName
    END CONSTRUCTOR
END CLASS
```

`CLASS ... END CLASS` with fields, `CONSTRUCTOR`, `METHOD`/`SUB`/`FUNCTION`
members, `EXTENDS` and `IMPLEMENTS` is rewritten into TYPEs and procedures
before compiling. A base class must be declared before a class that
`EXTENDS` it; a SUB may use a class that is declared after it. The extensions of this page (`TRY`, `FOR EACH`, `$"..."`,
`OPTIONAL`, method calls on other objects) work in methods as in a SUB.
A method may be called without brackets (`pet.Speak`, `pet.Feed 3`,
`PRINT pet.Weight`) when the class has no field of that name.
`ME` alone is the object itself, to pass it on: `Show ME`.
`oop.class` (and `oop.interface`) hold the runtime the
lowered code uses; `'$IMPORT:'qbnex'` imports them too.

**Creating objects, inheritance and overriding.** `NEW Dog(...)` makes an object
and calls its `CONSTRUCTOR`; `DIM d AS NEW Dog(...)` and `DIM d AS Dog = value` declare
and assign at once. A derived class has the fields, methods and constructor of its base
class. A method it defines again takes the place of the one of the base class, also when
the base class calls it. `SUPER.Name` calls the one of the base class, and `SUPER(...)`
its constructor.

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

A method is replaced by one with the same name, kind and parameter types. One with other
parameters is a different method: which one runs then depends on the type of the variable.

**Objects are references.** `b = a` makes both variables name the same object, as in
JavaScript and Python; `a.Clone` makes a copy (its fields are copied, the objects they
name are shared). A parameter gets the object too: the procedure can change its fields,
but giving the parameter another object does not change the variable of the caller.
A FUNCTION or METHOD can give an object back, `FUNCTION Make (n AS LONG) AS Dog`, and calls
can be chained: `list.First.Rename "x"`.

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

- `NOTHING` is no object. Using a field or method of it is error 91, "The object is NOTHING".
- `a = b` and `a <> b` in an expression, or `a IS b` and `a IS NOT b`, tell whether both name
  the same object. `a IS Dog` tells whether it is a `Dog` or of a class that extends it.
- `DIM d AS Dog` can be used at once, as before: the object is made at its first use, without
  calling the constructor. A field of a class is made with the object that has it, but
  one that could go on for ever (`NextNode AS Node` in `Node`) starts as `NOTHING`.
- An object of a derived class can be stored where the base class is declared. The other way
  round, `d = a` with `d AS Dog` and `a AS Animal`, is checked while the program runs: error
  13 when the object is no `Dog`.
- The memory of an object is freed with the last reference to it. Objects that name each other
  in a ring stay until the program ends; set one of the fields to `NOTHING` to free them.
- An object has no fixed address or size: `GET`, `PUT`, `_MEM`, `VARPTR` and `COMMON`
  do not take one.

**Properties and STATIC members.** `PROPERTY GET` runs when the property is read and
`PROPERTY SET` when it gets a value; one without a `PROPERTY SET` is read-only. `PROPERTY Name AS
type` alone is a `PROPERTY GET`. A `STATIC` field belongs to the class, and a
`STATIC SUB`, `FUNCTION` or `METHOD` is called without an object (no `ME`); use them
through the name of the class. `EXIT METHOD`, `EXIT PROPERTY` and `EXIT CONSTRUCTOR` leave early.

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

`QBNEX_ObjectClassName$(pet.Header)` gives the name of the class of an object, and
`QBNEX_ObjectIs&(pet.Header, "Animal")` checks it by name.

**Interfaces.** `IMPLEMENTS IPet` in a class says that it has the methods of
`IPet`; `QBNEX_Implements&(pet.Header.ClassID, "IPet")` checks it.

**Runtime API** (the first field of every object is `Header`):

- `QBNEX_RegisterClass&(className$, baseClassID&)` - Register class
- `QBNEX_FindClass&(className$)` - Find class by name
- `QBNEX_RegisterMethod(classID, methodName$, slot)` - Register method
- `QBNEX_RegisterInterface(classID, interfaceName$)` - Register interface
- `QBNEX_ObjectInit(header, classID)` - Initialize object
- `QBNEX_ObjectClassName$(header)` - Get object class name
- `QBNEX_ObjectIs&(header, className$)` - Check inheritance
- `QBNEX_Implements&(classID, interfaceName$)` - Check interface
- `QBNEX_FindMethodSlot&(classID, methodName$)` - Find method slot

### `DECLARE LIBRARY`, `_FLOAT`, `_MEM`

As in QB64. External functions are called through
`crates/engine/ffi` (Win64, System V x86-64 and AArch64 calling conventions,
including Apple's AArch64 variant, so Windows, Linux and macOS) and
`_FLOAT` is an exact software 80-bit float.

## Planned

Designed, not in the compiler yet (the editor tools already know some of
the words):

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

- `_THROW code[, message$]` (today: `ERROR code`).
- Array literals and arrays inside TYPE (variable-length strings inside TYPE
  work already: `nm AS STRING`).
- String helpers `_SPLIT`, `_JOIN$`, `_REPLACE$`, `_STARTSWITH`,
  `_ENDSWITH`, `_FORMAT$` and UTF-8 helpers `_ULEN`, `_UMID$`, `_UCHR$`,
  `_UASC` (today: the [`strings`](stdlib.md#strings),
  [`utf8`](stdlib.md#utf8) and [`regex`](stdlib.md#regex) modules).
- Built-in `_LIST` / `_DICT` (today: the [`collections`](stdlib.md#collections) module).
- `_REGEX`, `_RANDOMSEED` and UUIDs as built-ins.
- Function pointers (`@SubName`) and overloading by type.
- `x += 1` (and `-=`, `*=`, `/=`), `# comment` lines and `IMPORT module`
  without the `'$IMPORT:` form.
