' dataframe: CSV in and out, filter, sort, group by, missing values, merge,
' one-hot, cells and tensors. Every value here is exact in double precision.
$CONSOLE:ONLY
'$IMPORT:'dataframe'
'$IMPORT:'dfai'
DEFLNG A-Z
nl$ = CHR$(10)
df = DF_ParseCSV("name,age,city,salary" + nl$ + "Ann,34,Bangkok,50000" + nl$ + "Bob,28,Phuket,42000" + nl$ + "Cat,,Bangkok,61000.5" + nl$ + "Dan,45,Bangkok," + nl$ + "Eve,28," + CHR$(34) + "Chiang Mai, North" + CHR$(34) + ",39000" + nl$)
DF_Print df
PRINT DF_Shape$(df); " "; DF_Names$(df); " "; DF_Type$(df, "age"); " "; DF_Type$(df, "city")
DF_Print DF_Filter(df, "age < 40 and notna(salary)")
DF_Print DF_Sort(df, "age desc, name")
DF_Print DF_GroupBy(df, "city", "salary:sum, age:mean as mean_age, name:count")
DF_Print DF_FillNA(df, "median", "age")
DF_Print DF_DropNA(df)
DF_Print DF_Describe(DF_Select(df, "age"))
DF_Print DF_ValueCounts(df, "age")
DF_Print DF_Compute(df, "monthly", "round(salary / 12)")
regions = DF_ParseCSV("city,region" + nl$ + "Bangkok,Central" + nl$ + "Phuket,South" + nl$)
DF_Print DF_Merge(df, regions, "city", "left")
DF_Print DF_GetDummies(DF_Select(df, "name, city"), "city")
enc = DF_LabelEncode(df, "city")
PRINT DF_Classes$
DF_Print DF_Select(enc, "name, city")
PRINT DF_Get#(df, 2, "salary"); " "; DF_GetText$(df, 4, "city"); DF_IsNA(df, 2, "age")
c = DF_Copy(df)
DF_Set c, 2, "age", 31
DF_SetText c, 4, "city", "Chiang Rai"
PRINT DF_ToCSV$(c);
Tensor_Print DF_ToTensor(DF_DropNA(df), "age, salary")
DF_Print DF_FromTensor(Tensor_From("[[1, 2], [3, 4]]"), "x, y")
DF_SaveCSV c, "ml_dataframe.csv"
r = DF_ReadCSV("ml_dataframe.csv")
KILL "ml_dataframe.csv"
PRINT DF_Rows(r); DF_Get#(r, 2, "age"); " "; DF_GetText$(r, 4, "city")
