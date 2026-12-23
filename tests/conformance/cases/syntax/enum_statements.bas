$CONSOLE:ONLY
' ENUM members on one line, apart by colons or commas
ENUM
    A = 1: B
    C, D = 7: E
END ENUM
ENUM Color: Red: Green: END ENUM
X: ENUM: F: G = 5: END ENUM
PRINT A; B; C; D; E; Red; Green; F; G
SYSTEM
