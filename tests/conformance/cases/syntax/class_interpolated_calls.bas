$CONSOLE:ONLY
'$IMPORT:'oop.class'
CLASS P
    Nm AS STRING
    METHOD Hi (OPTIONAL w AS STRING = "Hi") AS STRING
        Hi = $"{w} {ME.Nm}"
    END METHOD
    METHOD Twice () AS STRING
        Twice = $"{ME.Hi}/{ME.Hi("Yo")}"
    END METHOD
END CLASS
CLASS Q EXTENDS P
    METHOD Hi (OPTIONAL w AS STRING = "Hi") AS STRING
        Hi = $"<{SUPER.Hi(w)}>"
    END METHOD
END CLASS
DIM p AS P, q AS Q
p = NEW P: p.Nm = "a": q = NEW Q: q.Nm = "b"
PRINT $"{p.Hi} {p.Hi("Hey")} {p.Twice}"
PRINT $"{q.Hi} {q.Twice} {q IS P} {p = q}"
p = q: PRINT p.Hi; $" {p.Nm}"
SYSTEM
