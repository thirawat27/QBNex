'reads keys with INKEY$, the mouse, then INPUT, then a deep recursion
SCREEN _NEWIMAGE(320, 200, 32)
DIM got$, k$, n AS LONG
DO
    k$ = INKEY$
    IF k$ <> "" THEN got$ = got$ + k$
    WHILE _MOUSEINPUT
        IF _MOUSEBUTTON(1) THEN got$ = got$ + "[" + LTRIM$(STR$(_MOUSEX)) + "," + LTRIM$(STR$(_MOUSEY)) + "]"
    WEND
    n = n + 1
    IF INSTR(got$, "q") THEN EXIT DO
    IF n MOD 2 THEN _LIMIT 60
LOOP
INPUT "name"; a$
t# = TIMER(.001)
FOR i = 1 TO 60: _LIMIT 60: _DISPLAY: NEXT
e# = TIMER(.001) - t#
OPEN "result.txt" FOR OUTPUT AS #1
PRINT #1, got$; "|"; a$; "|"; deep&(5000); "|"; INT(e# * 10)
CLOSE #1
SYSTEM 7
FUNCTION deep& (n AS LONG)
    IF n = 0 THEN deep& = 0 ELSE deep& = 1 + deep&(n - 1)
END FUNCTION
