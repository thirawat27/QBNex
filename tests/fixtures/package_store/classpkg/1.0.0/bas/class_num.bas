'$IMPORT:'oop.class'

CLASS Num
    v AS LONG
    SUB Grow (k AS LONG)
        DIM t AS LONG
        t = k
        ME.v = ME.v + t
    END SUB
    METHOD Sub (other AS Num) AS Num
        Sub = MakeNum(ME.v - other.v)
    END METHOD
    METHOD Function (num AS Num) AS LONG
        Function = ME.v * num.v
    END METHOD
    METHOD Text (method AS LONG) AS STRING
        Text = $"{ME.v} and {method}"
    END METHOD
END CLASS

CONST numStart = 9

FUNCTION MakeNum (n AS LONG) AS Num
    DIM num AS NEW Num
    num.v = n
    MakeNum = num
END FUNCTION

FUNCTION TotalOf (n AS LONG) AS LONG
    DIM q(1 TO 2) AS LONG, t AS LONG
    q(1) = n: q(2) = 1
    FOR EACH e IN q
        t = t + e
    NEXT
    TotalOf = t
END FUNCTION

FUNCTION SayNum (n AS LONG) AS STRING
    DIM try AS LONG
    TRY
        try = n
        ERROR 5
    CATCH
        SayNum = $"n is {try}"
    END TRY
END FUNCTION

' behind a FUNCTION, and used by the program only through MakeBig
CLASS BigNum EXTENDS Num
    SUB Grow (k AS LONG)
        SUPER.Grow k * 10
    END SUB
END CLASS

FUNCTION MakeBig AS Num
    MakeBig = NEW BigNum
END FUNCTION
