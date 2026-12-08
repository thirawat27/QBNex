$CONSOLE:ONLY
' A FUNCTION may share its name with a statement (NAME, CLOSE, SWAP, ERASE,
' INTERRUPT): assigning its result inside the body is an assignment, not that
' statement.
PRINT Name(4); Close(5); Swap(6); Erase(7); Interrupt(8)
OPEN "fnstmt_a.txt" FOR OUTPUT AS #1: PRINT #1, "x": CLOSE #1
IF _FILEEXISTS("fnstmt_b.txt") THEN KILL "fnstmt_b.txt"
NAME "fnstmt_a.txt" AS "fnstmt_b.txt"
PRINT _FILEEXISTS("fnstmt_a.txt"); _FILEEXISTS("fnstmt_b.txt")
KILL "fnstmt_b.txt"

FUNCTION Name (arg)
    Name = arg * 10
END FUNCTION

FUNCTION Close (arg)
    Close = arg + 1
END FUNCTION

FUNCTION Swap (arg)
    Swap = arg - 1
END FUNCTION

FUNCTION Erase (arg)
    Erase = arg * 2
END FUNCTION

FUNCTION Interrupt (arg)
    Interrupt = arg * 3
END FUNCTION
