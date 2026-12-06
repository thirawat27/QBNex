' Two interleaved spirals: a straight line cannot separate them, a small
' neural network can. Trains an MLP with Adam, then draws what it learned
' as a map of the plane in text.
$CONSOLE:ONLY
'$IMPORT:'nn'
DEFLNG A-Z

CONST PER_CLASS = 200
Tensor_Seed 42
PRINT "Computing on: "; Tensor_DeviceName$
PRINT

' the data: two arms of points with a little noise
DIM pts(0 TO PER_CLASS * 4 - 1) AS SINGLE, label(0 TO PER_CLASS * 2 - 1) AS SINGLE
FOR c = 0 TO 1
    FOR i = 0 TO PER_CLASS - 1
        r! = i / PER_CLASS * 5
        a! = 1.75 * i / PER_CLASS * 6.2832 + c * 3.1416
        k = c * PER_CLASS + i
        pts(k * 2) = r! * COS(a!) + RND * 0.3
        pts(k * 2 + 1) = r! * SIN(a!) + RND * 0.3
        label(k) = c
    NEXT
NEXT
x = Tensor_FromSingles(pts(), STR$(PER_CLASS * 2) + ", 2")
y = Tensor_FromSingles(label())

net = NN_Model
NN_Linear net, 2, 64
NN_ReLU net
NN_Linear net, 64, 64
NN_ReLU net
NN_Linear net, 64, 2
PRINT NN_Summary$(net)

opt = NN_Optimizer(net, "adam", 0.01)
loss# = NN_Fit#(net, opt, x, y, "cross_entropy", 150, 32, 0)
PRINT USING "after 150 epochs: loss #.####, accuracy ###.#%"; loss#; NN_Evaluate#(net, x, y) * 100
PRINT

' the decision map: every character is a point of the plane
CONST GRID_W = 60, GRID_H = 24
DIM grid(0 TO GRID_W * GRID_H * 2 - 1) AS SINGLE
FOR row = 0 TO GRID_H - 1
    FOR col = 0 TO GRID_W - 1
        k = row * GRID_W + col
        grid(k * 2) = -6 + 12 * col / (GRID_W - 1)
        grid(k * 2 + 1) = 6 - 12 * row / (GRID_H - 1)
    NEXT
NEXT
g = Tensor_FromSingles(grid(), STR$(GRID_W * GRID_H) + ", 2")
DIM answer() AS SINGLE
Tensor_ToSingles NN_Classify(net, g), answer()
FOR row = 0 TO GRID_H - 1
    line$ = ""
    FOR col = 0 TO GRID_W - 1
        IF answer(row * GRID_W + col) = 0 THEN line$ = line$ + "." ELSE line$ = line$ + "#"
    NEXT
    PRINT line$
NEXT
