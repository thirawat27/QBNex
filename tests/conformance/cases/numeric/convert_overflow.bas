$CONSOLE:ONLY
' CINT, CLNG, CSNG, CDBL, HEX$, OCT$ and _BIN$ of a value outside their range: Overflow (error 6).
ON ERROR GOTO failed
d# = 32767.4: PRINT CINT(d#); : d# = -32768.5: PRINT CINT(d#)
d# = 32767.5: n = 1: PRINT CINT(d#)
d# = -32768.6: n = 2: PRINT CINT(d#)
l& = 32768: n = 3: PRINT CINT(l&)
l& = -32769: n = 4: PRINT CINT(l&)
u~% = 32768: n = 5: PRINT CINT(u~%)
q&& = 5000000000: n = 6: PRINT CLNG(q&&)
u~&& = 18446744073709551615~&&: n = 7: PRINT CLNG(u~&&)
v~& = 2147483648~&: n = 8: PRINT CLNG(v~&)
d# = 2147483647.4#: PRINT CLNG(d#); : d# = -2147483648.5#: PRINT CLNG(d#)
d# = 2147483647.5#: n = 9: PRINT CLNG(d#)
s! = 3E+09: n = 10: PRINT CLNG(s!)
f## = 32768: n = 11: PRINT CINT(f##)
d# = 3.5D+38: n = 12: PRINT CSNG(d#)
d# = -3.4D+38: PRINT CSNG(d#)
f## = 1.7D+308: f## = f## * 2: n = 13: PRINT CDBL(f##)
d# = 1D+19: n = 14: PRINT HEX$(d#)
d# = -1D+19: n = 15: PRINT OCT$(d#)
s! = 1E+19: n = 16: PRINT _BIN$(s!)
' in range
b%% = -5: i% = -300: PRINT CINT(b%%); CLNG(i%); CINT(-1 = -1); CLNG(b%%); CSNG(i%); CDBL(1.5!); HEX$(255.4#)
' the largest SINGLE and DOUBLE fit, and what rounds to them; halfway to the next one does not
s! = _CV(SINGLE, MKL$(&H7F7FFFFF)): d# = s!: PRINT CSNG(d#) = s!; CSNG(-d#) = -s!
d# = 3.4028235677973364D+38: PRINT CSNG(d#) = s!
d# = 3.4028235677973366D+38: n = 21: PRINT CSNG(d#)
d# = -d#: n = 22: PRINT CSNG(d#)
d# = _CV(DOUBLE, STRING$(6, 255) + CHR$(239) + CHR$(127)): f## = d#: PRINT CDBL(f##) = d#; CDBL(-f##) = -d#
h## = 2: FOR i = 1 TO 969: h## = h## * 2: NEXT 'half the distance to the next one
n = 23: PRINT CDBL(f## + h##)
f## = -f## - h##: n = 24: PRINT CDBL(f##)
f## = 9223372036854775807: PRINT HEX$(f##)
f## = f## + .5: n = 25: PRINT HEX$(f##)
' an assignment to an integer variable wraps as before
l& = 70000: i% = l&: PRINT i%
' in an expression, with RESUME at the statement
x# = 40000: y = 1
n = 17: y = CINT(x#) + 1
PRINT y; x#
SYSTEM
failed:
PRINT "error"; ERR; n
IF n = 17 THEN x# = 20: n = 18: RESUME
RESUME NEXT
