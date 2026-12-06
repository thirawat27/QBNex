' Matrix products on the CPU and on the GPU. Tensor_Device "auto" (the
' default) sends large products to the graphics card when there is one;
' "cpu" and "gpu" choose by hand. Results agree to float precision.
$CONSOLE:ONLY
'$IMPORT:'tensor'
DEFLNG A-Z
DECLARE FUNCTION TimeMs# (a AS LONG, b AS LONG)

Tensor_Seed 1
PRINT "GPU: ";
IF Tensor_HasGPU THEN PRINT Tensor_DeviceName$ ELSE PRINT "none (everything runs on the CPU)"
PRINT
PRINT "  size      CPU ms     GPU ms   speed-up   max difference"
FOR p = 8 TO 11
    n = 2 ^ p
    m = Tensor_Mark
    a = Tensor_Randn(STR$(n) + "," + STR$(n))
    b = Tensor_Randn(STR$(n) + "," + STR$(n))
    ' a product runs where its inputs live
    ac = Tensor_To(a, "cpu"): bc = Tensor_To(b, "cpu")
    cpu# = TimeMs#(ac, bc)
    c1 = Tensor_MatMul(ac, bc)
    IF Tensor_HasGPU THEN
        ag = Tensor_To(a, "gpu"): bg = Tensor_To(b, "gpu")
        c2 = Tensor_MatMul(ag, bg) ' the first call also compiles the kernel
        gpu# = TimeMs#(ag, bg)
        diff# = Tensor_Item#(Tensor_Max(Tensor_Abs(Tensor_Sub(c1, Tensor_To(c2, "cpu")))))
        PRINT USING "  ####  #######.##  #######.##  ####.#x     #.######"; n; cpu#; gpu#; cpu# / gpu#; diff#
    ELSE
        PRINT USING "  ####  #######.##        -         -          -"; n; cpu#
    END IF
    Tensor_Release m
NEXT
Tensor_Device "auto"

' Milliseconds per product: repeated until a quarter second has passed, because
' the clock ticks too coarsely for one small product. Reading a value of the
' result waits for the GPU, which otherwise works in the background.
FUNCTION TimeMs# (a AS LONG, b AS LONG)
    reps = 0
    t0# = TIMER(0.001)
    DO
        c = Tensor_MatMul(a, b)
        v# = Tensor_Get#(c, "0, 0")
        Tensor_Free c
        reps = reps + 1
        el# = TIMER(0.001) - t0#
    LOOP UNTIL el# >= 0.25
    TimeMs# = el# * 1000 / reps
END FUNCTION
