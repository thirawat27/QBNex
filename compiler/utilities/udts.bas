FUNCTION UdtByName& (t$)
    'the TYPE with the upper-case name t$ (MEM is _MEM after $NOPREFIX), 0 when there is none
    DIM i AS LONG, u AS STRING
    u = UdtPadded$(t$)
    FOR i = 1 TO lasttype
        IF udtxname(i) = u THEN UdtByName& = i: EXIT FUNCTION
    NEXT
    IF t$ = "MEM" AND qbnexprefix_set = 1 THEN u = "_MEM": UdtByName& = UdtByName&(u)
END FUNCTION

FUNCTION UdtPadded$ (t$)
    'a name as udtxname() and udtename() hold it (STRING * 256): a comparison with it ends at
    'the first other character, where RTRIM$ of the stored name reads all of it
    IF LEN(t$) < 256 THEN UdtPadded$ = t$ + SPACE$(256 - LEN(t$)) ELSE UdtPadded$ = t$
END FUNCTION

SUB increaseUDTArrays
    x = UBOUND(udtxname)
    REDIM _PRESERVE udtxname(x + 1000) AS STRING * 256
    REDIM _PRESERVE udtxcname(x + 1000) AS STRING * 256
    REDIM _PRESERVE udtxsize(x + 1000) AS LONG
    REDIM _PRESERVE udtxbytealign(x + 1000) AS INTEGER 'first element MUST be on a byte alignment & size is a multiple of 8
    REDIM _PRESERVE udtxnext(x + 1000) AS LONG
    REDIM _PRESERVE udtxvariable(x + 1000) AS INTEGER 'true if the udt contains variable length elements
    'elements
    REDIM _PRESERVE udtename(x + 1000) AS STRING * 256
    REDIM _PRESERVE udtecname(x + 1000) AS STRING * 256
    REDIM _PRESERVE udtebytealign(x + 1000) AS INTEGER
    REDIM _PRESERVE udtesize(x + 1000) AS LONG
    REDIM _PRESERVE udtetype(x + 1000) AS LONG
    REDIM _PRESERVE udtetypesize(x + 1000) AS LONG
    REDIM _PRESERVE udtearrayelements(x + 1000) AS LONG
    REDIM _PRESERVE udtenext(x + 1000) AS LONG
END SUB
