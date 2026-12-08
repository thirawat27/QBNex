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
| [`ai_spiral_nn.bas`](ai_spiral_nn.bas) | nn, tensor | A neural network learns two interleaved spirals; its decision map drawn in text |
| [`ai_shapes_cnn.bas`](ai_shapes_cnn.bas) | nn, vision | A convolutional network tells squares, crosses and diagonals apart; weights saved as safetensors |
| [`ai_classic_ml.bas`](ai_classic_ml.bas) | ml | Five models compared with cross validation, scores and feature importance, PCA and k-means groups |
| [`ai_vision_demo.bas`](ai_vision_demo.bas) | vision | Blur, Canny edges, Otsu threshold and boxes around the objects, on screen (a window; pass an image file to use your own) |
| [`ai_gpu_matmul.bas`](ai_gpu_matmul.bas) | tensor | Matrix products timed on the CPU and the GPU |
| [`ai_gpu_train.bas`](ai_gpu_train.bas) | nn | The same MLP, CNN and LSTM trained on the CPU, then on the GPU, with the same results |
| [`ai_gpt2_hf.bas`](ai_gpt2_hf.bas) | llm | GPT-2 small from Hugging Face's files, loaded with `LLM_Load` with its tokenizer, writes text on the CPU or the GPU (`ai_gpt2_hf <folder> gpu`; needs the downloaded model; other families and `.gguf` files load the same way) |
| [`ai_tools.bas`](ai_tools.bas) | ai | The AI multiplies and reads the clock through two tools of the program (needs an API key, or a local model whose template takes tools) |
| [`ai_teach.bas`](ai_teach.bas) | ai | Teaches a small local model three facts about a shop, saves what it learned and chats with it (downloads a model the first time) |
| [`ai_selfcheck.bas`](ai_selfcheck.bas) | nn, llm, vision | Checks every AI part on the CPU and the GPU against each other and prints a report to send (see [the testing guide](../../docs/manual/en/ai-testing.md)) |
| [`ai_yolo_detect.bas`](ai_yolo_detect.bas) | vision, onnx | Finds objects in a picture with a YOLO model exported to ONNX and saves it with boxes (`ai_yolo_detect yolov8n.onnx photo.jpg`) |

The programs that write files create them in the current folder and delete
them before they end. The `ai_` programs use the [package](../../docs/manual/en/packages.md)
`ai`: install it once with `qbit install ai`.

โปรแกรมทุกตัวคอมไพล์และรันได้ทันทีด้วย `qb` (โปรแกรม `ai_` ใช้ [package](../../docs/manual/th/packages.md) `ai` ติดตั้งครั้งเดียวด้วย `qbit install ai`) แต่ละไฟล์แสดงการใช้ standard library
แบบที่โปรแกรมจริงใช้ เริ่มจาก `tour.bas` เพื่อดูทุกโมดูลในไฟล์เดียว
