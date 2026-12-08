'===============================================================================
' QBNex Standard Library - dataframe ('$IMPORT:'dataframe')
'===============================================================================
' Tables of named columns (numbers or text), like a pandas DataFrame: load a
' CSV file, clean it and explore it.
' A frame is a handle (a LONG). Every call returns a NEW frame and leaves its
' input alone (like pandas without inplace), except DF_Set and DF_SetText.
' Missing values: an empty field, NA, NaN, null, N/A and None in a file; a
' number column holds them as NaN, a text column as "".
'
'   df = DF_ReadCSV&("people.csv")
'   DF_Print df                                    ' shape, columns, first rows
'   adults = DF_Filter&(df, "age >= 18 and city = 'Bangkok'")
'   byDept = DF_GroupBy&(adults, "dept", "salary:mean, id:count")
'
' Tensors for training: the module 'dfai' of the ai package (DF_ToTensor&,
' DF_FromTensor&, DF_Column&, DF_SetColumn&, DF_Where&). Here numbers leave and
' enter a frame as text (DF_Values$, DF_FromValues&, DF_ColumnValues$,
' DF_SetColumnValues&, DF_WhereValues&): the shape on the first line ("20, 3"),
' then one row per line, values split by commas, NaN for a missing value.
'
' Lists of columns are text: "age, salary" (a name with a comma goes between
' backticks). Expressions: comparisons = <> != < <= > >=, and, or, not,
' parentheses, isna(col), notna(col), col in ('a', 'b'), arithmetic + - * / % ^
' and abs sqrt log exp round floor ceil min max. Texts go between quotes.
' Errors stop the program with the reason, like an exception in Python
' (DF_Strict 0 makes failed calls return 0 and set LastError instead).
' Native: not in the web build.
'===============================================================================

'$IMPORT:'core'

DECLARE DYNAMIC LIBRARY "qb_dataframe"
    FUNCTION qb_df_result_len&& ()
    FUNCTION qb_df_result_copy&& (BYVAL dst AS _OFFSET, BYVAL cap AS _INTEGER64)
    FUNCTION qb_df_error_len&& ()
    FUNCTION qb_df_error_copy&& (BYVAL dst AS _OFFSET, BYVAL cap AS _INTEGER64)
    FUNCTION qb_df_read_csv& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL dp AS _OFFSET, BYVAL dl AS _INTEGER64, BYVAL header AS LONG)
    FUNCTION qb_df_from_csv_text& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL dp AS _OFFSET, BYVAL dl AS _INTEGER64, BYVAL header AS LONG)
    FUNCTION qb_df_save_csv& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL dp AS _OFFSET, BYVAL dl AS _INTEGER64)
    FUNCTION qb_df_csv_text&& (BYVAL df AS LONG, BYVAL dp AS _OFFSET, BYVAL dl AS _INTEGER64)
    FUNCTION qb_df_str&& (BYVAL df AS LONG, BYVAL maxRows AS LONG)
    SUB qb_df_free (BYVAL df AS LONG)
    FUNCTION qb_df_clone& (BYVAL df AS LONG)
    FUNCTION qb_df_rows&& (BYVAL df AS LONG)
    FUNCTION qb_df_cols&& (BYVAL df AS LONG)
    FUNCTION qb_df_names&& (BYVAL df AS LONG)
    FUNCTION qb_df_name&& (BYVAL df AS LONG, BYVAL i AS LONG)
    FUNCTION qb_df_type_of&& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_head& (BYVAL df AS LONG, BYVAL n AS _INTEGER64)
    FUNCTION qb_df_tail& (BYVAL df AS LONG, BYVAL n AS _INTEGER64)
    FUNCTION qb_df_reset_index& (BYVAL df AS LONG, BYVAL keep AS LONG)
    FUNCTION qb_df_select& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_drop& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_rename& (BYVAL df AS LONG, BYVAL op AS _OFFSET, BYVAL ol AS _INTEGER64, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64)
    FUNCTION qb_df_filter& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_where_values& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_sort& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL descending AS LONG)
    FUNCTION qb_df_drop_duplicates& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_group_by& (BYVAL df AS LONG, BYVAL kp AS _OFFSET, BYVAL kl AS _INTEGER64, BYVAL ap AS _OFFSET, BYVAL al AS _INTEGER64)
    FUNCTION qb_df_describe& (BYVAL df AS LONG)
    FUNCTION qb_df_value_counts& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_unique&& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_fillna& (BYVAL df AS LONG, BYVAL hp AS _OFFSET, BYVAL hl AS _INTEGER64, BYVAL cp AS _OFFSET, BYVAL cl AS _INTEGER64)
    FUNCTION qb_df_dropna& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_astype& (BYVAL df AS LONG, BYVAL cp AS _OFFSET, BYVAL cl AS _INTEGER64, BYVAL kp AS _OFFSET, BYVAL kl AS _INTEGER64)
    FUNCTION qb_df_compute& (BYVAL df AS LONG, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64, BYVAL ep AS _OFFSET, BYVAL el AS _INTEGER64)
    FUNCTION qb_df_set_column_values& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL vp AS _OFFSET, BYVAL vl AS _INTEGER64)
    FUNCTION qb_df_column_values&& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_values&& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_from_values& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL np AS _OFFSET, BYVAL nl AS _INTEGER64)
    FUNCTION qb_df_get_dummies& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL dropFirst AS LONG)
    FUNCTION qb_df_label_encode& (BYVAL df AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_merge& (BYVAL a AS LONG, BYVAL b AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL hp AS _OFFSET, BYVAL hl AS _INTEGER64)
    FUNCTION qb_df_concat& (BYVAL a AS LONG, BYVAL b AS LONG)
    FUNCTION qb_df_get_num# (BYVAL df AS LONG, BYVAL rowNum AS _INTEGER64, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_get_text&& (BYVAL df AS LONG, BYVAL rowNum AS _INTEGER64, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_is_na& (BYVAL df AS LONG, BYVAL rowNum AS _INTEGER64, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_df_set_num& (BYVAL df AS LONG, BYVAL rowNum AS _INTEGER64, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL v AS DOUBLE)
    FUNCTION qb_df_set_text& (BYVAL df AS LONG, BYVAL rowNum AS _INTEGER64, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL vp AS _OFFSET, BYVAL vl AS _INTEGER64)
END DECLARE

DIM SHARED DFx_Classes AS STRING
DIM SHARED DFx_Lenient AS LONG

' ---------------------------------------------------------------- plumbing

' Reads the message of the last native call into LastError; in strict mode
' (the default) a failed call stops the program with that message.
SUB DFx_Sync ()
    DIM n AS _INTEGER64, copied AS _INTEGER64, buffer AS STRING
    n = qb_df_error_len&&
    IF n <= 0 THEN
        Core_SetError ""
        EXIT SUB
    END IF
    buffer = SPACE$(n)
    copied = qb_df_error_copy&&(_OFFSET(buffer), n)
    Core_SetError LEFT$(buffer, copied)
    IF DFx_Lenient = 0 THEN
        PRINT
        PRINT "Dataframe error: "; LEFT$(buffer, copied)
        ERROR 5
    END IF
END SUB

' The text result of the last native call that returned r.
FUNCTION DFx_Text$ (r AS _INTEGER64)
    DIM n AS _INTEGER64, copied AS _INTEGER64, buffer AS STRING
    DFx_Sync
    IF r < 0 THEN EXIT FUNCTION
    n = qb_df_result_len&&
    IF n <= 0 THEN EXIT FUNCTION
    buffer = SPACE$(n)
    copied = qb_df_result_copy&&(_OFFSET(buffer), n)
    DFx_Text$ = LEFT$(buffer, copied)
END FUNCTION

' A handle returned by a native call (checked for an error).
FUNCTION DFx_H& (h AS LONG)
    DFx_Sync
    DFx_H& = h
END FUNCTION

FUNCTION DFx_Num# (v AS DOUBLE)
    DFx_Sync
    DFx_Num# = v
END FUNCTION

' ---------------------------------------------------------------- settings

' 0: failed calls return 0 and set LastError. Not 0 (the default): they stop the program.
SUB DF_Strict (flag AS LONG)
    IF flag THEN DFx_Lenient = 0 ELSE DFx_Lenient = 1
END SUB

' ---------------------------------------------------------------- files and text

' Reads a CSV file: the first row holds the column names (header = 0 if it does
' not), columns of numbers become number columns, the rest text. The delimiter
' is a comma unless given: ";" or "tab". Quoted fields may hold commas, quotes
' ("" is one quote) and line breaks.
FUNCTION DF_ReadCSV& (fileName AS STRING, OPTIONAL delimiter AS STRING = "", OPTIONAL header AS LONG = -1)
    DIM hd AS LONG
    IF header THEN hd = 1
    DF_ReadCSV& = DFx_H&(qb_df_read_csv&(_OFFSET(fileName), LEN(fileName), _OFFSET(delimiter), LEN(delimiter), hd))
END FUNCTION

' A frame from CSV text already in a string.
FUNCTION DF_ParseCSV& (csvText AS STRING, OPTIONAL delimiter AS STRING = "", OPTIONAL header AS LONG = -1)
    DIM hd AS LONG
    IF header THEN hd = 1
    DF_ParseCSV& = DFx_H&(qb_df_from_csv_text&(_OFFSET(csvText), LEN(csvText), _OFFSET(delimiter), LEN(delimiter), hd))
END FUNCTION

' Writes the frame as a CSV file (missing values are empty fields).
SUB DF_SaveCSV (df AS LONG, fileName AS STRING, OPTIONAL delimiter AS STRING = "")
    DIM r AS LONG
    r = DFx_H&(qb_df_save_csv&(df, _OFFSET(fileName), LEN(fileName), _OFFSET(delimiter), LEN(delimiter)))
END SUB

' The frame as CSV text.
FUNCTION DF_ToCSV$ (df AS LONG, OPTIONAL delimiter AS STRING = "")
    DF_ToCSV$ = DFx_Text$(qb_df_csv_text&&(df, _OFFSET(delimiter), LEN(delimiter)))
END FUNCTION

' The aligned table as text, like print(df): at most maxRows rows (the first
' and last ones with "..." between; 0 shows all) and the size below.
FUNCTION DF_Str$ (df AS LONG, OPTIONAL maxRows AS LONG = 10)
    DF_Str$ = DFx_Text$(qb_df_str&&(df, maxRows))
END FUNCTION

SUB DF_Print (df AS LONG, OPTIONAL maxRows AS LONG = 10)
    PRINT DF_Str$(df, maxRows)
END SUB

' Frees a frame (frames are small to keep, but a loop should free what it makes).
SUB DF_Free (df AS LONG)
    qb_df_free df
END SUB

' A copy.
FUNCTION DF_Copy& (df AS LONG)
    DF_Copy& = DFx_H&(qb_df_clone&(df))
END FUNCTION

' ---------------------------------------------------------------- shape and names

FUNCTION DF_Rows& (df AS LONG)
    DIM n AS _INTEGER64
    n = qb_df_rows&&(df)
    DFx_Sync
    DF_Rows& = n
END FUNCTION

FUNCTION DF_Cols& (df AS LONG)
    DIM n AS _INTEGER64
    n = qb_df_cols&&(df)
    DFx_Sync
    DF_Cols& = n
END FUNCTION

' "(rows, columns)".
FUNCTION DF_Shape$ (df AS LONG)
    DF_Shape$ = "(" + LTRIM$(STR$(DF_Rows&(df))) + ", " + LTRIM$(STR$(DF_Cols&(df))) + ")"
END FUNCTION

' The column names: "id, name, age".
FUNCTION DF_Names$ (df AS LONG)
    DF_Names$ = DFx_Text$(qb_df_names&&(df))
END FUNCTION

' The name of column i (from 0).
FUNCTION DF_Name$ (df AS LONG, i AS LONG)
    DF_Name$ = DFx_Text$(qb_df_name&&(df, i))
END FUNCTION

' "number" or "text".
FUNCTION DF_Type$ (df AS LONG, colName AS STRING)
    DF_Type$ = DFx_Text$(qb_df_type_of&&(df, _OFFSET(colName), LEN(colName)))
END FUNCTION

' The first n rows (negative n: all but the last -n).
FUNCTION DF_Head& (df AS LONG, OPTIONAL n AS LONG = 5)
    DF_Head& = DFx_H&(qb_df_head&(df, n))
END FUNCTION

' The last n rows.
FUNCTION DF_Tail& (df AS LONG, OPTIONAL n AS LONG = 5)
    DF_Tail& = DFx_H&(qb_df_tail&(df, n))
END FUNCTION

' Row numbers start again at 0 (a filtered or sorted frame keeps the old ones, as
' pandas does); with keep <> 0 the old numbers become a text column "index".
FUNCTION DF_ResetIndex& (df AS LONG, OPTIONAL keep AS LONG = 0)
    DF_ResetIndex& = DFx_H&(qb_df_reset_index&(df, keep))
END FUNCTION

' ---------------------------------------------------------------- columns and rows

' Only these columns, in this order: DF_Select&(df, "name, age").
FUNCTION DF_Select& (df AS LONG, cols AS STRING)
    DF_Select& = DFx_H&(qb_df_select&(df, _OFFSET(cols), LEN(cols)))
END FUNCTION

' Without these columns.
FUNCTION DF_Drop& (df AS LONG, cols AS STRING)
    DF_Drop& = DFx_H&(qb_df_drop&(df, _OFFSET(cols), LEN(cols)))
END FUNCTION

FUNCTION DF_Rename& (df AS LONG, oldName AS STRING, newName AS STRING)
    DF_Rename& = DFx_H&(qb_df_rename&(df, _OFFSET(oldName), LEN(oldName), _OFFSET(newName), LEN(newName)))
END FUNCTION

' The rows where the condition holds: "age > 30 and city = 'Bangkok'". A comparison
' with a missing value is false (<> is true).
FUNCTION DF_Filter& (df AS LONG, condition AS STRING)
    DF_Filter& = DFx_H&(qb_df_filter&(df, _OFFSET(condition), LEN(condition)))
END FUNCTION

' The rows where a mask is not 0: numbers as text, one value per row (the form of
' DF_ColumnValues$). DF_Where& in 'dfai' takes a tensor instead.
FUNCTION DF_WhereValues& (df AS LONG, maskValues AS STRING)
    DF_WhereValues& = DFx_H&(qb_df_where_values&(df, _OFFSET(maskValues), LEN(maskValues)))
END FUNCTION

' Sorted by columns: "age", "dept, age desc". descending <> 0 makes the columns
' without asc/desc descending. Missing values come last; equal rows keep their order.
FUNCTION DF_Sort& (df AS LONG, cols AS STRING, OPTIONAL descending AS LONG = 0)
    DIM d AS LONG
    IF descending THEN d = 1
    DF_Sort& = DFx_H&(qb_df_sort&(df, _OFFSET(cols), LEN(cols), d))
END FUNCTION

' Without repeated rows (looking at the listed columns, or all when "").
FUNCTION DF_DropDuplicates& (df AS LONG, OPTIONAL cols AS STRING = "")
    DF_DropDuplicates& = DFx_H&(qb_df_drop_duplicates&(df, _OFFSET(cols), LEN(cols)))
END FUNCTION

' ---------------------------------------------------------------- statistics

' One row per group of the key columns (sorted by key; rows with a missing key are
' left out) with aggregations "column:function": sum, mean, count, size, min, max,
' std, median, first, nunique. The result columns are named column_function, or
' "salary:mean as avg_pay". Without aggregations the result has the group sizes.
'   DF_GroupBy&(df, "dept, city", "salary:mean, salary:max, id:count")
FUNCTION DF_GroupBy& (df AS LONG, keys AS STRING, OPTIONAL aggs AS STRING = "")
    DF_GroupBy& = DFx_H&(qb_df_group_by&(df, _OFFSET(keys), LEN(keys), _OFFSET(aggs), LEN(aggs)))
END FUNCTION

' count, mean, std (n - 1), min, 25%, 50%, 75% and max of the number columns, as
' pandas computes them. The row names are the statistics (DF_ResetIndex& with keep
' makes them a column).
FUNCTION DF_Describe& (df AS LONG)
    DF_Describe& = DFx_H&(qb_df_describe&(df))
END FUNCTION

' How often each value of a column occurs: columns "<col>" and "count", most
' frequent first.
FUNCTION DF_ValueCounts& (df AS LONG, colName AS STRING)
    DF_ValueCounts& = DFx_H&(qb_df_value_counts&(df, _OFFSET(colName), LEN(colName)))
END FUNCTION

' The different values of a column, in order of appearance, one per line
' (CHR$(10) between them); missing values are left out.
FUNCTION DF_Unique$ (df AS LONG, colName AS STRING)
    DF_Unique$ = DFx_Text$(qb_df_unique&&(df, _OFFSET(colName), LEN(colName)))
END FUNCTION

' ---------------------------------------------------------------- missing values and types

' Fills missing values. how$ is "mean", "median" (number columns), "mode" (any
' column; the smallest value when several tie) or the value itself ("0",
' "unknown"; "value:mean" fills the text mean). With cols$ = "" every column that
' fits is filled: a number fills number columns, a text fills text columns.
FUNCTION DF_FillNA& (df AS LONG, how AS STRING, OPTIONAL cols AS STRING = "")
    DF_FillNA& = DFx_H&(qb_df_fillna&(df, _OFFSET(how), LEN(how), _OFFSET(cols), LEN(cols)))
END FUNCTION

' Without the rows that have a missing value in the listed columns (all when "").
FUNCTION DF_DropNA& (df AS LONG, OPTIONAL cols AS STRING = "")
    DF_DropNA& = DFx_H&(qb_df_dropna&(df, _OFFSET(cols), LEN(cols)))
END FUNCTION

' Converts a column: kind$ "number" (an entry that is not a number is an error),
' "coerce" (it becomes missing) or "text".
FUNCTION DF_AsType& (df AS LONG, colName AS STRING, kind AS STRING)
    DF_AsType& = DFx_H&(qb_df_astype&(df, _OFFSET(colName), LEN(colName), _OFFSET(kind), LEN(kind)))
END FUNCTION

' ---------------------------------------------------------------- new columns and numbers as text

' Adds (or replaces) a column computed from others: "price * qty", "(a + b) / 2",
' "age > 30" (gives 1 or 0). Texts can be compared but not joined together.
FUNCTION DF_Compute& (df AS LONG, newCol AS STRING, expression AS STRING)
    DF_Compute& = DFx_H&(qb_df_compute&(df, _OFFSET(newCol), LEN(newCol), _OFFSET(expression), LEN(expression)))
END FUNCTION

' Adds (or replaces) a number column from numbers as text with one value per row
' (any shape line; the values count). DF_SetColumn& in 'dfai' takes a tensor.
FUNCTION DF_SetColumnValues& (df AS LONG, colName AS STRING, values AS STRING)
    DF_SetColumnValues& = DFx_H&(qb_df_set_column_values&(df, _OFFSET(colName), LEN(colName), _OFFSET(values), LEN(values)))
END FUNCTION

' A number column as numbers in text of shape (rows): "3" then one value per line.
FUNCTION DF_ColumnValues$ (df AS LONG, colName AS STRING)
    DF_ColumnValues$ = DFx_Text$(qb_df_column_values&&(df, _OFFSET(colName), LEN(colName)))
END FUNCTION

' Number columns as numbers in text of shape (rows, columns); all number columns
' when cols$ = "". A missing value is NaN.
FUNCTION DF_Values$ (df AS LONG, OPTIONAL cols AS STRING = "")
    DF_Values$ = DFx_Text$(qb_df_values&&(df, _OFFSET(cols), LEN(cols)))
END FUNCTION

' A frame of number columns from numbers in text of shape (rows, columns) or
' (rows), with one name per column ("" names them col0, col1, ...).
FUNCTION DF_FromValues& (values AS STRING, OPTIONAL colNames AS STRING = "")
    DF_FromValues& = DFx_H&(qb_df_from_values&(_OFFSET(values), LEN(values), _OFFSET(colNames), LEN(colNames)))
END FUNCTION

' One-hot columns "<col>_<value>" (1 or 0) for text columns (all of them when
' cols$ = ""); the other columns stay first. dropFirst <> 0 leaves out the first
' value of each column.
FUNCTION DF_GetDummies& (df AS LONG, OPTIONAL cols AS STRING = "", OPTIONAL dropFirst AS LONG = 0)
    DIM d AS LONG
    IF dropFirst THEN d = 1
    DF_GetDummies& = DFx_H&(qb_df_get_dummies&(df, _OFFSET(cols), LEN(cols), d))
END FUNCTION

' Replaces a text column by class numbers 0, 1, 2, ... (classes in sorted order;
' missing stays missing). DF_Classes$ then gives the class names in order, one per
' line (CHR$(10) between them): line k is the name of number k.
FUNCTION DF_LabelEncode& (df AS LONG, colName AS STRING)
    DIM h AS LONG
    h = DFx_H&(qb_df_label_encode&(df, _OFFSET(colName), LEN(colName)))
    DFx_Classes = DFx_Text$(qb_df_result_len&&)
    DF_LabelEncode& = h
END FUNCTION

' The class names of the last DF_LabelEncode&.
FUNCTION DF_Classes$ ()
    DF_Classes$ = DFx_Classes
END FUNCTION

' ---------------------------------------------------------------- combining

' Joins two frames on the key columns ("id" or "a, b"); how$ is "inner" (the
' default), "left" or "outer". The columns of a come first, then the other columns
' of b; a name in both gets _x and _y. Missing keys never match. Inner and left keep
' the order of a, outer sorts by the keys.
FUNCTION DF_Merge& (a AS LONG, b AS LONG, onCols AS STRING, OPTIONAL how AS STRING = "inner")
    DF_Merge& = DFx_H&(qb_df_merge&(a, b, _OFFSET(onCols), LEN(onCols), _OFFSET(how), LEN(how)))
END FUNCTION

' The rows of b below the rows of a (the same columns, in any order).
FUNCTION DF_Concat& (a AS LONG, b AS LONG)
    DF_Concat& = DFx_H&(qb_df_concat&(a, b))
END FUNCTION

' ---------------------------------------------------------------- cells

' A number cell (row from 0); a missing value is NaN.
FUNCTION DF_Get# (df AS LONG, rowNum AS LONG, colName AS STRING)
    DF_Get# = DFx_Num#(qb_df_get_num#(df, rowNum, _OFFSET(colName), LEN(colName)))
END FUNCTION

' A cell as text (numbers written as in a CSV file; missing is "").
FUNCTION DF_GetText$ (df AS LONG, rowNum AS LONG, colName AS STRING)
    DF_GetText$ = DFx_Text$(qb_df_get_text&&(df, rowNum, _OFFSET(colName), LEN(colName)))
END FUNCTION

' -1 when the cell is missing, else 0.
FUNCTION DF_IsNA& (df AS LONG, rowNum AS LONG, colName AS STRING)
    DIM r AS LONG
    r = qb_df_is_na&(df, rowNum, _OFFSET(colName), LEN(colName))
    DFx_Sync
    IF r > 0 THEN DF_IsNA& = -1
END FUNCTION

' Changes a number cell in place.
SUB DF_Set (df AS LONG, rowNum AS LONG, colName AS STRING, value AS DOUBLE)
    DIM r AS LONG
    r = DFx_H&(qb_df_set_num&(df, rowNum, _OFFSET(colName), LEN(colName), value))
END SUB

' Changes a text cell in place ("" makes it missing).
SUB DF_SetText (df AS LONG, rowNum AS LONG, colName AS STRING, value AS STRING)
    DIM r AS LONG
    r = DFx_H&(qb_df_set_text&(df, rowNum, _OFFSET(colName), LEN(colName), _OFFSET(value), LEN(value)))
END SUB
