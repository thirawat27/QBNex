'===============================================================================
' QBNex Standard Library - tensor ('$IMPORT:'tensor')
'===============================================================================
' N-dimensional arrays of numbers with automatic gradients, like NumPy and
' PyTorch. A tensor is a handle (a LONG). Shapes and indexes are text:
' "3, 4" or "(3, 4)"; -1 in a reshape means "the rest".
'
'   a = Tensor_From("[[1, 2], [3, 4]]")      b = Tensor_Randn("2, 2")
'   c = Tensor_MatMul(a, b)                   Tensor_Print c
'   PRINT Tensor_Shape$(c), Tensor_Get#(c, "0, 1"), Tensor_Item#(Tensor_Sum(c))
'
' Gradients: Tensor_RequiresGrad w, then every operation on w is recorded;
' Tensor_Backward loss fills Tensor_Grad(w). Neural networks are in 'nn',
' classic machine learning in 'ml', images in 'vision'.
'
' Memory: every call makes a new tensor. In a loop, take m = Tensor_Mark before
' and Tensor_Release m after: it frees what the loop made except tensors marked
' with Tensor_Keep (model weights are kept for you). Tensor_Free frees one.
'
' GPU: large matrix products and convolutions run on the GPU when one is
' available (Tensor_Device "auto", the default); "cpu" or "gpu" force one.
' Tensor_To(t, "gpu") and NN_To model, "gpu" keep the values, and whole
' training steps, on the GPU.
'
' Errors stop the program with the reason, like an exception in Python.
' Tensor_Strict 0 makes failed calls return 0 and set LastError instead.
' Native: not in the web build.
'===============================================================================

'$IMPORT:'core'

DECLARE DYNAMIC LIBRARY "qb_ai"
    FUNCTION qb_ml_result_len&& ()
    FUNCTION qb_ml_result_copy&& (BYVAL dst AS _OFFSET, BYVAL cap AS _INTEGER64)
    FUNCTION qb_ml_error_len&& ()
    FUNCTION qb_ml_error_copy&& (BYVAL dst AS _OFFSET, BYVAL cap AS _INTEGER64)
    FUNCTION qb_ml_handle& (BYVAL i AS LONG)
    FUNCTION qb_ml_count&& ()
    SUB qb_ml_seed (BYVAL seed AS _INTEGER64)
    FUNCTION qb_ml_device& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_device_name&& ()
    FUNCTION qb_ml_gpu_available& ()
    FUNCTION qb_ml_live& ()
    FUNCTION qb_ml_to& (BYVAL h AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_device_of&& (BYVAL h AS LONG)
    FUNCTION qb_ml_gpu_memory&& ()
    SUB qb_ml_gpu_empty_cache ()
    FUNCTION qb_ml_mark&& ()
    FUNCTION qb_ml_release& (BYVAL mark AS _INTEGER64)
    FUNCTION qb_ml_grad_enabled& (BYVAL flag AS LONG)
    FUNCTION qb_ml_tensor& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_make& (BYVAL kind AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL v AS DOUBLE)
    FUNCTION qb_ml_range& (BYVAL kind AS LONG, BYVAL a AS DOUBLE, BYVAL b AS DOUBLE, BYVAL c AS DOUBLE)
    FUNCTION qb_ml_randint& (BYVAL low AS _INTEGER64, BYVAL high AS _INTEGER64, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_from_memory& (BYVAL src AS _OFFSET, BYVAL count AS _INTEGER64, BYVAL size AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_to_memory&& (BYVAL h AS LONG, BYVAL dst AS _OFFSET, BYVAL count AS _INTEGER64, BYVAL size AS LONG)
    FUNCTION qb_ml_clone& (BYVAL h AS LONG)
    FUNCTION qb_ml_detach& (BYVAL h AS LONG)
    SUB qb_ml_free (BYVAL h AS LONG)
    FUNCTION qb_ml_keep& (BYVAL h AS LONG, BYVAL flag AS LONG)
    SUB qb_ml_reset ()
    FUNCTION qb_ml_shape&& (BYVAL h AS LONG)
    FUNCTION qb_ml_dim&& (BYVAL h AS LONG, BYVAL axis AS LONG)
    FUNCTION qb_ml_ndim& (BYVAL h AS LONG)
    FUNCTION qb_ml_numel&& (BYVAL h AS LONG)
    FUNCTION qb_ml_str&& (BYVAL h AS LONG)
    FUNCTION qb_ml_item# (BYVAL h AS LONG)
    FUNCTION qb_ml_get# (BYVAL h AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_set& (BYVAL h AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL v AS DOUBLE)
    FUNCTION qb_ml_at# (BYVAL h AS LONG, BYVAL i AS _INTEGER64)
    FUNCTION qb_ml_set_at& (BYVAL h AS LONG, BYVAL i AS _INTEGER64, BYVAL v AS DOUBLE)
    FUNCTION qb_ml_unary& (BYVAL h AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL a AS DOUBLE, BYVAL b AS DOUBLE)
    FUNCTION qb_ml_binary& (BYVAL a AS LONG, BYVAL b AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_scalar_op& (BYVAL h AS LONG, BYVAL v AS DOUBLE, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL reversed AS LONG)
    FUNCTION qb_ml_reduce& (BYVAL h AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL axis AS LONG, BYVAL keepdim AS LONG)
    FUNCTION qb_ml_reshape& (BYVAL h AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_permute& (BYVAL h AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_transpose& (BYVAL h AS LONG, BYVAL a AS LONG, BYVAL b AS LONG)
    FUNCTION qb_ml_axes& (BYVAL h AS LONG, BYVAL kind AS LONG, BYVAL axis AS LONG)
    FUNCTION qb_ml_slice& (BYVAL h AS LONG, BYVAL axis AS LONG, BYVAL first AS _INTEGER64, BYVAL last AS _INTEGER64, BYVAL stride AS _INTEGER64)
    FUNCTION qb_ml_select& (BYVAL h AS LONG, BYVAL axis AS LONG, BYVAL idx AS LONG)
    FUNCTION qb_ml_concat& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL axis AS LONG, BYVAL stack AS LONG)
    FUNCTION qb_ml_softmax& (BYVAL h AS LONG, BYVAL axis AS LONG, BYVAL lg AS LONG)
    FUNCTION qb_ml_where& (BYVAL c AS LONG, BYVAL a AS LONG, BYVAL b AS LONG)
    FUNCTION qb_ml_one_hot& (BYVAL h AS LONG, BYVAL classes AS LONG)
    FUNCTION qb_ml_requires_grad& (BYVAL h AS LONG, BYVAL flag AS LONG)
    FUNCTION qb_ml_backward& (BYVAL h AS LONG)
    FUNCTION qb_ml_grad& (BYVAL h AS LONG)
    FUNCTION qb_ml_zero_grad& (BYVAL h AS LONG)
    FUNCTION qb_ml_loss& (BYVAL pred AS LONG, BYVAL target AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_save& (BYVAL h AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_load& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL header AS LONG, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64)
    FUNCTION qb_ml_safetensors_names&& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_csv_header&& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
END DECLARE

CONST TENSOR_ALL = -1000

DIM SHARED MLx_Lenient AS LONG

' ---------------------------------------------------------------- plumbing

' Reads the message of the last native call into LastError; in strict mode
' (the default) a failed call stops the program with that message.
SUB MLx_Sync ()
    DIM n AS _INTEGER64, copied AS _INTEGER64, buffer AS STRING
    n = qb_ml_error_len&&
    IF n <= 0 THEN
        Core_SetError ""
        EXIT SUB
    END IF
    buffer = SPACE$(n)
    copied = qb_ml_error_copy&&(_OFFSET(buffer), n)
    Core_SetError LEFT$(buffer, copied)
    IF MLx_Lenient = 0 THEN
        PRINT
        PRINT "Tensor error: "; LEFT$(buffer, copied)
        ERROR 5
    END IF
END SUB

' The text result of the last native call that returned r.
FUNCTION MLx_Text$ (r AS _INTEGER64)
    DIM n AS _INTEGER64, copied AS _INTEGER64, buffer AS STRING
    MLx_Sync
    IF r < 0 THEN EXIT FUNCTION
    n = qb_ml_result_len&&
    IF n <= 0 THEN EXIT FUNCTION
    buffer = SPACE$(n)
    copied = qb_ml_result_copy&&(_OFFSET(buffer), n)
    MLx_Text$ = LEFT$(buffer, copied)
END FUNCTION

' A handle returned by a native call (checked for an error).
FUNCTION MLx_H& (h AS LONG)
    MLx_Sync
    MLx_H& = h
END FUNCTION

FUNCTION MLx_Num# (v AS DOUBLE)
    MLx_Sync
    MLx_Num# = v
END FUNCTION

FUNCTION MLx_Un& (t AS LONG, func AS STRING, a AS DOUBLE, b AS DOUBLE)
    MLx_Un& = MLx_H&(qb_ml_unary&(t, _OFFSET(func), LEN(func), a, b))
END FUNCTION

FUNCTION MLx_Bin& (a AS LONG, b AS LONG, op AS STRING)
    MLx_Bin& = MLx_H&(qb_ml_binary&(a, b, _OFFSET(op), LEN(op)))
END FUNCTION

FUNCTION MLx_Sc& (t AS LONG, v AS DOUBLE, op AS STRING, reversed AS LONG)
    MLx_Sc& = MLx_H&(qb_ml_scalar_op&(t, v, _OFFSET(op), LEN(op), reversed))
END FUNCTION

FUNCTION MLx_Red& (t AS LONG, op AS STRING, axis AS LONG, keepdim AS LONG)
    DIM kd AS LONG
    IF keepdim THEN kd = 1
    MLx_Red& = MLx_H&(qb_ml_reduce&(t, _OFFSET(op), LEN(op), axis, kd))
END FUNCTION

FUNCTION MLx_Make& (kind AS LONG, shape AS STRING, v AS DOUBLE)
    MLx_Make& = MLx_H&(qb_ml_make&(kind, _OFFSET(shape), LEN(shape), v))
END FUNCTION

' ---------------------------------------------------------------- settings

' 0: failed calls return 0 and set LastError. Not 0 (the default): they stop the program.
SUB Tensor_Strict (flag AS LONG)
    IF flag THEN MLx_Lenient = 0 ELSE MLx_Lenient = 1
END SUB

' Makes random numbers repeatable (like torch.manual_seed).
SUB Tensor_Seed (seed AS _INTEGER64)
    qb_ml_seed seed
END SUB

' "auto" (the default: the GPU for large products when there is one), "cpu" or "gpu"
' (new tensors and models are made on the GPU; without one this is "auto").
SUB Tensor_Device (device AS STRING)
    DIM r AS LONG
    r = qb_ml_device&(_OFFSET(device), LEN(device))
    MLx_Sync
END SUB

' The device in use, e.g. "auto (gpu: NVIDIA GeForce RTX 4050 (Vulkan))".
FUNCTION Tensor_DeviceName$ ()
    Tensor_DeviceName$ = MLx_Text$(qb_ml_device_name&&)
END FUNCTION

' -1 when a GPU can run tensor work.
FUNCTION Tensor_HasGPU& ()
    Tensor_HasGPU& = (qb_ml_gpu_available& = 1)
END FUNCTION

' A copy of t on "gpu" or "cpu" (like PyTorch's t.to(device)); without a GPU, on the CPU.
FUNCTION Tensor_To& (t AS LONG, dev AS STRING)
    Tensor_To& = MLx_H&(qb_ml_to&(t, _OFFSET(dev), LEN(dev)))
END FUNCTION

' "gpu" or "cpu": where t's values are.
FUNCTION Tensor_DeviceOf$ (t AS LONG)
    Tensor_DeviceOf$ = MLx_Text$(qb_ml_device_of&&(t))
END FUNCTION

' Bytes of GPU memory that tensors hold now (0 without a GPU).
FUNCTION Tensor_GPUMemory&& ()
    Tensor_GPUMemory&& = qb_ml_gpu_memory&&
END FUNCTION

' Gives the GPU memory kept for reuse back to the driver.
SUB Tensor_GPUEmptyCache ()
    qb_ml_gpu_empty_cache
END SUB

' Number of tensors that exist (to find leaks).
FUNCTION Tensor_Count& ()
    Tensor_Count& = qb_ml_live&
END FUNCTION

' A point to free back to with Tensor_Release.
FUNCTION Tensor_Mark&& ()
    Tensor_Mark&& = qb_ml_mark&&
END FUNCTION

' Frees every tensor made since mark, except kept ones.
SUB Tensor_Release (mark AS _INTEGER64)
    DIM r AS LONG
    r = qb_ml_release&(mark)
END SUB

' Recording for gradients on (-1) or off (0, faster for predictions). Returns the old setting.
FUNCTION Tensor_GradMode& (flag AS LONG)
    DIM f AS LONG
    IF flag THEN f = 1
    Tensor_GradMode& = (qb_ml_grad_enabled&(f) = 1)
END FUNCTION

' Frees every tensor, model and optimizer.
SUB Tensor_ResetAll ()
    qb_ml_reset
END SUB

' ---------------------------------------------------------------- making

' A tensor from a literal: "[[1, 2], [3, 4]]", "1, 2; 3, 4" (rows) or "1 2 3".
FUNCTION Tensor_From& (literal AS STRING)
    Tensor_From& = MLx_H&(qb_ml_tensor&(_OFFSET(literal), LEN(literal)))
END FUNCTION

FUNCTION Tensor_Zeros& (shape AS STRING)
    Tensor_Zeros& = MLx_Make&(0, shape, 0)
END FUNCTION

FUNCTION Tensor_Ones& (shape AS STRING)
    Tensor_Ones& = MLx_Make&(1, shape, 0)
END FUNCTION

' Uniform random values in [0, 1).
FUNCTION Tensor_Rand& (shape AS STRING)
    Tensor_Rand& = MLx_Make&(2, shape, 0)
END FUNCTION

' Standard normal random values.
FUNCTION Tensor_Randn& (shape AS STRING)
    Tensor_Randn& = MLx_Make&(3, shape, 0)
END FUNCTION

FUNCTION Tensor_Full& (shape AS STRING, value AS DOUBLE)
    Tensor_Full& = MLx_Make&(4, shape, value)
END FUNCTION

' Whole numbers in [low, high).
FUNCTION Tensor_Randint& (low AS _INTEGER64, high AS _INTEGER64, shape AS STRING)
    Tensor_Randint& = MLx_H&(qb_ml_randint&(low, high, _OFFSET(shape), LEN(shape)))
END FUNCTION

' start, start + stp, ... below finish.
FUNCTION Tensor_Arange& (start AS DOUBLE, finish AS DOUBLE, OPTIONAL stp AS DOUBLE = 1)
    Tensor_Arange& = MLx_H&(qb_ml_range&(0, start, finish, stp))
END FUNCTION

' count evenly spaced values from start to finish, both included.
FUNCTION Tensor_Linspace& (start AS DOUBLE, finish AS DOUBLE, count AS LONG)
    Tensor_Linspace& = MLx_H&(qb_ml_range&(1, start, finish, count))
END FUNCTION

' The n x n identity matrix.
FUNCTION Tensor_Eye& (n AS LONG)
    Tensor_Eye& = MLx_H&(qb_ml_range&(2, n, 0, 0))
END FUNCTION

' 0 .. n-1 in a random order.
FUNCTION Tensor_Randperm& (n AS LONG)
    Tensor_Randperm& = MLx_H&(qb_ml_range&(3, n, 0, 0))
END FUNCTION

' A tensor from a SINGLE array (all its elements, in memory order).
' shape "" makes a vector.
FUNCTION Tensor_FromSingles& (values() AS SINGLE, OPTIONAL shape AS STRING = "")
    DIM n AS _INTEGER64
    n = UBOUND(values) - LBOUND(values) + 1
    Tensor_FromSingles& = MLx_H&(qb_ml_from_memory&(_OFFSET(values(LBOUND(values))), n, 4, _OFFSET(shape), LEN(shape)))
END FUNCTION

' A tensor from a DOUBLE array.
FUNCTION Tensor_FromDoubles& (values() AS DOUBLE, OPTIONAL shape AS STRING = "")
    DIM n AS _INTEGER64
    n = UBOUND(values) - LBOUND(values) + 1
    Tensor_FromDoubles& = MLx_H&(qb_ml_from_memory&(_OFFSET(values(LBOUND(values))), n, 8, _OFFSET(shape), LEN(shape)))
END FUNCTION

' Copies a tensor's values into values(0 .. n-1), resizing the array.
SUB Tensor_ToSingles (t AS LONG, values() AS SINGLE)
    DIM n AS _INTEGER64, r AS _INTEGER64
    n = qb_ml_numel&&(t)
    MLx_Sync
    IF n <= 0 THEN EXIT SUB
    REDIM values(0 TO n - 1) AS SINGLE
    r = qb_ml_to_memory&&(t, _OFFSET(values(0)), n, 4)
    MLx_Sync
END SUB

SUB Tensor_ToDoubles (t AS LONG, values() AS DOUBLE)
    DIM n AS _INTEGER64, r AS _INTEGER64
    n = qb_ml_numel&&(t)
    MLx_Sync
    IF n <= 0 THEN EXIT SUB
    REDIM values(0 TO n - 1) AS DOUBLE
    r = qb_ml_to_memory&&(t, _OFFSET(values(0)), n, 8)
    MLx_Sync
END SUB

' A copy.
FUNCTION Tensor_Clone& (t AS LONG)
    Tensor_Clone& = MLx_H&(qb_ml_clone&(t))
END FUNCTION

' The same values without the record of how they were computed.
FUNCTION Tensor_Detach& (t AS LONG)
    Tensor_Detach& = MLx_H&(qb_ml_detach&(t))
END FUNCTION

SUB Tensor_Free (t AS LONG)
    qb_ml_free t
END SUB

' A kept tensor survives Tensor_Release.
SUB Tensor_Keep (t AS LONG)
    DIM r AS LONG
    r = MLx_H&(qb_ml_keep&(t, 1))
END SUB

' Handles as the text the list calls take: Tensor_List$(a, b, c) = "a, b, c".
FUNCTION Tensor_List$ (a AS LONG, OPTIONAL b AS LONG = 0, OPTIONAL c AS LONG = 0, OPTIONAL d AS LONG = 0, OPTIONAL e AS LONG = 0, OPTIONAL f AS LONG = 0)
    DIM s AS STRING
    s = LTRIM$(STR$(a))
    IF b THEN s = s + "," + LTRIM$(STR$(b))
    IF c THEN s = s + "," + LTRIM$(STR$(c))
    IF d THEN s = s + "," + LTRIM$(STR$(d))
    IF e THEN s = s + "," + LTRIM$(STR$(e))
    IF f THEN s = s + "," + LTRIM$(STR$(f))
    Tensor_List$ = s
END FUNCTION

' Handle i (from 0) made by the last call that makes several tensors.
FUNCTION Tensor_Result& (i AS LONG)
    Tensor_Result& = qb_ml_handle&(i)
END FUNCTION

' ---------------------------------------------------------------- reading

' The shape as text: "(2, 3)".
FUNCTION Tensor_Shape$ (t AS LONG)
    Tensor_Shape$ = MLx_Text$(qb_ml_shape&&(t))
END FUNCTION

' The size of an axis (-1 is the last).
FUNCTION Tensor_Dim&& (t AS LONG, axis AS LONG)
    Tensor_Dim&& = qb_ml_dim&&(t, axis)
    MLx_Sync
END FUNCTION

' The number of axes.
FUNCTION Tensor_NDim& (t AS LONG)
    Tensor_NDim& = qb_ml_ndim&(t)
    MLx_Sync
END FUNCTION

' The number of values.
FUNCTION Tensor_Size&& (t AS LONG)
    Tensor_Size&& = qb_ml_numel&&(t)
    MLx_Sync
END FUNCTION

' The values as text, like NumPy prints them.
FUNCTION Tensor_Str$ (t AS LONG)
    Tensor_Str$ = MLx_Text$(qb_ml_str&&(t))
END FUNCTION

SUB Tensor_Print (t AS LONG)
    PRINT Tensor_Str$(t)
END SUB

' The value of a one-value tensor (a loss, a sum).
FUNCTION Tensor_Item# (t AS LONG)
    Tensor_Item# = MLx_Num#(qb_ml_item#(t))
END FUNCTION

' The value at an index: Tensor_Get#(t, "1, 2") (negative counts from the end).
FUNCTION Tensor_Get# (t AS LONG, index AS STRING)
    Tensor_Get# = MLx_Num#(qb_ml_get#(t, _OFFSET(index), LEN(index)))
END FUNCTION

SUB Tensor_Set (t AS LONG, index AS STRING, value AS DOUBLE)
    DIM r AS LONG
    r = qb_ml_set&(t, _OFFSET(index), LEN(index), value)
    MLx_Sync
END SUB

' Value i (from 0) in row-major order.
FUNCTION Tensor_At# (t AS LONG, i AS _INTEGER64)
    Tensor_At# = MLx_Num#(qb_ml_at#(t, i))
END FUNCTION

SUB Tensor_SetAt (t AS LONG, i AS _INTEGER64, value AS DOUBLE)
    DIM r AS LONG
    r = qb_ml_set_at&(t, i, value)
    MLx_Sync
END SUB

' ---------------------------------------------------------------- arithmetic
' Two tensors broadcast like NumPy: shapes line up on the right and a size of 1 stretches.

FUNCTION Tensor_Add& (a AS LONG, b AS LONG)
    Tensor_Add& = MLx_Bin&(a, b, "add")
END FUNCTION

FUNCTION Tensor_Sub& (a AS LONG, b AS LONG)
    Tensor_Sub& = MLx_Bin&(a, b, "sub")
END FUNCTION

FUNCTION Tensor_Mul& (a AS LONG, b AS LONG)
    Tensor_Mul& = MLx_Bin&(a, b, "mul")
END FUNCTION

FUNCTION Tensor_Div& (a AS LONG, b AS LONG)
    Tensor_Div& = MLx_Bin&(a, b, "div")
END FUNCTION

' Matrix product (vectors, matrices and stacks of matrices, like a @ b).
FUNCTION Tensor_MatMul& (a AS LONG, b AS LONG)
    Tensor_MatMul& = MLx_Bin&(a, b, "matmul")
END FUNCTION

FUNCTION Tensor_Pow& (a AS LONG, b AS LONG)
    Tensor_Pow& = MLx_Bin&(a, b, "pow")
END FUNCTION

FUNCTION Tensor_Maximum& (a AS LONG, b AS LONG)
    Tensor_Maximum& = MLx_Bin&(a, b, "maximum")
END FUNCTION

FUNCTION Tensor_Minimum& (a AS LONG, b AS LONG)
    Tensor_Minimum& = MLx_Bin&(a, b, "minimum")
END FUNCTION

' 1 where the comparison holds, else 0: op is "=", "<>", "<", "<=", ">", ">=", "and", "or".
FUNCTION Tensor_Compare& (a AS LONG, op AS STRING, b AS LONG)
    Tensor_Compare& = MLx_Bin&(a, b, op)
END FUNCTION

FUNCTION Tensor_AddS& (t AS LONG, value AS DOUBLE)
    Tensor_AddS& = MLx_Sc&(t, value, "add", 0)
END FUNCTION

' t - value.
FUNCTION Tensor_SubS& (t AS LONG, value AS DOUBLE)
    Tensor_SubS& = MLx_Sc&(t, value, "sub", 0)
END FUNCTION

' value - t.
FUNCTION Tensor_RSubS& (value AS DOUBLE, t AS LONG)
    Tensor_RSubS& = MLx_Sc&(t, value, "sub", 1)
END FUNCTION

FUNCTION Tensor_MulS& (t AS LONG, value AS DOUBLE)
    Tensor_MulS& = MLx_Sc&(t, value, "mul", 0)
END FUNCTION

' t / value.
FUNCTION Tensor_DivS& (t AS LONG, value AS DOUBLE)
    Tensor_DivS& = MLx_Sc&(t, value, "div", 0)
END FUNCTION

' value / t.
FUNCTION Tensor_RDivS& (value AS DOUBLE, t AS LONG)
    Tensor_RDivS& = MLx_Sc&(t, value, "div", 1)
END FUNCTION

' t ^ value.
FUNCTION Tensor_PowS& (t AS LONG, value AS DOUBLE)
    Tensor_PowS& = MLx_Sc&(t, value, "pow", 0)
END FUNCTION

' 1 where "t op value" holds, else 0.
FUNCTION Tensor_CompareS& (t AS LONG, op AS STRING, value AS DOUBLE)
    Tensor_CompareS& = MLx_Sc&(t, value, op, 0)
END FUNCTION

' ---------------------------------------------------------------- functions

FUNCTION Tensor_Neg& (t AS LONG)
    Tensor_Neg& = MLx_Un&(t, "neg", 0, 0)
END FUNCTION

FUNCTION Tensor_Exp& (t AS LONG)
    Tensor_Exp& = MLx_Un&(t, "exp", 0, 0)
END FUNCTION

' Natural logarithm.
FUNCTION Tensor_Log& (t AS LONG)
    Tensor_Log& = MLx_Un&(t, "log", 0, 0)
END FUNCTION

FUNCTION Tensor_Sqrt& (t AS LONG)
    Tensor_Sqrt& = MLx_Un&(t, "sqrt", 0, 0)
END FUNCTION

FUNCTION Tensor_Abs& (t AS LONG)
    Tensor_Abs& = MLx_Un&(t, "abs", 0, 0)
END FUNCTION

FUNCTION Tensor_Sin& (t AS LONG)
    Tensor_Sin& = MLx_Un&(t, "sin", 0, 0)
END FUNCTION

FUNCTION Tensor_Cos& (t AS LONG)
    Tensor_Cos& = MLx_Un&(t, "cos", 0, 0)
END FUNCTION

FUNCTION Tensor_Tanh& (t AS LONG)
    Tensor_Tanh& = MLx_Un&(t, "tanh", 0, 0)
END FUNCTION

FUNCTION Tensor_Sigmoid& (t AS LONG)
    Tensor_Sigmoid& = MLx_Un&(t, "sigmoid", 0, 0)
END FUNCTION

FUNCTION Tensor_Relu& (t AS LONG)
    Tensor_Relu& = MLx_Un&(t, "relu", 0, 0)
END FUNCTION

FUNCTION Tensor_LeakyRelu& (t AS LONG, OPTIONAL slope AS DOUBLE = 0.01)
    Tensor_LeakyRelu& = MLx_Un&(t, "leaky_relu", slope, 0)
END FUNCTION

FUNCTION Tensor_Gelu& (t AS LONG)
    Tensor_Gelu& = MLx_Un&(t, "gelu", 0, 0)
END FUNCTION

FUNCTION Tensor_Silu& (t AS LONG)
    Tensor_Silu& = MLx_Un&(t, "silu", 0, 0)
END FUNCTION

FUNCTION Tensor_Softplus& (t AS LONG)
    Tensor_Softplus& = MLx_Un&(t, "softplus", 0, 0)
END FUNCTION

' Values kept between low and high.
FUNCTION Tensor_Clip& (t AS LONG, low AS DOUBLE, high AS DOUBLE)
    Tensor_Clip& = MLx_Un&(t, "clip", low, high)
END FUNCTION

' Any elementwise function by name: the ones above, and floor, ceil, round,
' sign, tan, atan, log10, log2, isnan, not, elu (a = alpha).
FUNCTION Tensor_Apply& (t AS LONG, func AS STRING, OPTIONAL a AS DOUBLE = 0, OPTIONAL b AS DOUBLE = 0)
    Tensor_Apply& = MLx_Un&(t, func, a, b)
END FUNCTION

' ---------------------------------------------------------------- reductions
' axis left out (TENSOR_ALL): over every value, giving one value. keepdim keeps
' the reduced axis with size 1 (handy for broadcasting back).

FUNCTION Tensor_Sum& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL, OPTIONAL keepdim AS LONG = 0)
    Tensor_Sum& = MLx_Red&(t, "sum", axis, keepdim)
END FUNCTION

FUNCTION Tensor_Mean& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL, OPTIONAL keepdim AS LONG = 0)
    Tensor_Mean& = MLx_Red&(t, "mean", axis, keepdim)
END FUNCTION

FUNCTION Tensor_Max& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL, OPTIONAL keepdim AS LONG = 0)
    Tensor_Max& = MLx_Red&(t, "max", axis, keepdim)
END FUNCTION

FUNCTION Tensor_Min& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL, OPTIONAL keepdim AS LONG = 0)
    Tensor_Min& = MLx_Red&(t, "min", axis, keepdim)
END FUNCTION

' Population variance.
FUNCTION Tensor_Var& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL, OPTIONAL keepdim AS LONG = 0)
    Tensor_Var& = MLx_Red&(t, "var", axis, keepdim)
END FUNCTION

FUNCTION Tensor_Std& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL, OPTIONAL keepdim AS LONG = 0)
    Tensor_Std& = MLx_Red&(t, "std", axis, keepdim)
END FUNCTION

FUNCTION Tensor_Prod& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL, OPTIONAL keepdim AS LONG = 0)
    Tensor_Prod& = MLx_Red&(t, "prod", axis, keepdim)
END FUNCTION

' Position of the largest value (along an axis: per row, the class with the highest score).
FUNCTION Tensor_ArgMax& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL, OPTIONAL keepdim AS LONG = 0)
    Tensor_ArgMax& = MLx_Red&(t, "argmax", axis, keepdim)
END FUNCTION

FUNCTION Tensor_ArgMin& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL, OPTIONAL keepdim AS LONG = 0)
    Tensor_ArgMin& = MLx_Red&(t, "argmin", axis, keepdim)
END FUNCTION

' Running sum (over every value: a flat running sum).
FUNCTION Tensor_CumSum& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL)
    Tensor_CumSum& = MLx_Red&(t, "cumsum", axis, 0)
END FUNCTION

' The sum of every value as a number (no tensor is left behind).
FUNCTION Tensor_Total# (t AS LONG)
    DIM s AS LONG
    s = Tensor_Sum&(t)
    Tensor_Total# = Tensor_Item#(s)
    qb_ml_free s
END FUNCTION

' The mean of every value as a number.
FUNCTION Tensor_Average# (t AS LONG)
    DIM s AS LONG
    s = Tensor_Mean&(t)
    Tensor_Average# = Tensor_Item#(s)
    qb_ml_free s
END FUNCTION

' ---------------------------------------------------------------- shape

' Same values, another shape: Tensor_Reshape(t, "2, -1").
FUNCTION Tensor_Reshape& (t AS LONG, shape AS STRING)
    Tensor_Reshape& = MLx_H&(qb_ml_reshape&(t, _OFFSET(shape), LEN(shape)))
END FUNCTION

' Axes in a new order: Tensor_Permute(img, "2, 0, 1") turns (H, W, C) into (C, H, W).
FUNCTION Tensor_Permute& (t AS LONG, order AS STRING)
    Tensor_Permute& = MLx_H&(qb_ml_permute&(t, _OFFSET(order), LEN(order)))
END FUNCTION

' Swaps two axes (by default the last two: the matrix transpose).
FUNCTION Tensor_Transpose& (t AS LONG, OPTIONAL a AS LONG = -2, OPTIONAL b AS LONG = -1)
    Tensor_Transpose& = MLx_H&(qb_ml_transpose&(t, a, b))
END FUNCTION

' One axis with every value.
FUNCTION Tensor_Flatten& (t AS LONG)
    Tensor_Flatten& = MLx_H&(qb_ml_axes&(t, 0, 0))
END FUNCTION

' Drops axes of size 1 (one axis, or all of them when left out).
FUNCTION Tensor_Squeeze& (t AS LONG, OPTIONAL axis AS LONG = TENSOR_ALL)
    Tensor_Squeeze& = MLx_H&(qb_ml_axes&(t, 1, axis))
END FUNCTION

' A new axis of size 1.
FUNCTION Tensor_Unsqueeze& (t AS LONG, axis AS LONG)
    Tensor_Unsqueeze& = MLx_H&(qb_ml_axes&(t, 2, axis))
END FUNCTION

' Elements first .. last-1 of an axis, every stp-th (like t[first:last:stp]).
' Negative positions count from the end.
FUNCTION Tensor_Slice& (t AS LONG, axis AS LONG, first AS _INTEGER64, last AS _INTEGER64, OPTIONAL stp AS _INTEGER64 = 1)
    Tensor_Slice& = MLx_H&(qb_ml_slice&(t, axis, first, last, stp))
END FUNCTION

' Row i of a matrix (any tensor: element i of the first axis, that axis removed).
FUNCTION Tensor_Row& (t AS LONG, i AS _INTEGER64)
    Tensor_Row& = Tensor_Take&(t, 0, i)
END FUNCTION

' Column j of a matrix, like x[:, j].
FUNCTION Tensor_Column& (t AS LONG, j AS _INTEGER64)
    Tensor_Column& = Tensor_Take&(t, 1, j)
END FUNCTION

' Element i of an axis, that axis removed (x[i] on axis 0, x[:, i] on axis 1, ...).
FUNCTION Tensor_Take& (t AS LONG, axis AS LONG, i AS _INTEGER64)
    DIM s AS LONG, k AS _INTEGER64
    k = i
    IF k < 0 THEN k = k + Tensor_Dim&&(t, axis)
    s = Tensor_Slice&(t, axis, k, k + 1)
    IF s = 0 THEN EXIT FUNCTION
    Tensor_Take& = Tensor_Squeeze&(s, axis)
    qb_ml_free s
END FUNCTION

' The rows of an axis picked by the whole numbers in tensor idx (repeats allowed).
FUNCTION Tensor_Select& (t AS LONG, axis AS LONG, idx AS LONG)
    Tensor_Select& = MLx_H&(qb_ml_select&(t, axis, idx))
END FUNCTION

' Joins tensors (Tensor_List$(a, b, ...)) along an axis.
FUNCTION Tensor_Concat& (handles AS STRING, OPTIONAL axis AS LONG = 0)
    Tensor_Concat& = MLx_H&(qb_ml_concat&(_OFFSET(handles), LEN(handles), axis, 0))
END FUNCTION

' Stacks tensors of one shape along a new axis.
FUNCTION Tensor_Stack& (handles AS STRING, OPTIONAL axis AS LONG = 0)
    Tensor_Stack& = MLx_H&(qb_ml_concat&(_OFFSET(handles), LEN(handles), axis, 1))
END FUNCTION

' Values that sum to 1 along an axis (probabilities from scores).
FUNCTION Tensor_Softmax& (t AS LONG, OPTIONAL axis AS LONG = -1)
    Tensor_Softmax& = MLx_H&(qb_ml_softmax&(t, axis, 0))
END FUNCTION

FUNCTION Tensor_LogSoftmax& (t AS LONG, OPTIONAL axis AS LONG = -1)
    Tensor_LogSoftmax& = MLx_H&(qb_ml_softmax&(t, axis, 1))
END FUNCTION

' a where cond is not 0, else b.
FUNCTION Tensor_Where& (cond AS LONG, a AS LONG, b AS LONG)
    Tensor_Where& = MLx_H&(qb_ml_where&(cond, a, b))
END FUNCTION

' Class numbers (N) as rows of 0s with a 1 at the class (N, classes).
FUNCTION Tensor_OneHot& (t AS LONG, classes AS LONG)
    Tensor_OneHot& = MLx_H&(qb_ml_one_hot&(t, classes))
END FUNCTION

' ---------------------------------------------------------------- gradients

' Records operations on t so Tensor_Backward can compute its gradient.
SUB Tensor_RequiresGrad (t AS LONG, OPTIONAL flag AS LONG = -1)
    DIM f AS LONG, r AS LONG
    IF flag THEN f = 1
    r = MLx_H&(qb_ml_requires_grad&(t, f))
END SUB

' Computes the gradients of t (usually a loss) and adds them to each source tensor's grad.
SUB Tensor_Backward (t AS LONG)
    DIM r AS LONG
    r = MLx_H&(qb_ml_backward&(t))
END SUB

' A new tensor with t's gradient.
FUNCTION Tensor_Grad& (t AS LONG)
    Tensor_Grad& = MLx_H&(qb_ml_grad&(t))
END FUNCTION

SUB Tensor_ZeroGrad (t AS LONG)
    DIM r AS LONG
    r = MLx_H&(qb_ml_zero_grad&(t))
END SUB

' A loss: "mse", "l1", "cross_entropy" (scores against class numbers) or "bce".
FUNCTION Tensor_Loss& (pred AS LONG, target AS LONG, kind AS STRING)
    Tensor_Loss& = MLx_H&(qb_ml_loss&(pred, target, _OFFSET(kind), LEN(kind)))
END FUNCTION

' ---------------------------------------------------------------- files

' Saves by extension: .npy (NumPy), .csv, .safetensors, or an image
' (.png, .bmp, .ppm, .pgm) from (H, W, C) values in 0..1.
SUB Tensor_Save (t AS LONG, fileName AS STRING)
    DIM r AS LONG
    r = qb_ml_save&(t, _OFFSET(fileName), LEN(fileName))
    MLx_Sync
END SUB

' Loads by extension: .npy, .csv (header -1 skips the first row), .safetensors
' (the tensor called tensorName, or the first), MNIST idx files, or an image
' (.png, .jpg, .bmp, .ppm, .pgm) as (H, W, C) in 0..1.
FUNCTION Tensor_Load& (fileName AS STRING, OPTIONAL header AS LONG = 0, OPTIONAL tensorName AS STRING = "")
    DIM hd AS LONG
    IF header THEN hd = 1
    Tensor_Load& = MLx_H&(qb_ml_load&(_OFFSET(fileName), LEN(fileName), hd, _OFFSET(tensorName), LEN(tensorName)))
END FUNCTION

' The tensors in a safetensors file with their shapes, one per line.
FUNCTION Tensor_FileNames$ (fileName AS STRING)
    Tensor_FileNames$ = MLx_Text$(qb_ml_safetensors_names&&(_OFFSET(fileName), LEN(fileName)))
END FUNCTION

' The header row of a CSV file: "a,b,c".
FUNCTION Tensor_CsvHeader$ (fileName AS STRING)
    Tensor_CsvHeader$ = MLx_Text$(qb_ml_csv_header&&(_OFFSET(fileName), LEN(fileName)))
END FUNCTION
