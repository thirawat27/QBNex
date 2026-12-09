# Standard library showcase

Small console programs that use the [standard library](../../docs/manual/en/stdlib.md)
the way a real program would. Each is one `.bas` file; compile it and run it:

```bash
qb examples/stdlib/tour.bas -o tour
```

| File | Modules | What it does |
| --- | --- | --- |
| [`tour.bas`](tour.bas) | every module (`'$IMPORT:'qbnex'`) | A few lines of each module, one after another |
| [`wordfreq.bas`](wordfreq.bas) | collections, strings | Word counts as a bar chart, words only in one of two texts, a stack and a queue |
| [`inventory_json.bas`](inventory_json.bas) | json, strings | Reads a stock list, prints a table with totals, builds an indented reorder document |
| [`logscan_regex.bas`](logscan_regex.bas) | regex, collections, datetime | Pulls fields out of log lines with named groups, summarises levels and slow requests, masks user names |
| [`links_url.bas`](links_url.bas) | url, collections | Resolves the links of a page, sorts them into internal and external, edits query values, file paths as URLs |
| [`sales_csv.bas`](sales_csv.bas) | csv, path, math | Writes a CSV file with quoted cells, reads it back and prints totals per region |
| [`backup_zip_hash.bas`](backup_zip_hash.bas) | zip, hash, path | Packs files with a SHA-256 manifest, extracts them and verifies every file |
| [`thai_utf8.bas`](thai_utf8.bas) | utf8 | Thai and accented text by character, case, normalization, DOS box drawing |
| [`calendar_datetime.bas`](calendar_datetime.bas) | datetime, sys | A month calendar with ISO weeks (`calendar_datetime 2025 4`), days between dates, parsing and time zones |
| [`config_result_sys.bas`](config_result_sys.bas) | result, sys, path, collections | Loads an INI file with errors as a `Result`; environment variables and `key=value` arguments override settings |
| [`weather_http.bas`](weather_http.bas) | http, json, url | Current weather for three cities from a public web service, a POST with a header, a failed request (needs internet) |

The programs that write files create them in the current folder and delete
them before they end. Programs for machine learning and AI (tensors, neural networks,
vision, language models, the `AI` TYPE) are in the examples of the
[mlkit](https://github.com/thirawat27/mlkit/tree/main/examples) package.

โปรแกรมทุกตัวคอมไพล์และรันได้ทันทีด้วย `qb` (ตัวอย่าง machine learning และ AI อยู่ใน [mlkit](https://github.com/thirawat27/mlkit/tree/main/examples)) แต่ละไฟล์แสดงการใช้ standard library
แบบที่โปรแกรมจริงใช้ เริ่มจาก `tour.bas` เพื่อดูทุกโมดูลในไฟล์เดียว
