$CONSOLE:ONLY
' _MEMELEMENT(x): a block over one variable or one element; _MEMSOUND with the handle only
TYPE pair
    x AS LONG
    y AS INTEGER
END TYPE
DIM m AS _MEM, a%(3), s(2) AS STRING * 5, p(2) AS pair, d AS DOUBLE
a%(1) = 77: s(2) = "hello": p(1).x = 5
m = _MEMELEMENT(a%(1)): PRINT m.SIZE; m.ELEMENTSIZE; _MEMGET(m, m.OFFSET, INTEGER)
m = _MEMELEMENT(s(2)): PRINT m.SIZE; m.ELEMENTSIZE; " "; _MEMGET(m, m.OFFSET, STRING * 5)
m = _MEMELEMENT(p(1)): PRINT m.SIZE; _MEMGET(m, m.OFFSET, LONG)
m = _MEMELEMENT(d): PRINT m.SIZE; m.ELEMENTSIZE
m = _MEMSOUND(1): PRINT m.SIZE
SYSTEM
