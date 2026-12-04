$CONSOLE:ONLY
' Calendar: datetime. Prints a month with ISO week numbers, counts days to
' an event, parses dates in several formats and shows the local time zone.
'   calendar_datetime 2025 4   prints April 2025
'$IMPORT:'datetime'
'$IMPORT:'strings'
'$IMPORT:'sys'

y = 2025: m = 2
IF Sys_ArgCount >= 2 THEN y = VAL(Sys_Arg(1)): m = VAL(Sys_Arg(2))
first# = Date_Make(y, m, 1)
PRINT Str_PadLeft(Date_Format(first#, "%B %Y"), 22)
PRINT " Wk  Mo Tu We Th Fr Sa Su"
d# = Date_AddDays(first#, -((Date_Weekday(first#) + 6) MOD 7))   ' back to Monday
DO
    PRINT USING " ## "; Date_IsoWeek(d#);
    FOR c = 1 TO 7
        IF Date_Month(d#) = m THEN PRINT USING " ##"; Date_Day(d#); ELSE PRINT "   ";
        d# = Date_AddDays(d#, 1)
    NEXT
    PRINT
LOOP WHILE Date_Month(d#) = m

' Days between dates.
PRINT
start# = Date_Make(2025, 1, 1)
DIM events(1 TO 3) AS STRING
events(1) = "2025-04-13|Songkran"
events(2) = "2025-12-25|Christmas"
events(3) = "2026-01-01|New Year"
FOR i = 1 TO 3
    p = INSTR(events(i), "|")
    t# = Date_Parse(LEFT$(events(i), p - 1))
    PRINT Str_PadRight(MID$(events(i), p + 1), 10); Date_Format(t#, "%a %d %b %Y"); "  day"; Date_YearDay(t#); ","; Date_DiffDays(t#, start#); "days after 1 Jan 2025"
NEXT

' Other formats.
PRINT
t# = Date_Parse("13/04/2025 08:30", "%d/%m/%Y %H:%M")
PRINT "Parsed: "; Date_Iso(t#); "  ("; Date_Format(t#, "%I:%M %p, %A"); ")"
t# = Date_Parse("2025-04-13T08:30:00+07:00")
PRINT "With offset +07:00 is "; Date_Format(t#, "%T"); " UTC, Unix time "; Date_Format(t#, "%s")
t# = Date_Make(2025, 4, 13, 23, 59, 59, 999)
PRINT "Milliseconds kept: "; Date_Iso(t#); "  one ms later: "; Date_Iso(t# + 1)
bad# = Date_Parse("2025-02-30")
PRINT "2025-02-30 is valid?"; Date_IsValid(bad#); " ["; LastError; "]"

' Now, in UTC and in this computer's zone.
now# = Date_Now
PRINT
PRINT "Now (UTC):   "; Date_Format(now#, "%F %T")
PRINT "Now (local): "; Date_Format(now#, "%F %T %:z", -1); "  offset"; Date_Offset(now#) / 3600; "h"
SYSTEM
