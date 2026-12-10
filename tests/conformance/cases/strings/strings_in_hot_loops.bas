' string work of loops that run as native code: comparing and swapping elements, appending,
' parts of strings, and the errors of all of these
DIM a(40) AS STRING, r AS LONG, i AS LONG, j AS LONG, s AS STRING, t AS STRING, e AS LONG
DIM SHARED log$
FOR r = 1 TO 60
    FOR i = 0 TO 40: a(i) = HEX$((i * 7919 + r * 104729) MOD 65521): NEXT
    Sort a(), 0, 40
    FOR i = 1 TO 40: IF a(i) < a(i - 1) THEN e = e + 1
    NEXT
NEXT
PRINT "unsorted"; e; a(0); " "; a(40)
FOR r = 1 TO 500
    i = r MOD 41: j = (r * 7) MOD 41
    IF a(i) = a(j) THEN e = e + 1
    IF "8" > a(i) THEN e = e + 100
    IF a(i) >= "8" THEN e = e + 10000
    t = a(i): IF t <> a(j) THEN e = e + 1000000
    t = a(i): IF t = t THEN SWAP a(i), a(j)
    IF a(j) <> t THEN PRINT "swap"
NEXT
PRINT e; t
s = ""
FOR r = 1 TO 600
    s = s + CHR$(65 + r MOD 26)
    IF LEN(s) > 40 THEN s = MID$(s, 5, 30) + RIGHT$(s, 2) + LEFT$(s, 3)
    IF INSTR(s, "XYZ") THEN e = e + INSTR(5, s, "Z")
    e = e + ASC(s) + ASC(RIGHT$(s, 1))
    s = s
    t = MID$(s, r MOD 50): t = LEFT$(t, -1) + MID$(t, 0, 4) + RIGHT$(t, 99)
    Note t
NEXT
PRINT s; e; t; LEN(log$)
ON ERROR GOTO bad
FOR r = 1 TO 400
    s = a(r MOD 45)
    a(r MOD 43) = s
    IF a(r MOD 44) < "5" THEN e = e + 1
    SWAP a(r MOD 42), a(r MOD 46)
    t = CHR$(r - 10)
    i = ASC(MID$("", r))
NEXT
PRINT e; n9; n5; t = CHR$(255); LEN(s)
ERASE a
SYSTEM
bad:
IF ERR = 9 THEN n9 = n9 + 1 ELSE IF ERR = 5 THEN n5 = n5 + 1 ELSE PRINT ERR
RESUME NEXT

SUB Note (x AS STRING)
    log$ = log$ + LEFT$(x, 1)
    IF LEN(log$) > 100 THEN log$ = MID$(log$, 50)
END SUB

SUB Sort (a() AS STRING, lo AS LONG, hi AS LONG)
    DIM i AS LONG, j AS LONG, p AS STRING
    i = lo: j = hi: p = a((lo + hi) \ 2)
    DO
        DO WHILE a(i) < p: i = i + 1: LOOP
        DO WHILE a(j) > p: j = j - 1: LOOP
        IF i <= j THEN SWAP a(i), a(j): i = i + 1: j = j - 1
    LOOP WHILE i <= j
    IF lo < j THEN Sort a(), lo, j
    IF i < hi THEN Sort a(), i, hi
END SUB