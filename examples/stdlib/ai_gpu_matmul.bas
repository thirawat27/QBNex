' Matrix products on the CPU and on the GPU. Tensor_Device "auto" (the
' default) sends large products to the graphics card when there is one;
' "cpu" and "gpu" choose by hand. Results agree to float precision.
$CONSOLE:ONLY
'$IMPORT:'tensor'
DEFLNG A-Z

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
    Tensor_Device "cpu"
    t0# = TIMER(0.001)
    c1 = Tensor_MatMul(a, b)
    cpu# = (TIMER(0.001) - t0#) * 1000
    IF Tensor_HasGPU THEN
        Tensor_Device "gpu"
        c2 = Tensor_MatMul(a, b) ' the first call also uploads the kernel
        Tensor_Free c2
        t0# = TIMER(0.001)
        c2 = Tensor_MatMul(a, b)
        gpu# = (TIMER(0.001) - t0#) * 1000
        diff# = Tensor_Item#(Tensor_Max(Tensor_Abs(Tensor_Sub(c1, c2))))
        PRINT USING "  ####  #######.#  #######.#  ####.#x     #.######"; n; cpu#; gpu#; cpu# / gpu#; diff#
    ELSE
        PRINT USING "  ####  #######.#        -         -          -"; n; cpu#
    END IF
    Tensor_Release m
NEXT
Tensor_Device "auto"
