# dataframe: tables for QBNex

Tables of named columns (numbers or text) like a pandas DataFrame: CSV files,
filters, sorting, group by, merge, missing values, and statistics.

```text
qbit install dataframe
```

```basic
'$IMPORT:'dataframe'
df = DF_ReadCSV("people.csv")
DF_Print DF_Sort(df, "age desc")
```

Numbers go in and out as text (`DF_Values$`, `DF_FromValues`): the shape on
the first line, then one row per line. The `dfai` module of the `ai` package
turns a frame into a tensor and back.

A program that imports the module needs the library next to it
(`qb_dataframe.dll`, `libqb_dataframe.so` or `libqb_dataframe.dylib`); `qb`
copies it there when it builds the program. The manual:
[standard library](https://github.com/thirawat27/QBNex/blob/main/docs/manual/en/stdlib.md#dataframe)
and [packages](https://github.com/thirawat27/QBNex/blob/main/docs/manual/en/packages.md).

The Rust library is the crate `qb-dataframe` (`packages/dataframe`).
License: GPL-3.0-or-later, like QBNex.
