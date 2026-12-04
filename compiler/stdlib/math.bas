'===============================================================================
' QBNex Standard Library - math ('$IMPORT:'math')
'===============================================================================
'   Math_Min(a, b)  Math_Max(a, b)  Math_Clamp(x, low, high)
'   Math_Lerp(a, b, t)               a + (b - a) * t
'   Math_Radians(deg)  Math_Degrees(rad)  Math_Pi
'===============================================================================

' The smaller of a and b.
FUNCTION Math_Min# (libA AS DOUBLE, libB AS DOUBLE)
    IF libA <= libB THEN Math_Min# = libA ELSE Math_Min# = libB
END FUNCTION

' The larger of a and b.
FUNCTION Math_Max# (libA AS DOUBLE, libB AS DOUBLE)
    IF libA >= libB THEN Math_Max# = libA ELSE Math_Max# = libB
END FUNCTION

' x kept between low and high.
FUNCTION Math_Clamp# (libX AS DOUBLE, libLow AS DOUBLE, libHigh AS DOUBLE)
    IF libX < libLow THEN
        Math_Clamp# = libLow
    ELSEIF libX > libHigh THEN
        Math_Clamp# = libHigh
    ELSE
        Math_Clamp# = libX
    END IF
END FUNCTION

' The value at t (0 to 1) of the way from a to b.
FUNCTION Math_Lerp# (libA AS DOUBLE, libB AS DOUBLE, libT AS DOUBLE)
    Math_Lerp# = libA + (libB - libA) * libT
END FUNCTION

' 3.14159...
FUNCTION Math_Pi# ()
    Math_Pi# = 3.141592653589793#
END FUNCTION

' Degrees to radians.
FUNCTION Math_Radians# (libDegrees AS DOUBLE)
    Math_Radians# = libDegrees * 3.141592653589793# / 180#
END FUNCTION

' Radians to degrees.
FUNCTION Math_Degrees# (libRadians AS DOUBLE)
    Math_Degrees# = libRadians * 180# / 3.141592653589793#
END FUNCTION
