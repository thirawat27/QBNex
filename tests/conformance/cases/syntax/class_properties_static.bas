$CONSOLE:ONLY
'$IMPORT:'oop.class'
CLASS Account
    owner AS STRING
    amount AS DOUBLE
    STATIC count AS LONG
    STATIC rate AS DOUBLE = 0.5
    CONSTRUCTOR (who AS STRING, OPTIONAL start AS DOUBLE = 10)
        ME.owner = who
        ME.amount = start
        Account.count = Account.count + 1
    END CONSTRUCTOR
    PROPERTY GET Balance AS DOUBLE
        Balance = ME.amount
    END PROPERTY
    PROPERTY SET Balance (v AS DOUBLE)
        IF v < 0 THEN EXIT PROPERTY
        ME.amount = v
    END PROPERTY
    PROPERTY Interest AS DOUBLE
        Interest = ME.amount * Account.rate
    END PROPERTY
    STATIC FUNCTION Create (who AS STRING) AS Account
        Create = NEW Account(who, 99)
    END FUNCTION
    STATIC SUB Hello
        PRINT "hello from the class"; Account.count
    END SUB
    METHOD Me2 () AS Account
        Me2 = ME
    END METHOD
    METHOD Add (v AS DOUBLE) AS Account
        ME.amount = ME.amount + v
        Add = ME
    END METHOD
END CLASS
CLASS Savings EXTENDS Account
    PROPERTY GET Balance AS DOUBLE
        Balance = SUPER.Balance + 1000
    END PROPERTY
END CLASS
CLASS Bank
    main AS Account
    CONSTRUCTOR
        ME.main = NEW Account("bank")
    END CONSTRUCTOR
END CLASS
TYPE Plain
    a AS LONG
    b AS STRING
END TYPE
DIM a AS Account, b AS Account
a = NEW Account("Ann")
PRINT a.Balance; a.Interest; Account.count
a.Balance = 50
a.Balance = -1
PRINT a.Balance
a.Balance = a.Balance * 2: PRINT a.Balance
b = Account.Create("Bob")
Account.Hello
PRINT b.owner; b.Balance; b.Me2.Me2.owner; b.Me2 IS b
PRINT b.Add(1).Add(2).Balance
b.Add 5
b.Add(5).Add 6
PRINT b.Balance
DIM s AS Savings
s = NEW Savings("Sue", 5)
PRINT s.Balance; s.Interest; Savings.count
a = s
PRINT a.Balance; a.Me2.Balance
a.Balance = 7
PRINT s.amount
DIM k AS Bank
k = NEW Bank
k.main.Balance = 77
PRINT k.main.Balance; k.main.owner
k.main = a
PRINT k.main.owner; k.main.Balance
DIM x AS NEW Account("inline", 3), y AS Account = x
PRINT x IS y; y.owner
SwapThem a, b
PRINT a.owner; b.owner
SWAP a, b
PRINT a.owner; b.owner
Rebind a
PRINT a.owner
Mutate a
PRINT a.owner
PRINT a.owner
IF a IS NOTHING THEN PRINT "none" ELSE PRINT "some"
DIM z AS Account
z.owner = "auto"
PRINT z.owner; z.amount; z IS NOTHING
DIM arr(2) AS Account
arr(0) = z
REDIM _PRESERVE dyn(1) AS Account
dyn(1) = z
REDIM _PRESERVE dyn(5) AS Account
PRINT arr(0).owner; dyn(1).owner; dyn(5) IS NOTHING; dyn(1) IS arr(0)
SYSTEM
SUB SwapThem (p AS Account, q AS Account)
    SWAP p, q
END SUB
SUB Rebind (p AS Account)
    p = NEW Account("other")
END SUB
SUB Mutate (p AS Account)
    p.owner = "mutated"
END SUB
