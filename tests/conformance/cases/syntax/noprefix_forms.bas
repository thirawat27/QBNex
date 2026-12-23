$NOPREFIX
$CONSOLE:ONLY
' under $NOPREFIX a command may be written with its _ and without it
TYPE rec
    n AS LONG
    s AS STRING * 4
END TYPE
DIM m AS MEM, r AS rec, v AS LONG, o AS OFFSET
PRINT IIF(1, "a", "b"); IIF(0, 1, 2); _IIF(1, 3, 4); TOSTR$(5.5); TOSTR$("t"); _TOSTR$(7)
PRINT LEN(CWD$) > 0; LEN(_CWD$) > 0; TRIM$("  a "); BIN$(5); ROUND(2.6); CEIL(1.2)
PRINT STRCMP("a", "b"); INSTRREV("abab", "a"); FILEEXISTS("no such file"); DIREXISTS(".")
PRINT CV(LONG, MK$(LONG, 70000)); INFLATE$(DEFLATE$("packed"))
' these MEM statements were left out of the program without a word
m = MEMNEW(16)
MEMFILL m, m.OFFSET, 16, 1 AS BYTE
MEMPUT m, m.OFFSET + 4, -7 AS LONG
MEMGET m, m.OFFSET + 4, v
PRINT v; MEMGET(m, m.OFFSET, LONG); MEMGET(m, m.OFFSET + 4, LONG); MEMEXISTS(m)
_MEMPUT m, m.OFFSET, 9 AS LONG
PRINT _MEMGET(m, m.OFFSET, LONG)
MEMFREE m
PRINT MEMEXISTS(m)
m = MEM(r)
MEMPUT m, m.OFFSET, 12 AS LONG
r.s = "wxyz"
PRINT r.n; MEMGET(m, m.OFFSET + 4, STRING * 4)
o = OFFSET(v)
PRINT o <> 0; o = _OFFSET(v)
DELAY .01
LIMIT 1000
SYSTEM
