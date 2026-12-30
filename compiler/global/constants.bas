'String SPacer/delimiter constants
'sp is used as the primary string spacer
'sp3 is used when further delimitation is required
DIM SHARED sp AS STRING * 1, sp3 AS STRING * 1
sp = CHR$(13): sp3 = CHR$(26)

'ASCII codes
CONST ASC_BACKSLASH = 92
CONST ASC_FORWARDSLASH = 47
CONST ASC_FULLSTOP = 46
CONST ASC_COLON = 58

'the digits of numbers
CONST DECIMAL_DIGITS = "0123456789"
CONST HEX_DIGITS = "0123456789ABCDEF"

'the longest name of a variable, SUB, TYPE... (QBasic and QB64 stop at 40). The variables of
'a library module have nine characters more as the compiler reads them (QBNexLib_, imports.bas)
CONST NAME_MAX = 100

'the most dimensions of an array
CONST IR_MAX_DIMS = 64

DIM SHARED CRLF AS STRING: CRLF = CHR$(13) + CHR$(10) 'carriage return+line feed
