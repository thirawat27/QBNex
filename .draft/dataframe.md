## dataframe

<!-- docs-test: output -->
```basic
'$IMPORT:'dataframe'
DEFLNG A-Z
nl$ = CHR$(10)
df = DF_ParseCSV&("name,age,city,salary" + nl$ + "Ann,34,Bangkok,50000" + nl$ + "Bob,28,Phuket,42000" + nl$ + "Cat,,Bangkok,61000.5" + nl$ + "Dan,45,Bangkok," + nl$)
DF_Print df
PRINT DF_Shape$(df)
DF_Print DF_Filter&(df, "age > 30 and city = 'Bangkok'")
DF_Print DF_GroupBy&(df, "city", "salary:mean, name:count")
filled = DF_FillNA&(DF_FillNA&(df, "median", "age"), "mean", "salary")
DF_Print filled
Tensor_Print DF_ToTensor&(DF_DropNA&(df), "age, salary")
```

<!-- expected output -->
```text
  name   age     city   salary
0  Ann  34.0  Bangkok  50000.0
1  Bob  28.0   Phuket  42000.0
2  Cat   NaN  Bangkok  61000.5
3  Dan  45.0  Bangkok      NaN
(4, 4)
  name  age     city   salary
0  Ann   34  Bangkok  50000.0
3  Dan   45  Bangkok      NaN
      city  salary_mean  name_count
0  Bangkok     55500.25           3
1   Phuket     42000.00           1
  name  age     city        salary
0  Ann   34  Bangkok  50000.000000
1  Bob   28   Phuket  42000.000000
2  Cat   34  Bangkok  61000.500000
3  Dan   45  Bangkok  51000.166667
[[34, 50000],
 [28, 42000]]
```

A data frame is a table of named columns, like a pandas `DataFrame`: load a
CSV file, clean and explore it, and turn the numbers into tensors for the
`ml` and `nn` modules. A column holds numbers (missing values are NaN) or
text (missing values are empty). A program holds a frame as a LONG handle
(`DEFLNG A-Z` or `DIM df AS LONG`). Every function returns a new frame and
leaves its input alone, like pandas without `inplace`; only `DF_Set` and
`DF_SetText` change a cell in place. A filtered or sorted frame keeps the row
numbers it had, as pandas does (`DF_ResetIndex&` starts again at 0). A column
of whole numbers prints without decimals unless it holds a missing value.
Errors stop the program with the reason; `Tensor_Strict 0` makes failed calls
return 0 and set `LastError` instead.

Lists of columns are text: `"age, salary"`; a name with a comma goes between
backticks. The filter and compute expressions know numbers, texts in single or
double quotes, column names, `+ - * / % ^`, `abs sqrt log log10 exp round
floor ceil min max`, comparisons `= <> != < <= > >=`, `and or not`,
parentheses, `isna(col)`, `notna(col)` and `col in ('a', 'b')`. A comparison
with a missing value is false (`<>` is true). A name with spaces goes between
backticks.

- Files and text: `DF_ReadCSV&(file$[, delimiter$[, header]])` reads a CSV
  file (RFC 4180: quoted fields with commas, doubled quotes and line breaks;
  a first row of names unless `header` is 0; the delimiter is a comma,
  `";"`, `"tab"` or another character). Columns whose values are all numbers
  become number columns, the others text. An empty field and `NA`, `NaN`,
  `null`, `N/A`, `None` are missing. `DF_ParseCSV&(text$[, ...])` reads CSV
  held in a string, `DF_SaveCSV df, file$[, delimiter$]` and `DF_ToCSV$`
  write one.
- Look: `DF_Print df[, maxRows]` and `DF_Str$` give the aligned table (more
  than `maxRows`, default 10, rows show the first and last half with `...`
  between; 0 shows all), `DF_Rows&`, `DF_Cols&`, `DF_Shape$`, `DF_Names$`,
  `DF_Name$(df, i)`, `DF_Type$(df, col$)` ("number" or "text"),
  `DF_Head&(df[, n])`, `DF_Tail&`, `DF_Unique$(df, col$)` (one value per line),
  `DF_ValueCounts&` (columns `<col>` and `count`, most frequent first),
  `DF_Describe&` (count, mean, std with n - 1, min, 25%, 50%, 75%, max of the
  number columns, as pandas computes them).
- Columns and rows: `DF_Select&(df, cols$)`, `DF_Drop&`,
  `DF_Rename&(df, old$, new$)`, `DF_Filter&(df, condition$)`,
  `DF_Where&(df, maskTensor)` (rows where a tensor with one value per row is
  not 0), `DF_Sort&(df, cols$[, descending])` (`"dept, age desc"`; missing
  values last; equal rows keep their order), `DF_DropDuplicates&`.
- Statistics: `DF_GroupBy&(df, keys$, aggs$)` with `"col:func"` items, the
  functions `sum mean count size min max std median first nunique`
  (`first` is the first value that is not missing; `std` uses n - 1); the
  result columns are named `col_func`, or `"salary:mean as avg_pay"`. Groups
  come out sorted by key, rows with a missing key are left out.
- Missing values and types: `DF_FillNA&(df, how$[, cols$])` with `"mean"`,
  `"median"`, `"mode"` or the value itself (`"0"`, `"unknown"`, or
  `"value:mean"`), `DF_DropNA&(df[, cols$])`,
  `DF_AsType&(df, col$, "number"|"text"|"coerce")` (`coerce` turns text that
  is not a number into a missing value).
- New columns and tensors: `DF_Compute&(df, newCol$, expr$)` (`"price *
  qty"`, `"(a + b) / 2"`, `"age > 30"`), `DF_SetColumn&(df, col$, tensor)`,
  `DF_Column&(df, col$)` (a tensor of shape (rows)),
  `DF_ToTensor&(df[, cols$])` (a tensor (rows, columns) of the number
  columns), `DF_FromTensor&(t[, names$])`, `DF_GetDummies&(df[, cols$[,
  dropFirst]])` (one-hot columns `col_value`), `DF_LabelEncode&(df, col$)`
  (class numbers in sorted order, the names come from `DF_Classes$`, one per
  line).
- Combine: `DF_Merge&(a, b, on$[, how$])` joins on key columns (`"inner"`,
  `"left"`, `"outer"`; a name in both frames gets `_x` and `_y`; missing keys
  never match), `DF_Concat&(a, b)` puts the rows of `b` below those of `a`.
- Cells: `DF_Get#(df, row, col$)`, `DF_GetText$`, `DF_IsNA&`, `DF_Set df,
  row, col$, value`, `DF_SetText` (rows count from 0).
- `DF_Copy&`, `DF_ResetIndex&(df[, keep])`, `DF_Free`.
