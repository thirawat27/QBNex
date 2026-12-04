$CONSOLE:ONLY
' Word frequency: collections (List, Dict, Set) and strings.
' Counts the words of a text, lists the most common ones as a bar chart and
' shows which words appear in only one of two paragraphs.
'$IMPORT:'collections'
'$IMPORT:'strings'

one$ = "The quick brown fox jumps over the lazy dog. The dog sleeps, the fox runs."
two$ = "A lazy afternoon: the cat sleeps and the dog dreams of the quick fox."

DIM counts AS Dict
DIM words AS List
DIM inOne AS Set, inTwo AS Set
SplitWords one$, words
FOR i = 0 TO words.Count - 1
    w$ = words.Get(i)
    counts.Set w$, STR$(VAL(counts.Get(w$, "0")) + 1)
    inOne.Add w$
NEXT
SplitWords two$, words
FOR i = 0 TO words.Count - 1
    w$ = words.Get(i)
    counts.Set w$, STR$(VAL(counts.Get(w$, "0")) + 1)
    inTwo.Add w$
NEXT

' Sort by count: build "count|word" keys padded so a byte sort orders them.
DIM ranked AS List
FOR i = 0 TO counts.Count - 1
    ranked.Add Str_PadLeft(LTRIM$(counts.Value(i)), 4, "0") + "|" + counts.Key(i)
NEXT
ranked.Sort -1

PRINT "Distinct words:"; counts.Count
PRINT
PRINT "Top words"
PRINT Str_Repeat("-", 30)
FOR i = 0 TO 5
    item$ = ranked.Get(i)
    n = VAL(LEFT$(item$, 4))
    PRINT Str_PadRight(MID$(item$, 6), 10); Str_PadLeft(LTRIM$(STR$(n)), 3); " "; Str_Repeat("#", n * 3)
NEXT

DIM only AS List
FOR i = 0 TO counts.Count - 1
    k$ = counts.Key(i)
    IF inOne.Has(k$) AND NOT inTwo.Has(k$) THEN only.Add k$
NEXT
only.Sort
PRINT
PRINT "Only in the first paragraph: "; only.Join(", ")
only.Clear
FOR i = 0 TO counts.Count - 1
    k$ = counts.Key(i)
    IF inTwo.Has(k$) AND NOT inOne.Has(k$) THEN only.Add k$
NEXT
only.Sort
PRINT "Only in the second paragraph: "; only.Join(", ")

' A stack and a queue are a List with Pop.
DIM stack AS List
stack.Split "first second third", " "
PRINT
PRINT "Stack pops: ";
DO WHILE stack.Count > 0: PRINT stack.Pop; " ";: LOOP
PRINT
stack.Split "first second third", " "
PRINT "Queue pops: ";
DO WHILE stack.Count > 0: PRINT stack.Pop(0); " ";: LOOP
PRINT
SYSTEM

' Lower-case words: every character that is not a letter separates words.
SUB SplitWords (text AS STRING, dest AS List)
    clean$ = LCASE$(text)
    FOR p = 1 TO LEN(clean$)
        c$ = MID$(clean$, p, 1)
        IF c$ < "a" OR c$ > "z" THEN MID$(clean$, p, 1) = " "
    NEXT
    dest.Clear
    DIM parts AS List
    parts.Split Str_Trim(clean$), " "
    FOR p = 0 TO parts.Count - 1
        IF parts.Get(p) <> "" THEN dest.Add parts.Get(p)
    NEXT
END SUB
