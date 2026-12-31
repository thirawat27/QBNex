//! Runtime builtins callable with `rt` (normative signature table).
//!
//! Every QIR executor implements each entry. Adding entries is a compatible
//! change; renaming or changing a signature is not. Names are QBasic names in
//! upper case; a `.<type>` suffix selects the overload for that operand type.
//!
//! Channel arguments (`ch`) are file numbers; `0` is the screen/console.

use crate::Ty::{self, *};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Builtin {
    pub name: &'static str,
    pub args: &'static [Ty],
    pub ret: Option<Ty>,
}

macro_rules! b {
    ($n:literal, [$($a:ident),*], $r:ident) => {
        Builtin { name: $n, args: &[$($a),*], ret: Some($r) }
    };
    ($n:literal, [$($a:ident),*]) => {
        Builtin { name: $n, args: &[$($a),*], ret: None }
    };
}

pub static TABLE: &[Builtin] = &[
    // ---- console / file output (PRINT, WRITE, PRINT USING)
    b!("PRINTS", [I32, Str]),
    b!("PRINTN.i64", [I32, I64]),
    b!("PRINTN.u64", [I32, U64]),
    b!("PRINTN.f32", [I32, F32]),
    b!("PRINTN.f64", [I32, F64]),
    b!("PRINTN.f80", [I32, F80]),
    b!("PRINTZONE", [I32]),
    b!("PRINTNL", [I32]),
    b!("PRINTTAB", [I32, I64]),
    b!("PRINTSPC", [I32, I64]),
    b!("WRITES", [I32, Str]),
    b!("WRITEN.i64", [I32, I64]),
    b!("WRITEN.u64", [I32, U64]),
    b!("WRITEN.f32", [I32, F32]),
    b!("WRITEN.f64", [I32, F64]),
    b!("WRITEN.f80", [I32, F80]),
    b!("WRITESEP", [I32]),
    b!("USINGBEGIN", [I32, Str]),
    b!("USINGS", [Str]),
    b!("USINGN.i64", [I64]),
    b!("USINGN.u64", [U64]),
    b!("USINGN.f32", [F32]),
    b!("USINGN.f64", [F64]),
    b!("USINGN.f80", [F80]),
    b!("USINGEND", []),
    // ---- number <-> string
    b!("STR$.i64", [I64], Str),
    b!("STR$.u64", [U64], Str),
    b!("STR$.f32", [F32], Str),
    b!("STR$.f64", [F64], Str),
    b!("STR$.f80", [F80], Str),
    b!("VAL", [Str], F64),
    // VAL of a _FLOAT target parses into an 80-bit extended value
    b!("VAL.f80", [Str], F80),
    b!("HEX$", [I64], Str),
    b!("OCT$", [I64], Str),
    b!("BIN$", [I64], Str),
    b!("MKI$", [I16], Str),
    b!("MKL$", [I32], Str),
    b!("MKS$", [F32], Str),
    b!("MKD$", [F64], Str),
    b!("_MK$.i64", [I64], Str),
    b!("CVI", [Str], I16),
    b!("CVL", [Str], I32),
    b!("CVS", [Str], F32),
    b!("CVD", [Str], F64),
    b!("_CV.i64", [Str], I64),
    b!("MKSMBF$", [F32], Str),
    b!("MKDMBF$", [F64], Str),
    b!("CVSMBF", [Str], F32),
    b!("CVDMBF", [Str], F64),
    // ---- strings
    b!("LEN", [Str], I32),
    b!("LEFT$", [Str, I32], Str),
    b!("RIGHT$", [Str, I32], Str),
    b!("MID$", [Str, I32], Str),
    b!("MID$.n", [Str, I32, I32], Str),
    b!("MIDSET", [Str, I32, Str], Str),
    b!("MIDSET.n", [Str, I32, I32, Str], Str),
    b!("CHR$", [I32], Str),
    b!("ASC", [Str], I32),
    b!("ASC.n", [Str, I32], I32),
    b!("INSTR", [Str, Str], I32),
    b!("INSTR.n", [I32, Str, Str], I32),
    b!("_INSTRREV", [Str, Str], I32),
    b!("_INSTRREV.n", [I32, Str, Str], I32),
    b!("UCASE$", [Str], Str),
    b!("LCASE$", [Str], Str),
    b!("LTRIM$", [Str], Str),
    b!("RTRIM$", [Str], Str),
    b!("_TRIM$", [Str], Str),
    b!("SPACE$", [I32], Str),
    b!("STRING$", [I32, I32], Str),
    b!("STRING$.s", [I32, Str], Str),
    b!("LSET", [Str, Str], Str),
    b!("RSET", [Str, Str], Str),
    // ---- math
    b!("ABS.i64", [I64], I64),
    b!("ABS.f32", [F32], F32),
    b!("ABS.f64", [F64], F64),
    b!("ABS.f80", [F80], F80),
    b!("SGN.i64", [I64], I32),
    b!("SGN.f64", [F64], I32),
    b!("SGN.f80", [F80], I32),
    b!("INT.f32", [F32], F32),
    b!("INT.f64", [F64], F64),
    b!("INT.f80", [F80], F80),
    b!("FIX.f32", [F32], F32),
    b!("FIX.f64", [F64], F64),
    b!("FIX.f80", [F80], F80),
    b!("SQR", [F64], F64),
    b!("SIN", [F64], F64),
    b!("COS", [F64], F64),
    b!("TAN", [F64], F64),
    b!("ATN", [F64], F64),
    b!("LOG", [F64], F64),
    b!("EXP", [F64], F64),
    b!("EXP.s", [F64], F64),
    b!("EXP.f80", [F80], F80),
    // raises the error of the numeric READ just stored (READ assigns 0, then errors)
    b!("READCHK", []),
    // ASC(s$, position) = code: s$ with that byte replaced (error 5 outside 1..LEN)
    b!("ASCSET", [Str, I32, I32], Str),
    // _ACOS.., _D2R.., _SEC.. (registry callnames; computed in double as in QB64), bit ops, _STRCMP
    b!("acos", [F80], F80),
    b!("asin", [F80], F80),
    b!("ceil", [F80], F80),
    b!("sinh", [F80], F80),
    b!("cosh", [F80], F80),
    b!("tanh", [F80], F80),
    b!("func_deg2rad", [F80], F80),
    b!("func_deg2grad", [F80], F80),
    b!("func_rad2deg", [F80], F80),
    b!("func_rad2grad", [F80], F80),
    b!("func_grad2deg", [F80], F80),
    b!("func_grad2rad", [F80], F80),
    b!("func_arcsec", [F80], F80),
    b!("func_arccsc", [F80], F80),
    b!("func_arccot", [F80], F80),
    b!("func_sech", [F80], F80),
    b!("func_csch", [F80], F80),
    b!("func_coth", [F80], F80),
    b!("func_sec", [F80], F80),
    b!("func_csc", [F80], F80),
    b!("func_cot", [F80], F80),
    b!("asinh", [F80], F80),
    b!("acosh", [F80], F80),
    b!("atanh", [F80], F80),
    b!("atan2", [F80, F80], F80),
    b!("hypot", [F80, F80], F80),
    b!("func_pi", [F64, I32], F64),
    b!("func__shl", [U64, I32], U64),
    b!("func__shr", [U64, I32], U64),
    b!("func__setbit", [U64, I32], U64),
    b!("func__resetbit", [U64, I32], U64),
    b!("func__togglebit", [U64, I32], U64),
    b!("func__readbit", [U64, I32], I64),
    b!("func__str_compare", [Str, Str], I32),
    b!("func__str_nc_compare", [Str, Str], I32),
    // _MK$(type, v) / _CV(type, s$) of the other types (b2string ... f2string, string2*)
    b!("_MK$.i8", [I8], Str),
    b!("_CV.i8", [Str], I8),
    b!("_MK$.u8", [U8], Str),
    b!("_CV.u8", [Str], U8),
    b!("_MK$.u16", [U16], Str),
    b!("_CV.u16", [Str], U16),
    b!("_MK$.u32", [U32], Str),
    b!("_CV.u32", [Str], U32),
    b!("_MK$.u64", [U64], Str),
    b!("_CV.u64", [Str], U64),
    b!("_MK$.f80", [F80], Str),
    b!("_CV.f80", [Str], F80),
    b!("_OS$", [], Str),
    b!("getpid", [], I32),
    // _OFFSET(variable): the address (numeric) or the characters (STRING)
    b!("_OFFSET.p", [Ptr], U64),
    b!("_OFFSET.s", [Ptr], U64),
    b!("COMMAND$.n", [I32], Str),
    b!("_COMMANDCOUNT", [], I32),
    // CALL ABSOLUTE: arguments copied into DBLOCK (offset back), read back, then the call
    b!("ABSARG.i16", [I16], I32),
    b!("ABSARG.i32", [I32], I32),
    b!("ABSARG.i64", [I64], I32),
    b!("ABSARG.f32", [F32], I32),
    b!("ABSARG.f64", [F64], I32),
    b!("ABSGET.i16", [I32], I16),
    b!("ABSGET.i32", [I32], I32),
    b!("ABSGET.i64", [I32], I64),
    b!("ABSGET.f32", [I32], F32),
    b!("ABSGET.f64", [I32], F64),
    b!("ABSCALL", [I32]),
    // VARPTR$ of a numeric value: (VARPTR$ type code, value)
    b!("VARPTR$", [I32, F64], Str),
    b!("_ROUND.f64", [F64], I64),
    b!("RND", [], F32),
    b!("RND.n", [F64], F32),
    b!("RANDOMIZE", [F64]),
    b!("RANDOMIZEUSING", [F64]),
    b!("TIMER", [], F64),
    b!("TIMER.n", [F64], F64),
    // ---- error state
    b!("ERR", [], I32),
    b!("ERL", [], I32),
    // ends a failed _ASSERT with its error number (ERROR n takes only 1 to 255)
    b!("_ASSERTFAIL", [I32]),
    b!("_ERRORLINE", [], I32),
    b!("_INCLERRORLINE", [], I32),
    b!("_INCLERRORFILE$", [], Str),
    // numeric line label reached (ERL reports the last one before the error)
    b!("LASTLINE", [I32]),
    // TRY: saves the ON ERROR handler before the body arms its own (the argument
    // identifies the TRY statement), and puts it back when the body is left
    b!("TRYPUSH", [I32]),
    b!("TRYPOP", []),
    // the handler of TRY has the error: its RESUME NEXT goes on in the TRY body
    b!("TRYCATCH", []),
    // END n: the exit code the END that follows ends the program with
    b!("ENDCODE", [I32]),
    // ---- files
    b!("OPEN", [Str, I32, I32, I32]),
    b!("OPENOLD", [Str, I32, Str]),
    // with the record length (-1: none given)
    b!("OPENOLDL", [Str, I32, Str, I32]),
    // OPEN with ACCESS / SHARED / LOCK: name, mode, ch, len, access (1 READ WRITE, 2 READ,
    // 3 WRITE), sharing (1 SHARED, 2 LOCK READ WRITE, 3 LOCK READ, 4 LOCK WRITE)
    b!("OPENX", [Str, I32, I32, I32, I32, I32]),
    b!("OPENL", [Str, I32, I32, I32, I32, I32]),
    b!("CLOSE", [I32]),
    b!("CLOSEALL", []),
    b!("FREEFILE", [], I32),
    b!("EOF", [I32], I32),
    b!("LOF", [I32], I64),
    b!("LOC", [I32], I64),
    b!("SEEK", [I32], I64),
    b!("SEEKSET", [I32, I64]),
    b!("GETREC", [I32, I64, Ptr, I32]),
    b!("PUTREC", [I32, I64, Ptr, I32]),
    // GET / PUT of a whole array: channel, position, the array
    b!("GETARR", [I32, I64, Ptr]),
    b!("PUTARR", [I32, I64, Ptr]),
    // the same for an array of variable-length strings, element by element
    b!("GETSTRARR", [I32, I64, Ptr]),
    b!("PUTSTRARR", [I32, I64, Ptr]),
    b!("GETSTR", [I32, I64, I32], Str),
    b!("PUTSTR", [I32, I64, Str]),
    // FIELD #ch: FIELDNEW ch, then FIELD ch size var (string variable address) per item
    b!("FIELDNEW", [I32]),
    b!("FIELD", [I32, I32, Ptr]),
    // GET/PUT #ch[, record] without a variable (FIELD buffer)
    b!("GETFIELD", [I32, I64]),
    b!("PUTFIELD", [I32, I64]),
    // LSET/RSET result stored into a string variable (and its FIELD buffer)
    b!("LSETVAR", [Ptr, Str]),
    // ---- objects of a CLASS (docs/dev/qir.md section 6.1): slot addresses unless told
    // OBJUSE slot class size slots: the address of the object's bytes; an unused slot gets a
    // new object (`slots`: the offsets of its string and object fields, MKL$ each)
    b!("OBJUSE", [Ptr, I32, I32, Str], Ptr),
    b!("OBJSET", [Ptr, Ptr]),
    b!("OBJCLONE", [Ptr, Ptr]),
    // OBJTAKE moves the reference out of a slot, OBJGIVE into one
    b!("OBJTAKE", [Ptr], I64),
    b!("OBJGIVE", [Ptr, I64]),
    b!("OBJCOUNT", [], I64),
    b!("INPUT$", [I32, I32], Str),
    b!("LINEINPUT", [I32], Str),
    b!("INPUTITEM.s", [I32], Str),
    b!("INPUTITEM.n", [I32], F64),
    // a whole number for a 64-bit integer variable, exact (a DOUBLE holds 53 bits)
    b!("INPUTITEM.i", [I32], I64),
    // a number for a _FLOAT variable, with its 64-bit mantissa
    b!("INPUTITEM.x", [I32], F80),
    b!("INPUTPROMPT", [Str, I32]),
    // INPUTPROMPT + the storage types of the INPUT's variables ("i16 f64 str"),
    // which the runner checks the answer against ("Redo from start")
    b!("INPUTPROMPT.t", [Str, I32, Str]),
    b!("KILL", [Str]),
    b!("NAME", [Str, Str]),
    b!("MKDIR", [Str]),
    b!("RMDIR", [Str]),
    b!("CHDIR", [Str]),
    b!("_FILEEXISTS", [Str], I32),
    b!("_DIREXISTS", [Str], I32),
    // ---- console / system
    b!("POS", [], I32),
    b!("CSRLIN", [], I32),
    b!("INKEY$", [], Str),
    b!("SLEEP", [I32]),
    b!("COMMAND$", [], Str),
    b!("ENVIRON$", [Str], Str),
    b!("ENVIRON$.n", [I32], Str),
    b!("ENVIRON", [Str]),
    b!("SHELL", [Str], I32),
    b!("DATE$", [], Str),
    b!("TIME$", [], Str),
    // TIME$ = / DATE$ = (a program-local clock offset)
    b!("TIME$.set", [Str]),
    b!("DATE$.set", [Str]),
    // ---- screen pages, images and graphics: runtime callnames of the compiler registry
    // (`subs_functions.bas`); argument types are the registry's, the trailing I32 is `passed`.
    // `sub_graphics_get/put` take the element address and the array (aref) for the buffer.
    b!("qbg_screen", [I32, I32, I32, I32, I32, I32]),
    b!("sub_pset", [F80, F80, I32, I32]),
    b!("sub_preset", [F80, F80, I32, I32]),
    b!("sub_line", [F80, F80, F80, F80, I32, I32, I32, I32]),
    b!("sub_circle", [F80, F80, F80, U32, F80, F80, F80, I32]),
    b!("sub_paint", [F80, F80, U32, U32, Str, I32]),
    b!("sub_paint.s", [F80, F80, Str, U32, Str, I32]),
    b!("qbg_palette", [I32, I32, I32]),
    // PALETTE USING: element address (or the array), the array, bits an element
    b!("sub_paletteusing", [Ptr, Ptr, I32]),
    b!("qbg_sub_color", [I32, I32, I32, I32]),
    b!("qbg_sub_view", [I32, I32, I32, I32, I32, I32, I32]),
    b!("qbg_sub_view_print", [I32, I32, I32]),
    b!("qbg_sub_window", [F80, F80, F80, F80, I32]),
    b!("func_pmap", [F32, I32], F32),
    b!("func_point", [F32, F32, I32], F64),
    b!("sub_pcopy", [I32, I32]),
    b!("sub_draw", [Str]),
    b!("sub_cls", [I32, U32, I32]),
    b!("qbg_sub_locate", [I32, I32, I32, I32, I32, I32]),
    b!("func_csrlin", [], I32),
    b!("func_pos", [], I32),
    b!("func_screen", [I32, I32, I32, I32], U32),
    b!("sub__dest", [I32, I32]),
    b!("sub__source", [I32, I32]),
    b!("func__dest", [], I32),
    b!("func__source", [], I32),
    b!("func__display", [], I32),
    b!("func__console", [], I32),
    b!("func__newimage", [I32, I32, I32, I32], I32),
    b!("sub__freeimage", [I32, I32]),
    b!("sub__printimage", [I32]),
    b!("func__copyimage", [I32, I32, I32], I32),
    b!("sub__display", []),
    b!("sub__autodisplay", []),
    b!("func__autodisplay", [], I32),
    b!("func__width", [I32, I32], I32),
    b!("func__height", [I32, I32], I32),
    b!("func__pixelsize", [I32, I32], I32),
    b!("func__rgb", [I32, I32, I32, I32, I32], U32),
    b!("func__rgba", [I32, I32, I32, I32, I32, I32], U32),
    b!("func__red", [U32, U32, I32], I32),
    b!("func__green", [U32, U32, I32], I32),
    b!("func__blue", [U32, U32, I32], I32),
    b!("func__alpha", [U32, U32, I32], I32),
    // trailing I32: argument count (selects the overload)
    b!("func__rgb32", [I32, I32, I32, I32, I32], U32),
    b!("func__rgba32", [I32, I32, I32, I32], U32),
    b!("func__red32", [U32], I32),
    b!("func__green32", [U32], I32),
    b!("func__blue32", [U32], I32),
    b!("func__alpha32", [U32], I32),
    b!("func__palettecolor", [I32, I32, I32], U32),
    b!("sub__palettecolor", [I32, U32, I32, I32]),
    b!("sub_graphics_get", [F80, F80, F80, F80, Ptr, Ptr, U32, I32]),
    b!("sub_graphics_put", [F80, F80, Ptr, Ptr, I32, U32, I32]),
    b!("qbsub_width", [I32, I32, I32, I32, I32, I32]),
    b!("sub__font", [I32, I32, I32]),
    b!("func__font", [I32, I32], I32),
    b!("func__fontwidth", [I32, I32], I32),
    b!("func__fontheight", [I32, I32], I32),
    b!("sub__limit", [F64]),
    b!("sub__delay", [F64]),
    b!("sub__title", [Str]),
    b!("sub__setalpha", [U32, U32, U32, I32, I32]),
    b!("sub__clearcolor", [U32, I32, I32]),
    b!("func__clearcolor", [I32, I32], I32),
    b!("sub__putimage", [F64, F64, F64, F64, I32, I32, F64, F64, F64, F64, I32]),
    b!("sub__maptriangle", [I32, F32, F32, F32, F32, F32, F32, I32, F32, F32, F32, F32, F32, F32, F32, F32, F32, I32, I32, I32]),
    // ---- 3D API (qb_runtime::scene3d); trailing I32 `passed` = optional parts given
    b!("func__loadmodel", [Str], I32),
    b!("func__meshcube", [F32], I32),
    b!("func__meshplane", [F32, F32], I32),
    b!("sub__meshbegin", []),
    b!("sub__meshvertex", [F32, F32, F32, F32, F32, I32]),
    b!("sub__meshtriangle", [I32, I32, I32]),
    b!("func__meshend", [], I32),
    b!("sub__meshcolor", [I32, U32]),
    b!("sub__meshtexture", [I32, I32]),
    b!("sub__freemesh", [I32]),
    b!("sub__draw3d", [I32, F32, F32, F32, F32, F32, F32, F32, F32, F32, I32]),
    b!("sub__camera", [F32, F32, F32, F32, F32, F32, F32, I32]),
    b!("sub__cameraortho", [F32, F32, F32, F32, F32, F32, F32, I32]),
    b!("sub__camerarange", [F32, F32]),
    b!("sub__ambient", [U32, F32, I32]),
    b!("func__light", [I32, F32, F32, F32, U32, F32, F32, I32], I32),
    b!("sub__lighton", [I32, I32]),
    b!("sub__freelight", [I32]),
    b!("sub__clear3d", [U32, I32]),
    b!("sub__depthbuffer", [I32, I32, I32]), // {ON|OFF|LOCK|_CLEAR}, handle, passed
    b!("func__gpu3d", [], I32),
    // _SHADER (user WGSL)
    b!("func__shader", [Str], I32),
    b!("func__shadererror", [], Str),
    b!("sub__shaderparam", [I32, I32, F32]),
    b!("sub__meshshader", [I32, I32]),
    b!("sub__freeshader", [I32]),
    b!("func__errormessage", [I32, I32], Str),
    b!("func__loadfont", [Str, F64, Str, I32], I32),
    b!("sub__freefont", [I32, I32]),
    b!("func__printwidth", [Str, I32, I32], I32),
    b!("func__loadimage", [Str, I32, I32], I32),
    // ---- image and text-screen state (a trailing i32 holds the optional-argument flags)
    b!("func__blend", [I32, I32], I32),
    b!("func__defaultcolor", [I32, I32], U32),
    b!("func__backgroundcolor", [I32, I32], U32),
    b!("func__printmode", [I32, I32], I32),
    // mode 1 fill, 2 keep, 3 only background; image
    b!("sub__printmode", [I32, I32, I32]),
    b!("sub__copypalette", [I32, I32, I32]),
    // 1 on, 2 off
    b!("sub__blink", [I32, I32]),
    b!("func__blink", [], I32),
    b!("sub__controlchr", [I32, I32]),
    b!("func__controlchr", [], I32),
    // 1 on, 2 off: standard output goes to standard error
    b!("sub__stderr", [I32, I32]),
    // ---- clipboard
    b!("func__clipboard", [], Str),
    b!("sub__clipboard", [Str, I32]),
    b!("func__clipboardimage", [], I32),
    b!("sub__clipboardimage", [I32, I32]),
    // ---- desktop, window and keyboard state
    b!("func_screenwidth", [], I32),
    b!("func_screenheight", [], I32),
    b!("func__screenx", [], I32),
    b!("func__screeny", [], I32),
    // x, y, flags (1 _MIDDLE, 2 position given)
    b!("sub__screenmove", [I32, I32, I32]),
    b!("func_windowexists", [], I32),
    b!("sub_screenicon", []),
    b!("func_screenicon", [], I32),
    b!("sub__screenhide", []),
    b!("sub__screenshow", []),
    b!("func__screenhide", [], I32),
    // option (1/4 off, 2 stretch, 3 square pixels, 0 none), flags (1 _SMOOTH)
    b!("sub__fullscreen", [I32, I32]),
    b!("func__fullscreen", [], I32),
    b!("func__fullscreensmooth", [], I32),
    b!("func__scaledwidth", [], I32),
    b!("func__scaledheight", [], I32),
    b!("sub__consoletitle", [Str]),
    b!("func__exit", [], I32),
    b!("func__capslock", [], I32),
    b!("func__numlock", [], I32),
    b!("func__scrolllock", [], I32),
    // 1 on, 2 off, 3 toggle
    b!("sub__capslock", [I32, I32]),
    b!("sub__numlock", [I32, I32]),
    b!("sub__scrolllock", [I32, I32]),
    // buffer (1 INKEY$, 2 _KEYHIT, 3 INP(&H60)), given?
    b!("sub__keyclear", [I32, I32]),
    b!("func__environcount", [], I32),
    b!("func__dir", [Str], Str),
    // _RESIZE [ON|OFF][, _STRETCH|_SMOOTH] + passed; _RESIZE, _RESIZEWIDTH, _RESIZEHEIGHT
    b!("sub__resize", [I32, I32, I32]),
    b!("func__resize", [], I32),
    b!("func__resizewidth", [], I32),
    b!("func__resizeheight", [], I32),
    b!("func__hasfocus", [], I32),
    b!("func__handle", [], I64),
    // _ACCEPTFILEDROP [ON|OFF] + passed; _DROPPEDFILE$[(index)] + passed
    b!("sub__filedrop", [I32, I32]),
    b!("func__filedrop", [], I32),
    b!("sub__finishdrop", []),
    b!("func__totaldroppedfiles", [], I32),
    b!("func__droppedfile", [I32, I32], Str),
    // _FPS fps | _AUTO + passed (1 _AUTO, 2 fps)
    b!("sub__fps", [F64, I32]),
    // _ICON [image[, small image]] + passed
    b!("sub__icon", [I32, I32, I32]),
    // _CONSOLE ON|OFF (1, 2) + passed
    b!("sub__console", [I32, I32]),
    b!("sub__allowfullscreen", [I32, I32, I32]),
    // _PRINTSTRING [STEP](x, y), text$[, image] + passed (1 STEP, 2 image)
    b!("sub__printstring", [F64, F64, Str, I32, I32]),
    b!("sub__mousemove", [F32, F32]),
    // mouse pipes: the mouse functions take (pipe, given?)
    b!("func__mousemovementx", [I32, I32], F32),
    b!("func__mousemovementy", [I32, I32], F32),
    b!("func__mousepipeopen", [], I32),
    b!("sub__mouseinputpipe", [I32]),
    b!("sub__mousepipeclose", [I32]),
    // devices: (number, given?)
    b!("func__devices", [], I32),
    b!("func__device", [I32, I32], Str),
    b!("func__deviceinput", [I32, I32], I32),
    b!("func__button", [I32, I32], I32),
    b!("func__buttonchange", [I32, I32], I32),
    b!("func__axis", [I32, I32], F32),
    b!("func__wheel", [I32, I32], F32),
    b!("func__lastbutton", [I32, I32], I32),
    b!("func__lastaxis", [I32, I32], I32),
    b!("func__lastwheel", [I32, I32], I32),
    // _MAPUNICODE unicode TO ascii + passed; _MAPUNICODE(ascii)
    b!("sub__mapunicode", [I32, I32, I32]),
    b!("func__mapunicode", [I32], I32),
    // _SCREENCLICK x, y[, button] + passed; _SCREENIMAGE[(x1, y1, x2, y2)] + passed
    b!("sub__screenclick", [I32, I32, I32, I32]),
    b!("sub__screenprint", [Str]),
    b!("func__screenimage", [I32, I32, I32, I32, I32], I32),
    // LOCK / UNLOCK [#]file[, [first] [TO last]] + passed
    b!("sub_lock", [I32, I64, I64, I32]),
    b!("sub_unlock", [I32, I64, I64, I32]),
    b!("func__cinp", [I32, I32], I32),
    b!("func__getconsoleinput", [], I32),
    b!("sub__console_cursor", [I32, I32, I32]),
    b!("sub__consolefont", [Str, I16]),
    // SHELL _HIDE / SHELL _DONTWAIT [command$] + passed (1 the other option, 2 command); SHELL alone
    b!("sub_shell2", [Str, I32]),
    b!("sub_shell3", [Str, I32]),
    b!("SHELLI", []),
    // QuickBASIC memory and device statements kept for old programs
    b!("func_fre", [I32], I32),
    b!("func_setmem", [I32], I32),
    b!("func_fileattr", [I32, I32], I32),
    b!("func_ioctl", [I32], Str),
    b!("sub_ioctl", [I32, Str, I32]),
    b!("sub_tron", []),
    b!("sub_troff", []),
    // PEN(n); PEN / UEVENT ON|OFF|STOP (1..3) + passed; COM(n) ON|OFF|STOP + passed
    b!("func_pen", [I32], I32),
    b!("sub_pen", [I32, I32]),
    b!("sub_uevent", [I32, I32]),
    b!("sub_com", [I32, I32, I32]),
    b!("func__title", [], Str),
    b!("func__keyhit", [], I32),
    b!("func__freetimer", [], I32),
    b!("sub_timer", [I32, I32, I32]),
    b!("sub_key", [I32, I32, I32]),
    // STRIG[(n[, controller])] ON|OFF|STOP + passed / STRIG(n[, controller]) + passed
    b!("sub_strig", [I32, I32, I32, I32]),
    b!("func_strig", [I32, I32, I32], I32),
    b!("sub__mousehide", []),
    b!("sub__mouseshow", [Str, I32]),
    // FILES [spec$] + passed
    b!("sub_files", [Str, I32]),
    // _DELAY: deadline (ms clock) and one wait step (1 = still waiting); the emitter loops
    b!("DELAYBEGIN", [F64], F64),
    b!("DELAYSTEP", [F64], I32),
    b!("func__keydown", [I32], I32),
    b!("func__mouseinput", [I32, I32], I32),
    b!("func__mousebutton", [I32, I32, I32], I32),
    b!("func__mousex", [I32, I32], F32),
    b!("func__mousey", [I32, I32], F32),
    b!("func__mousewheel", [I32, I32], I32),

    // ---- sound (qb-audio); trailing I32 `passed` = optional-argument flags
    b!("SOUND", [F64, F64]),
    b!("BEEP", []),
    b!("PLAY", [Str]),
    b!("PLAY.f", [I32], I32),
    b!("PLAYEVENT", [I32]),
    b!("_VOICE", [I32]),
    b!("_ADSR", [F64, F64, F64, F64, I32, I32]),
    b!("_WAVE", [Str, I32, I32]),
    b!("_SNDRATE", [], I32),
    b!("_SNDOPEN", [Str, Str, I32], I32),
    b!("_SNDCLOSE", [I32]),
    b!("_SNDCOPY", [I32], I32),
    b!("_SNDPLAY", [I32]),
    b!("_SNDPLAYCOPY", [I32, F64, I32]),
    b!("_SNDPLAYFILE", [Str, I32, F64, I32]),
    b!("_SNDPAUSE", [I32]),
    b!("_SNDPLAYING", [I32], I32),
    b!("_SNDPAUSED", [I32], I32),
    b!("_SNDVOL", [I32, F32]),
    b!("_SNDLOOP", [I32]),
    b!("_SNDBAL", [I32, F64, F64, F64, I32, I32]),
    b!("_SNDLEN", [I32], F64),
    b!("_SNDGETPOS", [I32], F64),
    b!("_SNDSETPOS", [I32, F64]),
    b!("_SNDLIMIT", [I32, F64]),
    b!("_SNDSTOP", [I32]),
    b!("_SNDOPENRAW", [], I32),
    b!("_SNDRAW", [F32, F32, I32, I32]),
    b!("_SNDRAWDONE", [I32, I32]),
    b!("_SNDRAWLEN", [I32, I32], F64),
    // dst (_MEM), handle, channel
    b!("_MEMSOUND", [Ptr, I32, I32]),
    // ---- TCP/IP (negative handles; GET/PUT/CLOSE accept them too)
    b!("_OPENHOST", [Str], I32),
    b!("_OPENCLIENT", [Str], I32),
    b!("_OPENCONNECTION", [I32], I32),
    b!("_CONNECTED", [I32], I32),
    b!("_CONNECTIONADDRESS$", [I32], Str),
    // ---- conventional memory (1 MB, DBLOCK at segment 0x1000)
    // string variable address -> offset of its descriptor (length, offset) in DBLOCK
    b!("VARPTR.s", [Ptr], I32),
    b!("SADD", [Ptr], I32),
    // VARPTR$ of a STRING variable: type 3 and its descriptor in DBLOCK (DRAW/PLAY "X")
    b!("VARPTR$.s", [Ptr], Str),
    b!("sub__echo", [Str]),
    b!("func_lpos", [I32], I32),
    b!("CHAINPUT", [Ptr, I32]),
    b!("CHAINPUTS", [Ptr]),
    b!("CHAINGET", [Ptr, I32]),
    b!("CHAINGETS", [Ptr]),
    // COMMON arrays (aref): element size, or variable-length STRING elements
    b!("CHAINPUTA", [Ptr, I32]),
    b!("CHAINPUTAS", [Ptr]),
    b!("CHAINGETA", [Ptr, I32]),
    b!("CHAINGETAS", [Ptr]),
    b!("INTERRUPT", [I32, Ptr, Ptr, I32]),
    b!("VARSEG", [], I32),
    b!("PEEK", [I32], I32),
    b!("POKE", [I32, I32]),
    b!("DEFSEG", [I32]),
    b!("DEFSEG.d", []),
    b!("_DEFLATE$", [Str], Str),
    b!("_INFLATE$", [Str], Str),
    b!("_INFLATE$.n", [Str, I64], Str),
    // ---- _MEM (the Ptr arguments are mem_block addresses unless named otherwise)
    b!("_MEMNEW", [Ptr, I64]),
    // block, image handle, given?
    b!("_MEMIMAGE", [Ptr, I32, I32]),
    b!("_MEMAT", [Ptr, I64, I64]),
    // dst, address, size, type value, element size
    b!("_MEMVAR", [Ptr, Ptr, I64, I64, I64]),
    // dst, address of a variable-length STRING, type value
    b!("_MEMSTR", [Ptr, Ptr, I64]),
    b!("_MEMEXISTS", [Ptr], I32),
    b!("_MEMFREE", [Ptr]),
    // checked address of `bytes` bytes at offset in a block
    b!("_MEMGETP", [Ptr, I64, I64], Ptr),
    // block, offset, bytes, source address, source bytes
    b!("_MEMFILLP", [Ptr, I64, I64, Ptr, I64]),
    b!("_MEMFILLS", [Ptr, I64, I64, Str]),
    b!("_MEMPUTS", [Ptr, I64, Str]),
    b!("_MEMGETS", [Ptr, I64, Ptr]),
    b!("_MEMCOPY", [Ptr, I64, I64, Ptr, I64]),
    // array descriptor (aref) -> address of the first element / total bytes
    b!("_ARRADDR", [Ptr], Ptr),
    b!("_ARRBYTES", [Ptr], I64),
    b!("_STRCMP", [Str, Str], I32),
    b!("_STRICMP", [Str, Str], I32),
    b!("_CWD$", [], Str),
    b!("_STARTDIR$", [], Str),
    // _BLEND / _DONTBLEND [image] + passed
    b!("sub__blend", [I32, I32]),
    b!("sub__dontblend", [I32, I32]),
    // _GLRENDER {_BEHIND|_ONTOP|_ONLY} (1..3) + passed; _DISPLAYORDER layers + passed
    b!("sub__glrender", [I32, I32]),
    b!("sub__displayorder", [I32, I32, I32, I32, I32]),
    // ---- DOS-era statements (registry callnames, generic lowering)
    // OUT port, value / INP(port) (VGA palette &H3C7-&H3C9, retrace &H3DA, keyboard &H60)
    b!("sub_out", [I32, I32]),
    b!("func_inp", [I32], I32),
    // WAIT port, and[, xor] + passed
    b!("sub_wait", [I32, I32, I32, I32]),
    // STICK(n[, axes]) + passed
    b!("func_stick", [I32, I32, I32], I32),
    // BLOAD file$[, offset] + passed / BSAVE file$, offset, size (DEF SEG memory)
    b!("sub_bload", [Str, I32, I32]),
    b!("sub_bsave", [Str, I32, I32]),
    // VARPTR of a non-STRING variable: address, array descriptor (0 = not an array element), bytes
    b!("VARPTR.n", [Ptr, Ptr, I32], I32),
    // RUN / CLEAR: the program restarts at `main` with fresh variables; `RUNFROM` (first
    // statement of main) returns where to continue: 0 = the start, k = the k-th RUN/CLEAR target
    b!("RUN", [I32]),
    b!("CLEAR", [I32]),
    b!("RUNFROM", [], I32),
    // RUN file$ / CHAIN file$: run another program, then end this one
    b!("RUNFILE", [Str]),
    b!("CHAIN", [Str]),
];

pub fn lookup(name: &str) -> Option<&'static Builtin> {
    // by name through a map built once: the validator and the lowering ask for every
    // `rt` instruction of a program, and the table has some 600 entries
    static BY_NAME: std::sync::OnceLock<rustc_hash::FxHashMap<&'static str, &'static Builtin>> = std::sync::OnceLock::new();
    BY_NAME
        .get_or_init(|| {
            let mut m = rustc_hash::FxHashMap::with_capacity_and_hasher(TABLE.len(), Default::default());
            for b in TABLE {
                // the first entry of a name is the one a linear search found
                m.entry(b.name).or_insert(b);
            }
            m
        })
        .get(name)
        .copied()
}
