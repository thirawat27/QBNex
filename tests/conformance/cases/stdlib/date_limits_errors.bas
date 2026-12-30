$CONSOLE:ONLY
'$IMPORT:'datetime'
' The last day of 9999 ("no end date"), a pattern with minutes and no hours, and the
' error of a part of no valid time.
t# = Date_Make#(9999, 12, 31)
PRINT Date_IsValid&(t#); Date_Iso$(t#); " "; Date_Format$(t#, "%d/%m/%Y %A %z"); Date_Year&(t#); Date_Parse#("9999-12-31") = t#
PRINT Date_Iso$(Date_Parse#("9999-12-31T23:59:59.999Z")); " "; Date_DiffDays#(t#, Date_Make#(9999, 12, 1))
PRINT "["; Date_Iso$(Date_AddDays#(t#, 1)); "] "; LastError$
PRINT Date_Iso$(Date_Parse#("05/03/2024 30", "%d/%m/%Y %M")); " "; Date_Iso$(Date_Parse#("05/03/2024 14", "%d/%m/%Y %H"))
y& = Date_Year&(1D300): PRINT y&; LastError$
y& = Date_Year&(t#): PRINT y&; "["; LastError$; "]"
o& = Date_Offset&(1D300): PRINT o&; LastError$
' a year before 0 has a sign and six digits, and is read back; %s before 1970 is the second
' the time lies in
t# = Date_Make#(-1, 2, 3)
PRINT Date_Iso$(t#); Date_Parse#(Date_Iso$(t#)) = t#; " "; Date_Iso$(Date_Make#(-9999, 1, 1)); " "; Date_Iso$(Date_Make#(33, 4, 5))
PRINT Date_Format$(-1500, "%s %S %3f %%s"); " "; Date_Format$(1500, "%s"); " "; Date_Format$(-2000, "[%s]")
SYSTEM
