'===============================================================================
' QBNex Standard Library - dfai ('$IMPORT:'dfai')
'===============================================================================
' Data frames and tensors together, like pandas and NumPy: turn the number
' columns of a frame into a tensor for training, and predictions back into
' columns. Needs both packages: ai (tensor) and dataframe.
'
'   df = DF_FillNA&(DF_ReadCSV&("people.csv"), "median")
'   x = DF_ToTensor&(df, "age, salary")             ' (rows, 2)
'   y = DF_Column&(df, "score")                     ' (rows)
'   df2 = DF_SetColumn&(df, "predicted", NN_Forward(model, x))
'
' The two libraries keep their own handles, so the numbers go from one to the
' other as text (DF_Values$ and Tensor values text): every value is kept and
' reads back as the same number, a missing value becomes NaN.
' Errors stop the program with the reason (Tensor_Strict 0 and DF_Strict 0 make
' failed calls return 0 and set LastError instead).
' Native: not in the web build.
'===============================================================================

'$IMPORT:'tensor'
'$IMPORT:'dataframe'

DECLARE DYNAMIC LIBRARY "qb_ai"
    FUNCTION qb_ml_values_text&& (BYVAL h AS LONG)
    FUNCTION qb_ml_from_values_text& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
END DECLARE

' ---------------------------------------------------------------- plumbing

' A tensor from numbers as text ("" is a call that failed before: no tensor, and
' LastError keeps that call's reason).
FUNCTION DFAIx_Tensor& (numbers AS STRING)
    IF LEN(numbers) = 0 THEN EXIT FUNCTION
    DFAIx_Tensor& = MLx_H&(qb_ml_from_values_text&(_OFFSET(numbers), LEN(numbers)))
END FUNCTION

' The values of a tensor as text with its shape ("" when the call failed).
FUNCTION DFAIx_Numbers$ (t AS LONG)
    DFAIx_Numbers$ = MLx_Text$(qb_ml_values_text&&(t))
END FUNCTION

' ---------------------------------------------------------------- frames to tensors

' Number columns as a tensor (rows, columns); all number columns when cols$ = "".
' A missing value is NaN (DF_FillNA& or DF_DropNA& first).
FUNCTION DF_ToTensor& (df AS LONG, OPTIONAL cols AS STRING = "")
    DF_ToTensor& = DFAIx_Tensor&(DF_Values$(df, cols))
END FUNCTION

' A number column as a tensor of shape (rows).
FUNCTION DF_Column& (df AS LONG, colName AS STRING)
    DF_Column& = DFAIx_Tensor&(DF_ColumnValues$(df, colName))
END FUNCTION

' ---------------------------------------------------------------- tensors to frames

' A frame from a tensor (rows, columns) or (rows) with one name per column (""
' names them col0, col1, ...).
FUNCTION DF_FromTensor& (t AS LONG, OPTIONAL colNames AS STRING = "")
    DIM numbers AS STRING
    numbers = DFAIx_Numbers$(t)
    IF LEN(numbers) = 0 THEN EXIT FUNCTION
    DF_FromTensor& = DF_FromValues&(numbers, colNames)
END FUNCTION

' Adds (or replaces) a number column from a tensor with one value per row.
FUNCTION DF_SetColumn& (df AS LONG, colName AS STRING, t AS LONG)
    DIM numbers AS STRING
    numbers = DFAIx_Numbers$(t)
    IF LEN(numbers) = 0 THEN EXIT FUNCTION
    DF_SetColumn& = DF_SetColumnValues&(df, colName, numbers)
END FUNCTION

' The rows where a tensor (one value per row) is not 0, for example from Tensor
' ops on DF_Column&.
FUNCTION DF_Where& (df AS LONG, maskTensor AS LONG)
    DIM numbers AS STRING
    numbers = DFAIx_Numbers$(maskTensor)
    IF LEN(numbers) = 0 THEN EXIT FUNCTION
    DF_Where& = DF_WhereValues&(df, numbers)
END FUNCTION
