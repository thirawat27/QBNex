' tensor: creation, broadcasting, reductions, shapes, autograd and errors.
' Runs on the CPU so the output is the same on every host.
$CONSOLE:ONLY
'$IMPORT:'tensor'
DEFLNG A-Z
Tensor_Device "cpu"
Tensor_Seed 1
a = Tensor_From("[[1, 2, 3], [4, 5, 6]]")
PRINT Tensor_Shape$(a); Tensor_NDim(a); Tensor_Size&&(a); Tensor_Dim&&(a, -1)
Tensor_Print Tensor_Add(a, Tensor_From("[10, 20, 30]"))
Tensor_Print Tensor_MatMul(a, Tensor_Transpose(a))
Tensor_Print Tensor_Sum(a, 0)
Tensor_Print Tensor_Mean(a, 1, -1)
PRINT Tensor_Total#(a); Tensor_Average#(a); Tensor_Item#(Tensor_Max(a)); Tensor_Item#(Tensor_ArgMax(a))
Tensor_Print Tensor_Column(a, -1)
Tensor_Print Tensor_Row(a, 0)
Tensor_Print Tensor_Reshape(a, "3, -1")
Tensor_Print Tensor_Slice(Tensor_Arange(0, 10), 0, 1, 9, 3)
Tensor_Print Tensor_Select(a, 1, Tensor_From("[2, 0]"))
Tensor_Print Tensor_Concat(Tensor_List$(a, a), 0)
PRINT Tensor_Shape$(Tensor_Stack(Tensor_List$(a, a, a), 1))
Tensor_Print Tensor_CompareS(a, ">", 3)
Tensor_Print Tensor_Where(Tensor_CompareS(a, ">", 3), a, Tensor_Neg(a))
Tensor_Print Tensor_OneHot(Tensor_From("[0, 2, 1]"), 3)
Tensor_Print Tensor_CumSum(Tensor_From("[1, 2, 3, 4]"))
Tensor_Print Tensor_Eye(2)
Tensor_Print Tensor_Linspace(0, 1, 5)
PRINT USING "softmax #.#### #.#### #.####"; Tensor_At#(Tensor_Softmax(Tensor_From("[1, 2, 3]")), 0); Tensor_At#(Tensor_Softmax(Tensor_From("[1, 2, 3]")), 1); Tensor_At#(Tensor_Softmax(Tensor_From("[1, 2, 3]")), 2)

' values to and from BASIC arrays
DIM v(1 TO 6) AS SINGLE
FOR i = 1 TO 6: v(i) = i / 2: NEXT
t = Tensor_FromSingles(v(), "3, 2")
Tensor_Print t
DIM back() AS DOUBLE
Tensor_ToDoubles Tensor_MulS(t, 2), back()
PRINT LBOUND(back); UBOUND(back); back(0); back(5)
Tensor_Set t, "2, 1", -1
PRINT Tensor_Get#(t, "2, 1"); Tensor_At#(t, 5)

' gradients: d/dw sum((w x - y)^2)
w = Tensor_From("[0.5, -1]")
Tensor_RequiresGrad w
x = Tensor_From("[[1, 2], [3, 4]]")
y = Tensor_From("[1, 0]")
r = Tensor_Sub(Tensor_MatMul(x, w), y)
loss = Tensor_Sum(Tensor_Mul(r, r))
PRINT "loss"; Tensor_Item#(loss)
Tensor_Backward loss
Tensor_Print Tensor_Grad(w)

' a mark frees everything made after it
before = Tensor_Count
m = Tensor_Mark
FOR i = 1 TO 50: z = Tensor_Randn("4, 4"): NEXT
Tensor_Release m
PRINT "freed"; Tensor_Count = before

' errors: strict stops the program, lenient returns 0 and sets LastError
Tensor_Strict 0
bad = Tensor_MatMul(a, a)
PRINT bad; LastError$
bad = Tensor_Reshape(a, "4, 4")
PRINT bad; LastError$
bad = Tensor_From("[[1, 2], [3]]")
PRINT bad; LastError$
