# แผนสร้าง: LLM ทุกแบบใน QBNex (โมเดลเปิดในเครื่อง + โมเดลผ่าน API)

> **สำหรับ AI ที่มารับงาน:** ใช้ skill `superpowers:subagent-driven-development` (แนะนำ) หรือ `superpowers:executing-plans` ทำทีละ task แต่ละขั้นมีช่อง (`- [ ]`) ให้ติ๊ก
> อ่าน "กติกาทั้งโปรเจกต์" ก่อนเริ่ม task แรกทุกครั้ง กติกาข้อนั้นนับเป็นเงื่อนไขของทุก task

**เป้าหมาย:** ให้มือใหม่คุยกับ AI ได้ในโปรแกรม BASIC 3 บรรทัด (โมดูล `ai`) โดยข้างใต้ให้ BASIC ของ QBNex (1) โหลดและรันโมเดลภาษาแบบเปิดน้ำหนักในเครื่อง ได้ทั้งตระกูล Llama, Mistral, Mixtral, Qwen2/2.5/3, Gemma, Phi-3 จากโฟลเดอร์ Hugging Face หรือไฟล์ GGUF (รวม quantization) และ (2) คุยกับโมเดลปิดหรือเซิร์ฟเวอร์ผ่าน HTTP API (Anthropic, OpenAI และเซิร์ฟเวอร์ที่ใช้รูปแบบ OpenAI, Gemini, Ollama, LM Studio, llama.cpp server)

**สถาปัตยกรรม:**
- ทาง A อยู่ใน crate `qb-ml` (`crates/runtime/ml`) เพิ่มโมเดล "decoder" ตัวใหม่ข้าง GPT-2 เดิม มีน้ำหนักเป็นของตัวเอง (f32, f16, bf16 หรือ quantized) และรันแบบ inference เท่านั้น ห่ออยู่ใน `nn::Model` ชั้นเดียว (`Layer::Decoder`) handle จึงเป็น handle ของ `nn` เหมือน GPT
- ทาง B อยู่ใน crate `qb-ext` (`crates/runtime/ext`) ข้าง HTTP client เดิม (ureq + rustls)
- ผู้ใช้เห็นทั้งสองทางเป็นของชิ้นเดียว: TYPE `AI` ในโมดูล `compiler/stdlib/ai.bas` ส่วน `llm.bas` เดิมยังเป็นชั้นล่างของทาง A

**เทคโนโลยี:** Rust (workspace เดิม), serde_json, rayon, wgpu (ฟีเจอร์ `gpu` เดิม), crate ใหม่ `minijinja` (เรนเดอร์ chat template), Python เฉพาะตอนสร้าง fixture (torch, transformers, tokenizers, sentencepiece, gguf)

**สเปก:** ไม่มีไฟล์สเปกแยก ส่วน "การตัดสินใจออกแบบ" ด้านล่างคือสเปก

## สถานะล่าสุด (2026-12-08)

**แผนนี้ทำครบทุก task แล้ว** (A1–A13, B1–B4, C1, D1–D9, Z) ช่องที่ติ๊กข้างล่างตรงกับสถานะนี้ งานที่ทำหลังจบแผนอยู่ใน "ทำแล้วหลังจบแผน" ท้ายไฟล์ งานที่ยังเปิดอยู่ดู "ถ้าจะทำต่อ" ข้างล่าง

**Branch และ commit:** ทั้งหมดอยู่บน `feat/llm-all-models` ยังไม่ได้ push และยังไม่มี PR commit รวมตามทาง (ไฟล์เดียวกันมีงานหลาย task จึงไม่ได้แยกทีละ task)

| commit | เนื้อหา |
|---|---|
| `4610bb89`, `dbde5cb8`, `7e041151` | ทาง A + D1 + D3 (qb-ml), ทาง B + A13 + D7 (qb-ext), C1 + ตัวห่อ BASIC + เอกสาร + conformance |
| `ef1c0ca1`, `1ebfb1be` | บันทึกสถานะแผน, เอกสาร `bot.Image` |
| `e4a3fae7`, `b2b8ae90` | D6 เรียกเครื่องมือ, D9 `bot.Serve` |
| `5447488d`, `b4902910` | D4 Gemma 2/3, D5 DeepSeek V2/V3, D2 น้ำหนัก quantized และ f16 บน GPU |
| `a8d8af01`, `6b279b2c`, `1bd98813` | D8 สอนโมเดลด้วย LoRA, backward เร็วขึ้น 4 เท่า, เทรน Gemma/Phi-3/Mixtral |
| `2436d741`, `1d096b1e` | adapter บน latent attention, เทรนบน GPU, GGUF YaRN ของ V3; MLA บน GPU, LoRA บน expert ของ MoE |
| `ad9b1b18`, `9c3a3e61`, `e0582c1d` | แก้จาก Task Z และจากการลองกับโมเดลจริง (ดูขั้น 1.5 ของ Task Z) |
| `cf162667` | ซ่อนส่วนคิด `<think>` ของ Qwen 3 / DeepSeek-R1 ทั้งตอน stream และในประวัติ, `bot.Use` ชื่อที่ไม่รู้จักบอกรายชื่อโมเดล, อัปเดตแผนนี้ |

**ผลตรวจล่าสุด** (ผ่าน buildlock):
- ทั้ง workspace (`target\auditz\full.ps1`): clippy `-D warnings`, `cargo test --workspace`, selfhost fixpoint, conformance 253/253, smoke ทุกตัว, `cargo check -p qb-ml -p qb-ext` บน wasm32 และ x86_64-unknown-linux-gnu ผ่านหมด
- หลัง commit สุดท้าย: `cargo test -p qb-ml` lib ผ่าน 247 (ข้าม 2), `-p qb-ext` ผ่าน 57 (ข้าม 2), `--features gpu --lib gpu::tests::` ผ่าน 38, clippy qb-ml ทั้งแบบมีและไม่มี `gpu` และ qb-web บน wasm สะอาด, conformance `ai_` 6/6 และ `ml_llm` 2/2
- เทสต์ที่ข้ามโดยตั้งใจ (`#[ignore]`): `gpt2_small_speed_on_cpu_and_gpu` (ต้องตั้ง `QBNEX_GPT2_DIR`), `real_model_with_yarn_matches_transformers` (ต้องตั้ง `QBNEX_REAL_YARN` เป็นโฟลเดอร์ที่ `make_fixtures.py real_yarn` สร้าง), `aliases_exist_online` และ `public_https` (ต้องใช้เน็ต)
- รอบล่าสุด (ซ่อนส่วนคิด): `cargo test -p qb-ml --lib llm::` ผ่าน 91 (ข้าม 2), clippy qb-ml, qb-syntax 21, setup, conformance `ai_` 6/6 และลอง Qwen3-0.6B แล้วไม่มี `<think>` หลุด

**ลองกับโมเดลจริงแล้ว (CPU และ GPU ของเครื่องนี้):** `qwen-0.5b` (qwen2.5-0.5b-instruct-q4_k_m.gguf ดาวน์โหลดไว้ที่ `%LOCALAPPDATA%\QBNex\models`) และ `D:\FortInfer\Qwen3-0.6B-Q8_0.gguf` ครอบคลุม: ดาวน์โหลดครั้งแรกและไม่โหลดซ้ำ, ตอบทีละ token (~21 token/วินาทีบน CPU, ~30 บน GPU), ภาษาไทย, GPU ตอบตรงกับ CPU ทุกตัวอักษร, เรียกเครื่องมือ, `bot.Serve` ทั้ง REST และ client QBNex, สอนภาษาไทยบน GPU แล้วบันทึกและโหลด skill กลับมา, `ai_teach.bas` (30 epoch 208 วินาที, รันครั้งที่สองโหลด skill ใน 2 วินาที), `ai_tools.bas`, `ai_selfcheck` 8/8, บอตสองตัวคุยกัน, error ห้าแบบที่ไม่ทำโปรแกรมพัง สูตรทดสอบ: เขียนโปรแกรม `.bas` สั้นๆ ในโฟลเดอร์ชั่วคราว คอมไพล์ด้วย `D:\QBNex-Rust\qb.exe x.bas -o x.exe` แล้วป้อนคำถามทาง stdin (ตัวอย่างที่มี `LINE INPUT` ใช้ `"q1`nq2`nbye" | .\x.exe` ได้)

### ถ้าจะทำต่อ

งานค้างที่ควรทำต่อก่อนเรื่องอื่น:
- [x] `bot.Serve` (`llm/serve.rs`) ส่งส่วนคิด `<think>...</think>` ของ Qwen 3 / DeepSeek-R1 แยกเป็น `reasoning_content` แบบ llama.cpp ทั้งแบบปกติและ stream (`content` ไม่มีส่วนคิด, ส่วนคิดว่างจาก `/no_think` ไม่ส่ง field นี้) และแก้ช่องว่างก่อน `<think>` ที่เคยหลุดไปในคำตอบ เทสต์ `served_reasoning_goes_apart_from_the_answer` ลองกับ Qwen3-0.6B แล้ว stream ได้ตรงกับแบบปกติทุกตัวอักษร
- [x] repetition penalty แบบ Hugging Face (คะแนนบวกหาร คะแนนลบคูณ ทุก token ที่อยู่ในลำดับแล้ว รวม prompt): `bot.Option "repetition_penalty"`, พารามิเตอร์ท้าย `LLM_Generate$`/`LLM_GenerateIds&`, และ `repetition_penalty`/`repeat_penalty` ใน request ของ `bot.Serve` ค่าเริ่มต้น 1 (ปิด) ผลเดิมไม่เปลี่ยน ลอง `qwen-0.5b` ที่ temperature 0 "Write a long list of fruits.": ค่า 1 วน Kiwi/Mango/Papaya/Guava ไม่จบ ค่า 1.2 ไม่วน ยังไม่ส่งค่านี้ไปบริการ API (ตั้งกับบอต API จะได้ error เหมือน `top_k`)
- [x] ลองของจริงแล้ว (2026-12-08): `bot.Serve` กับ `qwen-0.5b` แบบ stream พร้อม `tools` (เรียก multiply ถูก ส่งผลกลับแล้วตอบ 7006652), `api_key` (ไม่มีหรือผิดได้ 401), `listen` `0.0.0.0` (ต่อผ่าน IP ในเครือข่ายได้ มีคำเตือน); `bot.Image` กับบอตในเครื่องได้ error ที่บอกให้ใช้บริการ API; `bot.History` บันทึกไฟล์แล้วอีกโปรแกรม `bot.Restore` กับ Qwen3 จำชื่อได้; คำถามยาว: เจอว่า prompt 15k token บน GPU 4 GB ทำโปรแกรมพัง (Out of Memory เพราะคำนวณทั้ง prompt ในรอบเดียว) → แก้ให้ป้อนทีละ 512 token (`Decoder::prefill`) หลังแก้ตอบถูก แต่ GPU ใช้ 214 วินาทีกับ 15k token ช้ากว่า CPU ต่อ token (ไปดูในงานประสิทธิภาพ), ~29k token (ใกล้ context 32k ของ qwen-0.5b) บน CPU ตอบถูกใน 659 วินาที; คำเตือนหน่วยความจำไม่พอมีแค่เทสต์หน่วย (ลองจริงต้องกิน RAM เครื่องจนเหลือไม่ถึงขนาดโมเดล) และยังไม่เช็กหน่วยความจำของ GPU
- API จริงของ Anthropic/OpenAI/Gemini ยังไม่ได้ลอง (เครื่องนี้ไม่มี key) CI ของ thirawat27/QBNex#19 บน Linux x64/arm64 และ macOS arm64 ผ่านหมด
- push branch และเปิด PR เข้า `main` เมื่อเจ้าของสั่ง

เริ่มงานใน session ใหม่:
1. `git log --oneline -3` ต้องเห็น `cf162667` (หรือใหม่กว่า) บน `feat/llm-all-models` ไฟล์ `examples/showcase/README.md` ที่แก้ค้างและ `examples/showcase/solarsystem_life.bas` เป็นงานของเจ้าของ ไม่ใช่ของแผนนี้ ห้าม commit ไปด้วย (ให้ `git add` เฉพาะไฟล์ที่แตะเอง)
2. สคริปต์ตรวจที่ใช้แล้วอยู่ใน `target\auditz\`: `full.ps1` ตรวจทั้ง workspace (~25 นาที), `fix2.ps1` ชุดก่อน commit (clippy, test qb-ml + qb-ext, conformance `ai_`/`ml_llm`), `fix3.ps1` ชุดเล็กหลังแก้ `ai.bas` (gen-library, test `llm::`, clippy, qb-syntax, setup, conformance `ai_`) คัดลอกแล้วแก้ได้ รันผ่าน buildlock ตามกติกา
3. ลองกับโมเดลจริงได้โดยไม่ต้องดาวน์โหลด: `bot.Use "qwen-0.5b"` (มีในแคชแล้ว) หรือ `bot.Use "D:\FortInfer\Qwen3-0.6B-Q8_0.gguf"` ถ้าจะดาวน์โหลดโมเดลอื่น (`qwen-1.5b`, `llama-1b`, `llama-3b` หรือ `hf:`) ต้องถามเจ้าของก่อนทุกครั้ง

ยังไม่ได้ทดสอบ (ทำได้เลยถ้าเจ้าของสั่งทดสอบต่อ):
- `LLM_Load` ด้วยโฟลเดอร์ Hugging Face จริง (ยังลองแค่ GGUF), ตัวเลือก `q8_0` ตอนโหลดโฟลเดอร์, `ai_gpt2_hf.bas` (ต้องมีไฟล์ GPT-2)
- โมเดลใหญ่ขึ้นและความยาวคำถามใกล้ context, หน่วยความจำไม่พอ (คำเตือนตอนโหลด), ดาวน์โหลดขาดกลางทางแล้วต่อ

ข้อจำกัดที่รู้และยังไม่ได้ทำ (ไม่อยู่ในแผน ทำเมื่อเจ้าของสั่ง):
- [x] น้ำหนักบน GPU มี kernel ครบทุกชนิดแล้ว: เพิ่ม Q2_K, Q3_K, Q8_K, Q8_1, IQ4_NL, IQ4_XS, IQ2_XXS, IQ2_XS, IQ2_S, IQ3_XXS, IQ3_S, IQ1_S, IQ1_M (ตาราง grid วางไว้หน้าข้อมูลใน buffer ของแต่ละ matrix ที่เป็น IQ แบบมีตาราง 33,920 ไบต์) `quantized_matvec_on_the_gpu_matches_the_cpu` เทียบทุกชนิดกับ dequant ของ CPU ด้วยบล็อกสุ่ม และ tiny_llama Q2_K / IQ4_XS รันบน GPU ตรงกับ CPU ยังไม่ได้ลองกับไฟล์โมเดลจริงของชนิดเหล่านี้ (ในเครื่องไม่มี)
- ลองกับน้ำหนักจริง (GGUF Q4_K_M บน CPU, temperature 0, ถาม "What is the capital of France? Answer in one short sentence."): Llama 3.2 1B Instruct ตอบ "The capital of France is Paris." (8 token), Phi-3.5 mini ตอบ "Paris is the capital of France." (9 token), Gemma 3 1B ตอบ "Paris is the capital of France." (8 token, 1.3 วินาทีรวมโหลด) หลังแก้ชื่อ tensor `post_attention_norm` ที่ทำให้ GGUF ของ Gemma 2/3 จริงทุกไฟล์โหลดไม่ได้, DeepSeek-R1-Distill-Qwen 1.5B คิดเป็นเหตุผลถูกทาง (Paris) จนครบ `max_tokens` 120 ก่อนจบ `</think>`; ยังไม่ได้ลอง Mistral, Mixtral, DeepSeek V2/V3 ตัวจริง (ใหญ่) และยังไม่ได้ลอง API จริงของ Anthropic/OpenAI/Gemini (ใช้เซิร์ฟเวอร์จำลอง) เพราะเครื่องนี้ไม่มี key
- Linux และ macOS: CI ของ PR #19 ผ่านบน Linux x64/arm64 และ macOS arm64 (ยังไม่ได้ลองโมเดลจริงบนเครื่องจริง)
- [x] เทรนบน GPU เร็วขึ้น: profile แล้วพบว่า 100% ของเวลา GPU อยู่ที่ `qmatvec_t`/`qmatvec` ที่คลายน้ำหนักซ้ำทุกแถว ตอนนี้เมื่อมีตั้งแต่ 8 แถว matrix ที่ packed จะถูกคลายเป็น f32 ครั้งเดียว (`kernels::dequant`) แล้วคูณด้วย gemm แบบ tile (ใช้กับ prefill ด้วย ยกเว้นชั้น output ที่ใหญ่เกิน 2^26 ค่า) Qwen 2.5 0.5B q4_k_m สามตัวอย่าง 12 step: 6.05 → 1.31 วินาทีต่อ step (รวม 72 → 16 วินาที) วัดด้วย `examples/train_bench.rs`
- โมเดลเล็ก (0.5B) ที่ temperature 0 พูดวนจนครบ `MaxTokens` และทำตาม system prompt ได้ไม่ดี เป็นขีดความสามารถของโมเดล แก้ได้ด้วย `repetition_penalty`
- งานต่อยอดท้ายไฟล์: โมเดล vision ในเครื่อง, ตระกูล RWKV/Mamba/Falcon/T5

---

## กติกาทั้งโปรเจกต์ (บังคับทุก task)

- **Shell:** ใช้ PowerShell เท่านั้น ห้ามใช้ Git Bash (ทำ RAM เต็มบนเครื่องนี้)
- **งานหนักผ่าน buildlock:** `cargo build/test/clippy`, `scripts\setup_win.cmd`, conformance ห้ามรันตรงๆ ให้เขียนสคริปต์ `.ps1` ที่ไม่รับพารามิเตอร์ไว้ใน `target\<ชื่องาน>\` แล้วสั่ง
  ```powershell
  Start-Process pwsh -WindowStyle Hidden -ArgumentList '-NoProfile','-File','D:\QBNex-Rust\.claude\buildlock.ps1','-Name','<ชื่องาน>','-Script','D:\QBNex-Rust\target\<ชื่องาน>\run.ps1'
  ```
  ผลอยู่ที่ `$env:TEMP\buildlock-<ชื่องาน>.log` ในสคริปต์ให้ทุกโปรแกรมรับ stdin จาก NUL เช่น `cmd /c "cargo test -p qb-ml --lib llm:: < NUL"` ถ้าไม่มี `.claude\buildlock.ps1` ให้คัดลอกจาก `C:\Users\NritroV16\.claude\buildlock.ps1`
- **ตรวจเฉพาะส่วนที่แตะ:** แต่ละ task รัน `cargo test -p <crate> <ตัวกรอง>` กับ `cargo clippy -p <crate> --all-targets -- -D warnings` ของ crate นั้น ส่วนชุดเต็มรันครั้งเดียวใน Task Z
- **Conformance ใช้ `qb.exe` ที่ root:** แก้ runtime แล้วต้องรัน `scripts\setup_win.cmd` (ตั้ง `QBNEX_CI=1`) ก่อน conformance ในสคริปต์ buildlock เดียวกัน และให้เรียก `D:\QBNex-Rust\qb.exe` ด้วยพาธเต็ม (`qb.exe` เปล่าๆ อาจไปเจอเวอร์ชันที่ติดตั้งไว้)
- **ข้ามแพลตฟอร์ม:** ทุกอย่างต้องใช้ได้บน Windows, Linux และ macOS ห้ามใช้ API เฉพาะ Windows ห้ามใช้ mmap หรือ crate ที่มีโค้ด C ส่วนที่ใช้ network ต้องมีกิ่ง `cfg(target_arch = "wasm32")` ที่คืน error แบบเดียวกับ `http::request`
- **ห้ามเขียนรหัสอ้างอิงงาน** (เช่น `L-01`, `D-24`, `Task A3`) ในโค้ดหรือคอมเมนต์ ให้เขียนเหตุผลเป็นคำพูดแทน
- **ไม่ต้องรักษาชื่อเก่า:** ยังไม่มีผู้ใช้ เปลี่ยนชื่อ API ได้เลยโดยไม่ต้องทำ alias (เช่น `LLM_LoadGPT2` หายไปแล้วใช้ `LLM_Load` แทน) แต่ถ้าจะ*ตัดฟีเจอร์ทิ้ง* ต้องถามเจ้าของก่อน
- **เอกสาร:** แก้ `docs/manual/en/stdlib.md` และ `docs/manual/th/stdlib.md` เฉพาะบรรทัดที่เกี่ยวข้อง ห้ามเขียนใหม่ทั้งไฟล์ เวอร์ชัน QBNex ในเอกสารให้เขียนแค่ major (`2.x.x`) หรือไม่เขียนเลย
- **ตารางชื่อสำหรับ hover/completion:** ทุกครั้งที่แก้ `compiler/stdlib/*.bas` ให้รัน `pwsh crates/compiler/syntax/tools/gen-library.ps1` แล้ว commit `crates/compiler/syntax/src/library_data.rs` ไปพร้อมกัน
- **ข้อความ commit:** ห้ามมีบรรทัด "🤖 Generated with Claude Code"
- **ฟังก์ชัน FFI ที่ export:** ฝั่ง qb-ml เขียนไว้ใน `crates/runtime/ml/src/ffi/<โมดูล>.rs` ส่วนฝั่ง qb-ext **ต้อง**อยู่ใน `crates/runtime/ext/src/ffi.rs` เพราะ `crates/engine/exec/build.rs` สแกน export ของ qb-ext จากไฟล์นั้นไฟล์เดียว รูปแบบต้องเป็น `pub extern "C" fn qb_...` หรือ `pub unsafe extern "C" fn qb_...` ในบรรทัดเดียว
- **Fixture:** สร้างด้วยสคริปต์ Python ใน `crates/runtime/ml/tests/llm/make_fixtures.py` (ต่อจากของเดิม) โมเดลทั้งหมดสุ่มน้ำหนักเองและมีขนาดเล็กมาก (ไฟล์ละไม่เกิน ~300 KB) ไม่ดาวน์โหลดอะไร ห้าม commit โมเดลจริง

## การตัดสินใจออกแบบ (ใช้แทนสเปก)

1. **โมเดลที่รองรับ (ทาง A)** อ่านจาก `model_type` ใน `config.json` หรือ `general.architecture` ใน GGUF

   | ชื่อ | HF `model_type` | GGUF arch | จุดที่ต่างจาก Llama |
   |---|---|---|---|
   | Llama 1/2/3/3.1/3.2, TinyLlama, SmolLM | `llama` | `llama` | rope_scaling แบบ `llama3` |
   | Mistral | `mistral` | `llama` | `sliding_window` |
   | Mixtral | `mixtral` | `llama` (มี `expert_count`) | MoE top-k |
   | Qwen2 / Qwen2.5 | `qwen2` | `qwen2` | bias ที่ q, k, v (o ไม่มี) |
   | Qwen3 | `qwen3` | `qwen3` | RMSNorm ต่อหัวที่ q, k (`q_norm`, `k_norm`) และ `head_dim` แยก |
   | Gemma (รุ่นแรก) | `gemma` | `gemma` | norm คูณ `(1 + w)`, คูณ embedding ด้วย `sqrt(dim)`, ใช้ GELU-tanh, tied เสมอ |
   | Phi-3 / Phi-3.5 / Phi-4-mini | `phi3` | `phi3` | `qkv_proj` กับ `gate_up_proj` รวมเป็นก้อนเดียว และ `partial_rotary_factor` |
   | GPT-2 (มีอยู่แล้ว) | `gpt2` | — | ใช้ `load_gpt2` เดิม |

   ทาง D เพิ่ม Gemma 2/3 (D4), DeepSeek V2/V3 (D5) และ rope แบบ `yarn`/`longrope`/`linear`/`dynamic` (D3) ระหว่างที่ task เหล่านั้นยังไม่เสร็จ และสำหรับตระกูลที่ไม่อยู่ในแผน (RWKV, Mamba, Falcon ฯลฯ) ต้อง error ทันตอนโหลด พร้อมบอกชื่อสิ่งที่ไม่รองรับ
2. **Inference อย่างเดียว:** เทรนโมเดล decoder ไม่ได้ `NN_Optimizer` บน decoder ต้อง error ว่า "a loaded decoder model cannot be trained" แต่ `NN_Forward` ใช้ได้ (คืน logits แบบไม่บันทึก gradient)
3. **น้ำหนัก:** เก็บใน `Matrix` ที่คงชนิดเดิมไว้ (F32/F16/BF16/Q8_0/Q4_0/Q4_K/Q5_K/Q6_K) แล้วแปลงเป็น f32 ทีละบล็อกตอนคูณ ไม่แปลงทั้งก้อนตอนโหลด ตอนโหลดจาก safetensors ใช้ตัวเลือก `"q8_0"` เพื่อ quantize ระหว่างโหลดได้ ส่วน GGUF ชนิดอื่นนอกจากนี้ต้อง error บอกชื่อชนิด
4. **อ่าน safetensors ทีละ tensor** (seek แล้ว read) เพื่อไม่ให้ไฟล์ทั้งไฟล์กับสำเนา f32 อยู่ในหน่วยความจำพร้อมกัน
5. **Tokenizer** มีสามแบบ
   - byte-level BPE เดิม เพิ่ม pre-tokenizer แบบ Llama 3 และแบบ Qwen2
   - BPE แบบ SentencePiece จาก `tokenizer.json` (Metaspace `▁` + byte_fallback)
   - SPM ที่เลือก merge ตามคะแนน จาก GGUF `tokenizer.ggml.model = "llama"`

   ตระกูล Unigram (T5) ไม่รองรับ
6. **Chat template** เรนเดอร์ Jinja จริงด้วย crate `minijinja` (เปิด `pycompat` จาก `minijinja-contrib`) ไม่เขียนเทมเพลตแต่ละตระกูลเอง แหล่งเทมเพลตคือ `tokenizer_config.json` → `chat_template` หรือ GGUF → `tokenizer.chat_template`
7. **BASIC API ทาง A (ชั้นล่าง `llm`):** `LLM_Load` ใช้ได้ทุกแบบ (โฟลเดอร์ HF รวม GPT-2, ไฟล์ `.gguf`, `hf:...` หรือชื่อย่อในตัวอย่าง `qwen-0.5b`) และมาแทน `LLM_LoadGPT2` ส่วน `LLM_LoadTokenizer` อ่าน `.gguf` ได้ด้วย ฟังก์ชันใหม่คือ `LLM_Info$` และ `LLM_ChatPrompt$` (ดูข้อความที่เทมเพลตสร้าง) ส่วน `LLM_SaveGPT2` คงไว้ตามเดิม การ*คุย*กับโมเดล (ประวัติ, stream) ไม่มีใน `llm` แต่อยู่ใน TYPE `AI` (ข้อ 10) ซึ่งรับ handle ของ `llm` ได้ด้วย `bot.UseModel m`
8. **ทาง B:** เขียนใน Rust (qb-ext) เพราะต้องประกอบและแยก JSON ของ 3 รูปแบบและอ่าน SSE ไม่มีโมดูล BASIC แยก ผู้ใช้เข้าถึงผ่าน TYPE `AI` ของโมดูล `ai` เท่านั้น (คำสั่งชุดเดียวกับโมเดลในเครื่อง) ส่วน key อ่านจาก env ตาม preset หรือตั้งด้วย `bot.Key "..."` ห้าม key ไปโผล่ใน error, log, `LastError` หรือ `bot.Info`
9. **ค่าเริ่มต้นของ Anthropic:** model `claude-opus-5-5`, header `anthropic-version: 2026-10-21`, `max_tokens` 16000 (ถ้า stream ใช้ 64000) **ห้ามส่ง** `temperature`/`top_p`/`top_k` เพราะ API เวอร์ชันนี้ตอบ 400 ถ้าผู้ใช้ตั้ง temperature ไว้ ให้ข้ามโดยไม่ต้องแจ้ง (เขียนไว้ในเอกสาร)
10. **ใช้งานง่ายเป็นเป้าหมายหลัก** ผู้ใช้ QBNex ส่วนใหญ่ไม่รู้จัก tokenizer, chat template หรือ quantization ดังนั้นมีสามชั้น
    - **ชั้นง่าย: TYPE `AI` ในโมดูล `ai`** (`'$IMPORT:'ai'`) คำสั่งชุดเดียวใช้ได้ทั้งโมเดลในเครื่องและโมเดลผ่าน API เป้าหมายคือคุยกับ AI ได้ในโปรแกรม 3 บรรทัด
      ```basic
      '$IMPORT:'ai'
      DIM bot AS AI
      bot.Say "สวัสดี แนะนำตัวหน่อย"      ' ข้อความไหลขึ้นจอทีละคำ และจำบทสนทนาไว้คุยต่อ
      ```
      ไม่ได้สั่ง `bot.Use` = เลือกบริการให้เอง (ข้อ 11) อยากเจาะจงก็เพิ่มบรรทัดเดียว เช่น `bot.Use "anthropic"`, `bot.Use "ollama:llama3.2"`, `bot.Use "qwen-0.5b"` (ดาวน์โหลดโมเดลเล็กมารันในเครื่อง)
    - **ชั้นล่าง:** `llm` (โหลดโมเดล, ดูเทมเพลต, generate ดิบ) และ tensor/nn เดิม สำหรับคนที่อยากคุมเองทีละขั้น

    กติกาความง่ายที่ทุก task ต้องทำตาม
    - **ไม่ต้องรู้ว่ามี tokenizer:** `LLM_Load` แนบ tokenizer ที่อยู่ในโฟลเดอร์หรือในไฟล์ GGUF ไว้กับโมเดลให้เอง ฟังก์ชันที่รับ `tok` ให้ส่ง `0` เพื่อใช้ tokenizer ของโมเดล
    - **ค่าเริ่มต้นใช้ได้ทันที:** temperature 0.7, top-k 40, top-p 0.95, ความยาวคำตอบสูงสุด 512 token (local) และค่าตามข้อ 9 (API) ไม่มีพารามิเตอร์บังคับนอกจากชื่อบริการ/โมเดล
    - **เลือกอุปกรณ์ให้เอง:** ถ้ามี GPU และน้ำหนักเป็น f32/f16/bf16 ให้ขึ้น GPU อัตโนมัติ ไม่งั้นใช้ CPU ผู้ใช้บังคับได้ด้วย options `"cpu"`/`"gpu"`
    - **ไม่มีเทมเพลตก็ยังคุยได้:** โมเดลที่ไม่มี chat template ใช้รูปแบบสำรอง `"{system}\n\nUser: {text}\nAssistant:"` และหยุดเมื่อเจอ `"\nUser:"` หรือ eos ส่วน `LLM_Info$` บอกว่าใช้รูปแบบสำรองอยู่
    - **ข้อความ error บอกวิธีแก้เสมอ** เช่น `no API key: set the ANTHROPIC_API_KEY environment variable or the "key" setting`, `model file not found: x.gguf`, `this model needs about 6.1 GB of memory, only 3.9 GB is free: try a smaller or a q4 model` (อันหลังเป็นคำเตือนก่อนโหลด ไม่บล็อก ถ้าอ่านหน่วยความจำว่างของระบบไม่ได้ ให้ข้ามการเตือน)
    - **ดาวน์โหลดโมเดลให้เอง:** `hf:owner/repo/file.gguf` และ `hf:owner/repo` (ทั้งโฟลเดอร์ safetensors) ดาวน์โหลดเก็บใน cache ครั้งเดียว ครั้งถัดไปใช้ของเดิม
    - **ภาษาไทยต้องไม่แตก:** ข้อความที่ stream ออกมาทีละ token ต้องไม่ตัดกลางตัวอักษร UTF-8
11. **รูปแบบของ TYPE `AI`: อ่านง่ายแบบ Python แต่เป็น BASIC** ใช้ [method call บน TYPE](../../manual/en/language.md) ที่ภาษามีอยู่แล้ว (`bot.Say "x"` = `AI_Say bot, "x"`) แบบเดียวกับ `List`/`Dict` ของ `collections`
    - **วัตถุ ไม่ใช่ handle:** `DIM bot AS AI` แล้วใช้ `bot.` ทุกอย่าง ไม่มีเลข handle ให้ผู้ใช้ถือ ไม่ต้องเปิด/ปิด (เทียบ Python `bot = AI()`) ทำอาร์เรย์ `DIM team(1 TO 3) AS AI` หรือส่งเข้า `SUB Talk (b AS AI)` ได้ตามปกติของ TYPE
    - **คำสั่งเป็น statement แบบ BASIC:** ตั้งค่าด้วยคำสั่งที่มีอาร์กิวเมนต์ตามแบบ `COLOR 14`/`WIDTH 80` คือ `bot.Temperature 0.2`, `bot.MaxTokens 800`, `bot.System "ตอบสั้นๆ"` ไม่ใช่ `Set(name$, value$)` ที่ต้องจำชื่อเป็นสตริง ส่วนที่คืนค่าเป็นฟังก์ชันแบบ Python `PRINT bot.Ask("2+2?")`
    - **สตริงเดียวบอกว่าคุยกับใคร** (เทียบ LiteLLM `"provider/model"` แต่ใช้ `:` เพราะชื่อ repo ของ HF มี `/`): `bot.Use "<บริการ>"` หรือ `"<บริการ>:<โมเดล>"` แยกที่ `:` ตัวแรกเท่านั้น (ชื่อโมเดล Ollama อย่าง `llama3.2:3b` จึงใช้ได้) ถ้าส่วนหน้า `:` ไม่ใช่ชื่อบริการ ให้ตีความตามลำดับ: `hf:...` → ดาวน์โหลด, ชื่อย่อในตาราง (`qwen-0.5b` ฯลฯ) → ดาวน์โหลด, อย่างอื่น → พาธไฟล์/โฟลเดอร์ในเครื่อง (`C:\models\x.gguf` มีส่วนหน้าเป็นอักษรเดียวจึงเป็นไดรฟ์ ไม่ใช่บริการ)
    - **ไม่มี JSON, ไม่มี suffix แปลก:** ประวัติบทสนทนาสะสมให้เอง ใส่ตัวอย่างเองได้ด้วย `bot.Add "user", "..."` / `bot.Add "ai", "..."` (รับ `"assistant"` ด้วย) ค่าตัวเลขที่คืนเป็น LONG ธรรมดา ไม่มี `&&`/`%` ผู้ที่อยากเก็บบทสนทนาลงไฟล์ใช้ `bot.History` (JSON) กับ `bot.Restore json$` ได้ แต่ไม่บังคับ
    - **ขี้เกียจโหลด (lazy):** `bot.Use` แค่จำและตรวจรูปแบบสตริง (ชื่อบริการผิดตั้ง error ทันที) การโหลด/ดาวน์โหลดจริงเกิดตอนถามครั้งแรก การตั้งค่าจึงสั่งก่อนหรือหลัง `Use` ก็ได้ ใครอยากโหลดตอนนี้เลย (แสดงข้อความ "กำลังโหลด" เองหรือจับ error แต่เนิ่นๆ) สั่ง `bot.Load`
    - **เลือกบริการให้เอง** เมื่อไม่ได้สั่ง `Use`: ใช้ env `QBNEX_AI` (สตริงแบบเดียวกับ `Use`) ถ้าไม่มี ให้ใช้บริการแรกที่มี key ใน env ตามลำดับ anthropic → openai → gemini ถ้าไม่มีเลย error `no AI service chosen: write bot.Use "qwen-0.5b" to run a small model on this computer, or set ANTHROPIC_API_KEY, OPENAI_API_KEY or GEMINI_API_KEY` (openai ต้องรู้ชื่อโมเดล จึงใช้ env `OPENAI_MODEL` ถ้าไม่มีให้ข้าม openai ไป)
    - **error แบบไม่ทำโปรแกรมพัง แต่ไม่เงียบ:** `bot.Ask` คืน `""`, `bot.Say` พิมพ์ `[AI error] ...` ขึ้นจอ ทั้งสองตั้ง `bot.Error` (สตริงของบอตตัวนั้น `""` = ไม่มี error) และ `LastError` ของ stdlib เหมือนโมดูลอื่น (ภาษายังไม่มี `_THROW` ให้ BASIC โยน error พร้อมข้อความเองได้ จึงไม่ใช้ `ERROR`)
    - **ชื่อ method ต้องไม่ใช่คีย์เวิร์ดของ BASIC เท่าที่เลี่ยงได้** (`Next`, `Print`, `Open`, `Close`, `Input` ห้ามใช้) ยกเว้น `System` ซึ่งเป็นคำที่คนรู้จักที่สุด: Task C1 ขั้นแรกต้องตรวจว่า `bot.System "x"` คอมไพล์ได้ ถ้าไม่ได้ให้ใช้ชื่อ `Persona` แทนทั้งแผน
    - **ชื่อ field ของ TYPE ต้องไม่ชนชื่อ method** เพราะ field ชนะเสมอ (language.md "Method calls on TYPE values") ให้ field ขึ้นต้นด้วย `Ai` (`AiKind`, `AiHandle`) ซึ่งไม่ใช่ชื่อ method ใด

## จุดที่ต้องระวังเป็นพิเศษ (ยังไม่มีเทสต์ไหนครอบคลุมโดยตรง จึงเพิ่มเทสต์ไว้ใน task ที่เป็นเจ้าของ)

1. **Prompt ยาวเกิน context ระหว่าง generate:** ต้องไม่ panic ให้ตัด prompt เหลือ 3/4 ท้ายของหน้าต่างแล้วทำต่อ (เทสต์ `decoder_generation_past_the_context_keeps_going` อยู่ใน Task A5)
2. **ไฟล์ GGUF ที่เสียหรือถูกตัดท้าย** (offset เกินขนาดไฟล์, dims เป็น 0, string ยาวผิด) ต้องได้ error ที่อ่านรู้เรื่อง ห้าม panic หรือจองหน่วยความจำมหาศาล (`gguf_truncated_file_is_an_error` อยู่ใน Task A7)
3. **ข้อความไทย/อีโมจิ/ไบต์แปลกๆ กับ tokenizer แบบ SentencePiece:** encode แล้ว decode ต้องได้ข้อความเดิม (byte_fallback) (`spm_round_trips_thai_and_emoji` อยู่ใน Task A6)
4. **API ตอบ error หรือ refusal หรือ JSON ผิดรูป:** ต้องได้ `Err` ที่มีชื่อบริการ, status และข้อความ โดยไม่มี key อยู่ในนั้น (`errors_never_contain_the_key` อยู่ใน Task B2)
5. **Stream ขาดกลางทาง** (เซิร์ฟเวอร์ปิด socket ก่อน `[DONE]`/`message_stop`): stream ต้องจบ (`done()` ฝั่ง Rust เป็นจริง, `bot.More` คืน 0) และ `bot.Error` ต้องบอกว่าขาด ห้ามค้าง (`stream_cut_short_ends_with_an_error` อยู่ใน Task B3)
6. **token ที่ตัดกลางตัวอักษรไทย** (BPE แบบไบต์ทำให้หนึ่งตัวอักษรอยู่คนละ token): ชิ้นที่ stream ออกไปต้องเป็น UTF-8 ที่สมบูรณ์เสมอ (`stream_never_splits_a_character` อยู่ใน Task A12)
7. **ดาวน์โหลดค้างครึ่งทางหรือเน็ตหลุด:** ไฟล์ครึ่งๆ ต้องไม่ถูกใช้เป็นโมเดล ครั้งต่อไปต้องดาวน์โหลดใหม่หรือต่อจากเดิมได้ (`interrupted_download_is_not_used` อยู่ใน Task A13)

---

## แผนผังไฟล์

| ไฟล์ | หน้าที่ |
|---|---|
| `crates/runtime/ml/src/llm/arch.rs` (ใหม่) | `DecoderConfig` และการอ่าน config HF/GGUF |
| `crates/runtime/ml/src/llm/weights.rs` (ใหม่) | `Matrix` (ชนิดน้ำหนัก, dequant, คูณ), quantize Q8_0 |
| `crates/runtime/ml/src/llm/decoder.rs` (ใหม่) | `Decoder`, KV cache แบบ GQA, inference บน CPU, MoE |
| `crates/runtime/ml/src/llm/decoder_gpu.rs` (ใหม่) | inference บน GPU สำหรับ F32/F16/BF16 |
| `crates/runtime/ml/src/llm/gguf.rs` (ใหม่) | อ่าน GGUF: header, metadata, tensor, tokenizer |
| `crates/runtime/ml/src/llm/spm.rs` (ใหม่) | tokenizer SPM แบบใช้คะแนน |
| `crates/runtime/ml/src/llm/template.rs` (ใหม่) | เรนเดอร์ chat template ด้วย minijinja |
| `crates/runtime/ml/src/llm.rs` | Tokenizer (ชนิดใหม่, BOS, stop), ส่งต่อ `generate`/`logits` ไปที่ decoder, `load` รวม |
| `crates/runtime/ml/src/io.rs` | `read_safetensors_raw` (อ่านทีละ tensor และคงชนิดเดิม) |
| `crates/runtime/ml/src/nn.rs` | `Layer::Decoder(Arc<Decoder>)` |
| `crates/runtime/ml/src/gpu/kernels.rs`, `gpu/shaders.rs` | kernel ใหม่ของ decoder |
| `crates/runtime/ml/src/ffi/llm.rs` | export ใหม่และเปลี่ยนชื่อ |
| `crates/runtime/ml/tests/llm/make_fixtures.py` + โฟลเดอร์ fixture ใหม่ | ค่าอ้างอิงจาก transformers, tokenizers, sentencepiece, gguf |
| `compiler/stdlib/llm.bas` | ตัวห่อ BASIC ของทาง A |
| `crates/runtime/ext/src/chat.rs` (ใหม่) | preset, ประกอบ request, แยก reply, SSE, stream ในเธรด |
| `crates/runtime/ext/src/http.rs` | `request_stream` และ `testserver::start_scripted` |
| `crates/runtime/ext/src/ffi.rs` | export `qb_ext_chat_*`, `qb_ext_hub_*` |
| `crates/runtime/ext/src/hub.rs` (ใหม่) | ดาวน์โหลด `hf:`, cache โมเดล, ตารางชื่อย่อ |
| `crates/runtime/ml/src/llm/bot.rs` (ใหม่) | `LocalBot`: ประวัติ, การตั้งค่า, คำตอบ และ stream ของโมเดลในเครื่อง |
| `compiler/stdlib/ai.bas` (ใหม่) | TYPE `AI`: คำสั่งชุดเดียวสำหรับโมเดลในเครื่องและ API |
| `crates/runtime/ml/src/llm/iq_tables.rs` (ใหม่) | ตาราง grid ของ IQ quantization (คัดจาก ggml) |
| `crates/runtime/ml/src/llm/mla.rs` (ใหม่) | Multi-head Latent Attention ของ DeepSeek |
| `crates/runtime/ml/src/llm/lora.rs`, `llm/decoder_train.rs` (ใหม่) | adapter LoRA และ forward สำหรับเทรน |
| `crates/runtime/ext/src/serve.rs` (ใหม่, หรือใน qb-ml ตาม D9) | เซิร์ฟเวอร์แบบ OpenAI ของโมเดลในเครื่อง |
| `docs/manual/{en,th}/stdlib.md`, `examples/stdlib/` | เอกสารและตัวอย่าง |
| `tests/conformance/cases/stdlib/` | `ml_llm_chat.bas`, `ai_api.bas`, `ai_easy.bas` (+ `.out`, `.deviation`) |

ลำดับ:
- ทาง A: A1 → A2 → A3 → A4 → A5 → A6 → A7 → A8 → A9 → A12 จากนั้น A10, A11 ทำคู่กันได้
- ทาง B: B1 → B2 → B3 → B4 ไม่ต้องรอทาง A ทำคู่ขนานได้เพราะไม่แตะไฟล์เดียวกัน (ยกเว้นเอกสาร ซึ่งแก้คนละหัวข้อ)
- A13 ทำหลัง B3 (ใช้ `request_stream`) และหลัง A9 (`LLM_Load`)
- C1 ทำหลัง A9, A12, A13, B4
- ทาง D: D1 หลัง A7; D2 หลัง A10+D1; D3 หลัง A4; D4 หลัง D3; D5 หลัง A11+D3; D6, D7, D9 หลัง C1; D8 หลัง A12+D1 (D1/D3 ทำคู่ขนานกับทาง A ส่วนอื่นได้ ส่วน D6/D7 ทำคู่กันได้เพราะแก้คนละส่วนของ `chat.rs` แต่ต้องระวัง `ai.bas` ไฟล์เดียวกัน ให้ทำทีละ task)
- Task Z ทำสุดท้าย (หลังทาง D ทั้งหมด)

---

# ทาง A — โมเดลเปิดในเครื่อง

### Task A1: `DecoderConfig` จาก config.json ของ HF

**ไฟล์:**
- สร้าง: `crates/runtime/ml/src/llm/arch.rs`
- แก้: `crates/runtime/ml/src/llm.rs` (เพิ่ม `mod arch; pub use arch::*;`)
- สร้าง fixture: `crates/runtime/ml/tests/llm/configs/*.json` (config จริงของ 7 ตระกูล ตัดเหลือเฉพาะ key ที่ใช้)

**Interface ที่สร้าง (task ถัดไปใช้):**
```rust
pub enum Act { Silu, GeluTanh }
pub enum Bias { None, Qkv, All }
pub enum RopeStyle { Neox, Interleaved }   // Neox = หมุนครึ่งหน้ากับครึ่งหลัง (HF); Interleaved = หมุนเป็นคู่ติดกัน (GGUF arch "llama")
pub enum RopeScaling { None, Linear { factor: f32 }, Llama3 { factor: f32, low_freq_factor: f32, high_freq_factor: f32, original_context: usize } }
pub struct Rope { pub theta: f32, pub dims: usize, pub style: RopeStyle, pub scaling: RopeScaling }
pub struct DecoderConfig {
    pub arch: String, pub vocab: usize, pub dim: usize, pub layers: usize,
    pub heads: usize, pub kv_heads: usize, pub head_dim: usize, pub ffn: usize,
    pub context: usize, pub eps: f32, pub norm_plus_one: bool, pub act: Act,
    pub embed_scale: Option<f32>, pub qk_norm: bool, pub bias: Bias,
    pub sliding_window: Option<usize>, pub tied: bool, pub rope: Rope,
    pub experts: Option<(usize, usize)>,   // (จำนวน expert, ใช้กี่ตัวต่อ token)
}
pub fn config_from_hf(cfg: &serde_json::Value, file: &Path) -> Result<DecoderConfig>
impl Rope { pub fn inv_freq(&self) -> Vec<f32> }   // ยาว dims/2 ใช้ scaling แล้ว
```

ค่าที่กำหนดตายตัว:
- `head_dim` = `cfg.head_dim` ถ้ามี ไม่งั้น `hidden_size / num_attention_heads`
- `kv_heads` = `num_key_value_heads` ถ้ามี ไม่งั้นเท่ากับ `heads`
- `rope.dims` = `head_dim * partial_rotary_factor` (ค่าเริ่มต้น 1.0)
- `theta` = `rope_theta` (ค่าเริ่มต้น 10000)
- `eps` = `rms_norm_eps`
- `tied` = `tie_word_embeddings` (ค่าเริ่มต้น false ยกเว้น gemma เป็น true)
- `bias`: qwen2 → `Qkv`; llama/mistral ที่ `attention_bias: true` → `All`; นอกนั้น `None`
- `act` มาจาก `hidden_act` หรือ `hidden_activation`: `"silu"` → Silu; `"gelu_pytorch_tanh"`/`"gelu"` → GeluTanh (Gemma ใช้ค่านี้)
- `rope_scaling` เป็น `null` → None; `{"rope_type"|"type": "linear"}` → Linear; `"llama3"` → Llama3; ชนิดอื่น → error `"rope scaling \"{t}\" is not supported"`
- `sliding_window` นับเฉพาะเมื่อ `use_sliding_window != false` และค่าไม่เป็น null
- `experts` = (`num_local_experts`, `num_experts_per_tok`) สำหรับ mixtral
- `embed_scale` = `Some(sqrt(dim))` สำหรับ gemma; `norm_plus_one` = true สำหรับ gemma (ตอนโหลดจาก HF)

สูตร Llama3 ของ `inv_freq` ให้ทำตาม `_compute_llama3_parameters(config, device=None, seq_len=None, layer_type=None) -> (inv_freq, attention_factor)` ใน `transformers/modeling_rope_utils.py` (เรียกผ่าน `ROPE_INIT_FUNCTIONS["llama3"]`) ในสคริปต์ fixture ให้เก็บแค่ `inv_freq` และตรวจว่า `attention_factor == 1.0`

- [x] **ขั้น 1: เขียนเทสต์ที่ยังไม่ผ่าน** ใน `arch.rs` `mod tests`
  - `hf_configs_of_every_family`: อ่าน config ใน `tests/llm/configs/` ทีละไฟล์ แล้วตรวจค่าที่ทำให้ตระกูลนั้นต่างจากตัวอื่น เช่น
    - qwen2 → `bias == Bias::Qkv`
    - gemma → `norm_plus_one && embed_scale == Some(sqrt(dim))`
    - phi3 ที่ตั้ง `partial_rotary_factor: 0.5` → `rope.dims == head_dim / 2`
    - mixtral → `experts == Some((8, 2))`
    - mistral → `sliding_window == Some(4096)`
  - `llama3_rope_matches_transformers`: `inv_freq()` ของ config Llama 3.1 (`factor 8, low 1, high 4, original 8192, theta 500000, head_dim 128`) ต้องเท่ากับค่าที่ fixture `configs/llama31_inv_freq.json` เก็บไว้ (ได้จาก `make_fixtures.py` ตัวเลขห่างไม่เกิน 1e-6 แบบสัมพัทธ์)
  - `unsupported_configs_name_what_is_missing`: `model_type: "gemma2"` → error มีคำว่า `gemma2` และ `rope_scaling: {"rope_type": "yarn"}` → error มีคำว่า `yarn`
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน** (สคริปต์ buildlock ชื่อ `llm-a1`: `cargo test -p qb-ml --lib llm::arch`) ต้องคอมไพล์ไม่ผ่านเพราะยังไม่มี `config_from_hf`
- [x] **ขั้น 3: เขียน `make_fixtures.py` ส่วน configs** ให้เขียนไฟล์ config ทั้งเจ็ดและ `llama31_inv_freq.json` (ใช้ `transformers.modeling_rope_utils.ROPE_INIT_FUNCTIONS["llama3"]`) แล้วรันสร้าง fixture
- [x] **ขั้น 4: เขียน `config_from_hf`, `Rope::inv_freq`**
- [x] **ขั้น 5: รันเทสต์ให้ผ่าน** และ clippy ของ qb-ml ต้องสะอาด
- [x] **ขั้น 6: Commit** `feat(ml): read decoder configs of Llama, Mistral, Qwen, Gemma and Phi-3` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A2: `Matrix` — น้ำหนักหลายชนิด, dequant และการคูณ

**ไฟล์:**
- สร้าง: `crates/runtime/ml/src/llm/weights.rs`
- สร้าง fixture: `crates/runtime/ml/tests/llm/quant/blocks.safetensors` (ไบต์ดิบของแต่ละชนิดเก็บเป็น tensor U8 คู่กับค่าอ้างอิง f32)

**Interface ที่สร้าง:**
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WKind { F32, F16, Bf16, Q8_0, Q4_0, Q4K, Q5K, Q6K }
pub struct Matrix { pub kind: WKind, pub rows: usize, pub cols: usize, data: Vec<u8> }  // แถว = output, คอลัมน์ = input (แบบ nn.Linear.weight ของ HF)
impl Matrix {
    pub fn new(kind: WKind, rows: usize, cols: usize, data: Vec<u8>) -> Result<Matrix>  // ตรวจความยาวไบต์ และตรวจว่า cols หารขนาดบล็อกลงตัว
    pub fn from_f32(rows: usize, cols: usize, v: Vec<f32>) -> Matrix
    pub fn quantize_q8_0(rows: usize, cols: usize, v: &[f32]) -> Result<Matrix>
    pub fn row(&self, r: usize) -> Vec<f32>                 // dequant หนึ่งแถว (ใช้กับ embedding)
    pub fn matmul_t(&self, x: &[f32], m: usize) -> Vec<f32> // x [m, cols] -> [m, rows] = x W^T, ขนานด้วย rayon ตามแถวของ W
    pub fn bytes(&self) -> usize
    pub fn kind_name(&self) -> &'static str                 // "f32", "q4_k", ...
}
pub fn kind_from_ggml(t: u32) -> Result<WKind>  // 0 F32, 1 F16, 30 BF16, 8 Q8_0, 2 Q4_0, 12 Q4_K, 13 Q5_K, 14 Q6_K; ชนิดอื่น -> error "GGUF tensor type {name} ({t}) is not supported"
```

ขนาดบล็อก (ไบต์ต่อบล็อก / ค่าต่อบล็อก) อ้างอิงจาก `ggml-common.h`:
- Q8_0: 34 / 32 (f16 d, i8 q[32]) ค่าที่ได้ x = d·q
- Q4_0: 18 / 32 (f16 d, u8 qs[16]) ค่าที่ i < 16 มาจาก nibble ล่างของ qs[i] ค่าที่ i ≥ 16 มาจาก nibble บนของ qs[i−16] ค่าที่ได้ x = d·(q − 8)
- Q4_K: 144 / 256 (f16 d, f16 dmin, u8 scales[12], u8 qs[128])
- Q5_K: 176 / 256 (f16 d, f16 dmin, u8 scales[12], u8 qh[32], u8 qs[128])
- Q6_K: 210 / 256 (u8 ql[128], u8 qh[64], i8 scales[16], f16 d) **d อยู่ท้ายบล็อก**

ขนาดบล็อกและลำดับฟิลด์ข้างบนตรวจกับ `ggml-common.h` แล้ว ส่วนเลขชนิดตรวจกับ enum `ggml_type` ใน `ggml.h` (F32=0, F16=1, Q4_0=2, Q8_0=8, Q2_K=10, Q4_K=12, Q5_K=13, Q6_K=14, BF16=30) gguf-py ทำ `quantize` ได้แค่ Q8_0, Q4_0, BF16, F16 ส่วน Q4_K/Q5_K/Q6_K ทำได้แค่ `dequantize` fixture ของ K-quant จึงต้องสุ่มไบต์บล็อกเองแล้วให้ gguf-py dequant เป็นค่าอ้างอิง อัลกอริทึม K-quant ให้ทำตาม `dequantize_row_q4_K` / `q5_K` / `q6_K` และ `get_scale_min_k4` ใน `ggml-quants.c` ทุกจุด เทสต์ด้านล่างเป็นตัวตัดสินว่าถูก

- [x] **ขั้น 1: ขยาย `make_fixtures.py`** สุ่มบล็อกของแต่ละชนิด (ชนิดละ 3 บล็อก ให้ d/dmin เป็น f16 ปกติ ไม่ใช่ inf/nan) แล้วคำนวณค่าอ้างอิงด้วย `gguf.quants.dequantize(raw, GGMLQuantizationType.X)` เก็บเป็น `raw.<kind>` (U8) และ `want.<kind>` (F32) จากนั้นรันสร้าง fixture
- [x] **ขั้น 2: เขียนเทสต์ที่ยังไม่ผ่าน**
  - `dequant_matches_gguf_py`: ทุกชนิดใน fixture `Matrix::new(kind, 1, n, raw).row(0)` ต้องเท่ากับ `want` แบบบิตต่อบิต (`assert_eq!` บน `to_bits()`) ยกเว้น K-quant ยอมให้ห่างได้ ≤ 1e-6
  - `matmul_t_matches_dequant_then_multiply`: แต่ละชนิด ตั้ง W 3×512 (ไบต์สุ่มที่ถูกรูป) กับ x 2×512 ผลของ `matmul_t` ต้องห่างจาก "dequant ทั้งแถวแล้วคูณแบบ f64" ไม่เกิน 1e-3
  - `q8_0_quantize_round_trip`: `quantize_q8_0` ของเวกเตอร์สุ่ม 64 ค่า แล้ว dequant กลับ ต้องห่างไม่เกิน `max|v|/127` ต่อค่า
  - `bad_sizes_are_errors`: ความยาวไบต์ไม่ตรง → `Err` และ `cols` ไม่ลงบล็อก (Q4_K กับ cols=100) → `Err`
- [x] **ขั้น 3: รันให้เห็นว่าไม่ผ่าน** (`cargo test -p qb-ml --lib llm::weights`)
- [x] **ขั้น 4: เขียนโค้ด** โดยใช้ `io::f16_to_f32` เดิมสำหรับ f16 ส่วน bf16 ใช้ `(u16 as u32) << 16` และใน `matmul_t` ให้ dequant ครั้งละหนึ่งแถวของ W ลงบัฟเฟอร์ของเธรด แล้วคูณกับทุกแถวของ x
- [x] **ขั้น 5: รันเทสต์ให้ผ่าน** และ clippy ต้องสะอาด
- [x] **ขั้น 6: Commit** `feat(ml): weight matrices in f16, bf16 and GGUF quantized formats` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A3: อ่าน safetensors ทีละ tensor โดยคงชนิดเดิม

**ไฟล์:**
- แก้: `crates/runtime/ml/src/io.rs` (เพิ่มฟังก์ชัน โดยไม่แตะ `load_safetensors` เดิม)

**Interface ที่สร้าง:**
```rust
pub struct RawTensor { pub name: String, pub dtype: String, pub shape: Vec<usize>, pub bytes: Vec<u8> }
/// ทุก tensor ของไฟล์ (หรือของ shard ที่ `model.safetensors.index.json` ระบุ ถ้า path เป็นโฟลเดอร์)
/// เรียก `f` ทีละตัว: อ่านแค่ header แล้ว seek ไปอ่านเฉพาะช่วงของ tensor นั้น
pub fn for_each_safetensor(path: &Path, f: impl FnMut(RawTensor) -> Result<()>) -> Result<()>
```

- [x] **ขั้น 1: เขียนเทสต์ที่ยังไม่ผ่าน** ใน `io.rs` `mod tests`
  - `raw_reader_keeps_dtype_and_matches_the_f32_reader`: เขียนไฟล์ชั่วคราวที่มี tensor F16, BF16, F32 (ใช้ `save_safetensors` หรือเขียนไบต์เองแบบเทสต์ `f16_special_values` ที่มีอยู่) แล้วอ่านด้วย `for_each_safetensor` ต้องได้ `dtype` ตรงกับไฟล์ และเมื่อแปลงเป็น f32 ต้องเท่ากับ `load_safetensors`
  - `raw_reader_reads_shards`: โฟลเดอร์ที่มีสอง shard กับ index.json ต้องได้ tensor ครบทุกชื่อ ชื่อละครั้งเดียว
  - `raw_reader_rejects_offsets_past_the_end`: header อ้าง `data_offsets` เกินขนาดไฟล์ → `Err` ที่มีชื่อ tensor
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 3: เขียน `for_each_safetensor`** ตรวจว่า header ยาวไม่เกิน 100 MB และ offset ทุกตัวอยู่ในขนาดไฟล์ก่อนจะจองหน่วยความจำ
- [x] **ขั้น 4: รันเทสต์ให้ผ่าน** และ clippy ต้องสะอาด
- [x] **ขั้น 5: Commit** `feat(ml): stream safetensors one tensor at a time` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A4: `Decoder` และ inference บน CPU

**ไฟล์:**
- สร้าง: `crates/runtime/ml/src/llm/decoder.rs`
- แก้: `crates/runtime/ml/src/nn.rs` (เพิ่ม `Layer::Decoder(std::sync::Arc<crate::llm::Decoder>)` โดย `name()` คืน `"Decoder({arch}, {layers} layers, {kind})"`, `tensors()` คืนว่าง, `layer_forward` เรียก `Decoder::logits` แล้วคืน `g.leaf(.., false)` และ `Model::param_count` นับ `Decoder::params()` รวมด้วย)
- แก้: `crates/runtime/ml/src/llm.rs` (`pub mod decoder; pub use decoder::Decoder;`)
- สร้าง fixture: `crates/runtime/ml/tests/llm/tiny_{llama,mistral,qwen2,qwen3,gemma,phi3}/` (`config.json`, `model.safetensors`, `parity.safetensors`)

**Interface ที่สร้าง:**
```rust
pub struct Layer { /* attn_norm, q, k, v, o (+bias), q_norm/k_norm, ffn_norm, gate, up, down หรือ experts */ }
pub struct Decoder { pub cfg: DecoderConfig, /* embed: Matrix, layers: Vec<Layer>, norm: Vec<f32>, head: Option<Matrix> (None = ใช้ embed), rope tables */ }
pub struct DecoderCache { /* k, v: [layers][kv_heads][cap][head_dim]; len; cap */ }
impl Decoder {
    pub fn from_hf(dir: &Path, quant: Option<WKind>) -> Result<Decoder>  // quant = Some(Q8_0) จะ quantize ทุก Matrix 2 มิติยกเว้น norm
    pub fn new_cache(&self, cap: usize) -> DecoderCache
    pub fn infer(&self, ids: &[u32], cache: &mut DecoderCache, all: bool) -> Result<Vec<f32>> // คะแนนของทุกตำแหน่งใหม่ (all) หรือเฉพาะตำแหน่งสุดท้าย
    pub fn logits(&self, ids: &Tensor) -> Result<Tensor>  // (N, T) -> (N, T, vocab)
    pub fn params(&self) -> usize
    pub fn summary(&self) -> String   // บรรทัดเดียว ใช้ใน LLM_Info$
}
```

ชื่อ tensor ฝั่ง HF ตัด `model.` ออกก่อน:
- `embed_tokens.weight`
- `layers.{i}.input_layernorm.weight`
- `layers.{i}.self_attn.{q,k,v,o}_proj.{weight,bias}`
- `layers.{i}.self_attn.{q,k}_norm.weight`
- `layers.{i}.post_attention_layernorm.weight`
- `layers.{i}.mlp.{gate,up,down}_proj.weight`
- Phi-3: `self_attn.qkv_proj.weight` (แบ่งแถวเป็น q | k | v), `mlp.gate_up_proj.weight` (แบ่งเป็น gate | up)
- Mixtral: `block_sparse_moe.gate.weight`, `block_sparse_moe.experts.{e}.w1|w3|w2.weight` (w1 = gate, w3 = up, w2 = down)
- `norm.weight`, `lm_head.weight`

ลำดับการคำนวณของหนึ่ง layer (ตาม `modeling_llama.py`):
1. h = x + o(attn(rope(q(n1(x))), rope(k(n1(x))), v(n1(x))))
2. out = h + down(act(gate(n2(h))) ⊙ up(n2(h)))

รายละเอียด:
- RMSNorm คือ `x / sqrt(mean(x²) + eps) * w` ถ้า gemma ใช้ `* (1 + w)`
- qk_norm ทำ RMSNorm ทีละหัวก่อนใส่ rope
- GQA: หัว q ตัวที่ h ใช้ kv หัวที่ `h / (heads / kv_heads)`
- sliding window: ตำแหน่ง i มองเห็น j ได้เมื่อ `i - j < window`
- Mixtral: ใน task นี้ให้ config ที่มี `experts: Some(..)` error ว่า `"mixture-of-experts layers are not supported yet"` แล้ว Task A11 จะมาเอาออก (router ทำ softmax บนคะแนนของทุก expert แล้วเลือก top-k จากนั้น normalize น้ำหนักที่เลือกให้รวมเป็น 1 ตาม `MixtralSparseMoeBlock`)

- [x] **ขั้น 1: ขยาย `make_fixtures.py`** สร้างโมเดลสุ่มขนาดเล็กของทั้งหกตระกูลด้วยคลาสจริงของ transformers (`LlamaForCausalLM`, `MistralForCausalLM`, `Qwen2ForCausalLM`, `Qwen3ForCausalLM`, `GemmaForCausalLM`, `Phi3ForCausalLM`)
  - ขนาด: vocab 101, hidden 32, 2 layers, 4 heads, kv_heads 2, intermediate 48, max_position 32
  - เพิ่มเติมตามตระกูล:
    - mistral: `sliding_window=6`
    - phi3: `partial_rotary_factor=0.5`
    - llama: `rope_scaling` แบบ llama3 (`factor 4, low 1, high 4, original 16`)
    - qwen2: `tie_word_embeddings=True`
  - ใช้ seed และการขยายน้ำหนักแบบเดียวกับ `tiny_gpt2()` (norm weight = 1 + 0.3·randn, ตัวอื่น = 0.3·randn)
  - `parity.safetensors` เก็บ `ids` (1×12), `logits`, `batch` (2×7), `batch_logits` และ `greedy` (ต่อ 5 token)
  - ใช้ `attn_implementation="eager"`
- [x] **ขั้น 2: เขียนเทสต์ที่ยังไม่ผ่าน** ใน `decoder.rs`
  - `every_family_matches_transformers`: แต่ละโฟลเดอร์ `from_hf(dir, None)` แล้วตรวจ
    - (a) `logits(batch)` ห่างจาก `batch_logits` ≤ 1e-4
    - (b) ป้อนทีละ token ผ่าน cache (4 ตัวแรกพร้อมกัน ที่เหลือทีละตัว) ห่างจาก `logits` ≤ 1e-4
  - `sliding_window_is_applied`: tiny_mistral ที่ T=12 > window 6 ต้องผ่าน (a) และเมื่อปิด window เองในโค้ดเทสต์ต้องห่าง > 1e-3 (แปลว่าเทสต์มีผลจริง)
  - `q8_0_load_stays_close`: tiny_llama `from_hf(dir, Some(WKind::Q8_0))` logits ห่างจากค่าอ้างอิง ≤ 0.05 และ `params()` เท่าเดิม
  - `decoder_is_a_model_layer`: ห่อเป็น `Model` แล้ว `forward_mode` ได้ shape (2, 7, 101), `summary` มีคำว่า `Decoder(llama` และ `Optimizer` บนโมเดลนี้ต้อง error ว่า "cannot be trained" (ใส่การตรวจนี้ที่จุดที่ `ffi::nn` สร้าง optimizer หรือที่ `Model::params()` ถ้าว่าง)
- [x] **ขั้น 3: รันให้เห็นว่าไม่ผ่าน** (`cargo test -p qb-ml --lib llm::decoder`)
- [x] **ขั้น 4: เขียน `Decoder`** โหลดผ่าน `for_each_safetensor` (A3) และ `config_from_hf` (A1) แปลงแต่ละ tensor เป็น `Matrix` (A2) ตาม dtype ใน `infer` ใช้ `Matrix::matmul_t` ส่วน rope ใช้ตาราง cos/sin ที่คำนวณครั้งเดียวจาก `inv_freq()` ยาว `cfg.context`
- [x] **ขั้น 5: รันเทสต์ให้ผ่าน** และ clippy ต้องสะอาด
- [x] **ขั้น 6: Commit** `feat(ml): Llama-family decoder models with CPU inference` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A5: `generate`/`logits` ใช้กับ decoder, หยุดได้หลาย token, BOS

**ไฟล์:**
- แก้: `crates/runtime/ml/src/llm.rs` (`generate`, `logits`, `Tokenizer`)
- แก้: `crates/runtime/ml/src/ffi/llm.rs` (ส่ง stop list)

**Interface (ของเดิมที่เปลี่ยน):**
```rust
pub fn generate(g: &mut Graph, model: &Model, prompt: &[u32], max_new: usize, s: Sampling, stop: &[u32]) -> Result<Vec<u32>>
impl Tokenizer {
    pub fn bos(&self) -> Option<u32>
    pub fn add_bos(&self) -> bool
    pub fn stop_ids(&self) -> Vec<u32>      // eos + token จบรอบสนทนา (eot, <|im_end|>, <|eot_id|>, <end_of_turn>, <|end|>) เฉพาะตัวที่มีใน vocab
    pub fn encode_prompt(&self, text: &str) -> Result<Vec<u32>>  // encode แล้วเติม BOS ข้างหน้าถ้า add_bos และยังไม่มี
}
```
- `add_bos` อ่านจาก `tokenizer_config.json` → `add_bos_token` ถ้าไม่มี ให้ดูว่า `tokenizer.json` → `post_processor` มี BOS ใน `single` หรือไม่
- `generation_config.json` → `eos_token_id` (เลขเดียวหรือ list) รวมเข้า `stop_ids`
- ถ้าโมเดลเป็น `Layer::Decoder` ตัวเดียว ให้ `generate` ใช้ `DecoderCache` เมื่อหน้าต่างเต็ม ให้ล้าง cache แล้ว infer ใหม่จาก 3/4 ท้ายของลำดับ (วิธีเดียวกับ GPT)

- [x] **ขั้น 1: เขียนเทสต์ที่ยังไม่ผ่าน**
  - `decoder_greedy_generation_matches_transformers`: ทั้งหกตระกูล `generate(.., temperature 0, stop &[])` ได้ 5 token ตรงกับ `greedy`
  - `decoder_generation_past_the_context_keeps_going`: tiny_llama (context 32) prompt 30 token ขอ 20 token ต้องได้ 20 token ไม่ error
  - `generation_stops_at_any_stop_id`: ใช้ token ที่ greedy ตัวที่ 3 เป็น stop ต้องได้ 3 token และ token สุดท้ายคือ stop
  - แก้เทสต์ GPT-2 เดิมทุกจุดให้ส่ง `&[]` หรือ `&[id]` แทน `None`/`Some(id)`
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 3: เขียนโค้ด**
- [x] **ขั้น 4: รันเทสต์ `llm::` ทั้งหมดให้ผ่าน** (รวมเทสต์ GPT-2 เดิม)
- [x] **ขั้น 5: Commit** `feat(ml): generate with decoder models, several stop tokens and BOS` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A6: Tokenizer แบบ Llama 3/Qwen2 และแบบ SentencePiece

**ไฟล์:**
- แก้: `crates/runtime/ml/src/llm.rs` (`Tokenizer::load_hf`, pre-tokenizer)
- สร้าง: `crates/runtime/ml/src/llm/spm.rs`
- สร้าง fixture: `tests/llm/tok_llama3/`, `tests/llm/tok_qwen2/`, `tests/llm/tok_spm_bpe/` (แต่ละโฟลเดอร์มี `tokenizer.json`, `tokenizer_config.json`, `encodings.json`), `tests/llm/tok_spm_scores/` (`tokens.json` = list ของ `[piece, score, type]`, `encodings.json`)

**Interface ที่สร้าง:**
```rust
pub enum Kind { Chars, Bpe, Spm }        // Spm = BPE แบบ SentencePiece (จาก tokenizer.json ที่มี byte_fallback หรือจาก GGUF "llama")
pub enum Split { Gpt2, Llama3, Qwen2, Metaspace }  // วิธีตัดข้อความก่อน BPE
impl Tokenizer {
    pub fn spm_from_scores(pieces: Vec<(String, f32, i32)>, bos: Option<u32>, eos: Option<u32>, add_bos: bool) -> Result<Tokenizer> // GGUF "llama"
}
```

ค่าที่กำหนดตายตัว:
- `pre_tokenizer.type == "ByteLevel"` ที่ `use_regex: true` → `Split::Gpt2`
- `Sequence` ที่มี `Split` ซึ่ง `pattern.Regex` ตรงกับข้อความ regex ของ Llama 3 ทุกตัวอักษร → `Split::Llama3`
- ถ้าตรงกับของ Qwen2 (ต่างจาก Llama 3 ตรงที่ใช้ `\p{N}` แทน `\p{N}{1,3}`) → `Split::Qwen2`
- regex อื่นที่ไม่รู้จัก → error ที่ขึ้นต้นด้วย `"pre-tokenizer pattern is not supported: "` ตามด้วย 60 ตัวอักษรแรกของ regex
- `pre_tokenizer.type == "Metaspace"` หรือ `normalizer` แทน `" "` ด้วย `"▁"` → `Split::Metaspace` (เติม `▁` หน้าข้อความตาม `prepend_scheme`/`add_dummy_prefix`)
- `model.byte_fallback: true` → token ที่ merge ไม่ได้ให้ใช้ `<0xNN>` ทีละไบต์
- ตัวตัดข้อความ Llama3/Qwen2 ให้เขียนด้วยมือแบบเดียวกับ `gpt2_pieces` และใช้ตาราง `is_letter`/`is_number` เดิม ห้ามเพิ่ม crate regex
- SPM แบบใช้คะแนน: เริ่มจากทีละอักขระ (UTF-8 ตัวที่ไม่มีใน vocab ให้แตกเป็น `<0xNN>`) แล้ว merge คู่ที่ผลรวมมีคะแนนสูงสุดซ้ำไปเรื่อยๆ (ทำตาม `llm_tokenizer_spm` ของ llama.cpp)

- [x] **ขั้น 1: ขยาย `make_fixtures.py`**
  - เทรน tokenizer ขนาด vocab 400 จากข้อความทดสอบที่มีภาษาอังกฤษ ไทย ตัวเลขยาว อีโมจิ และขึ้นบรรทัดซ้อน ด้วย `tokenizers` สามแบบ ได้แก่ ByteLevel + regex ของ Llama 3, ByteLevel + regex ของ Qwen2 และ `SentencePieceBPETokenizer` ที่เปิด byte_fallback
  - เทรน `sentencepiece` (model_type=bpe, byte_fallback=True, vocab 400) แล้วเขียน `tokens.json` จาก `sp.id_to_piece`/`get_score`/ชนิด
  - `encodings.json` เก็บข้อความ 15 ข้อความ พร้อม ids และข้อความที่ decode แล้ว จากไลบรารีต้นฉบับ
- [x] **ขั้น 2: เขียนเทสต์ที่ยังไม่ผ่าน**
  - `llama3_and_qwen2_splits_match_tokenizers`
  - `spm_bpe_json_matches_tokenizers`
  - `spm_scores_match_sentencepiece`: ทุกข้อความต้อง encode ได้ ids ตรงกัน และ decode ได้ตรงกัน
  - `spm_round_trips_thai_and_emoji`: `"สวัสดีครับ 🙂\n\tx"` ใน `tok_spm_bpe` และ `tok_spm_scores` ต้อง decode กลับได้ข้อความเดิมทุกตัวอักษร
  - `unknown_split_pattern_is_an_error`: แก้ regex ใน tokenizer.json ชั่วคราว แล้วต้องได้ error ตามข้อความข้างบน
  - เทสต์ GPT-2 BPE เดิมต้องยังผ่าน
- [x] **ขั้น 3: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 4: เขียนโค้ด**
- [x] **ขั้น 5: รันเทสต์ให้ผ่าน** และ clippy ต้องสะอาด
- [x] **ขั้น 6: Commit** `feat(ml): Llama 3, Qwen2 and SentencePiece tokenizers` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A7: อ่านไฟล์ GGUF (โมเดล + tokenizer)

**ไฟล์:**
- สร้าง: `crates/runtime/ml/src/llm/gguf.rs`
- แก้: `crates/runtime/ml/src/llm/decoder.rs` (`Decoder::from_gguf`)
- สร้าง fixture: `tests/llm/gguf/tiny_llama_{f32,q8_0,q4_0}.gguf`, `tiny_qwen2_f16.gguf`, `parity_*.safetensors`

**Interface ที่สร้าง:**
```rust
pub enum MetaValue { U64(u64), I64(i64), F64(f64), Bool(bool), Str(String), Array(Vec<MetaValue>) }  // ชนิดจำนวนเต็มทุกขนาดแปลงเป็น U64/I64 และ f32/f64 แปลงเป็น F64
pub struct GgufFile { pub meta: HashMap<String, MetaValue>, /* tensor infos, data offset, path */ }
impl GgufFile {
    pub fn open(path: &Path) -> Result<GgufFile>                         // อ่านแค่ header, metadata และข้อมูล tensor
    pub fn tensor(&self, name: &str) -> Result<Option<Matrix>>           // อ่านไบต์ของ tensor เดียวด้วย seek
    pub fn tensor_names(&self) -> Vec<&str>
}
impl Decoder { pub fn from_gguf(path: &Path) -> Result<Decoder> }
pub fn tokenizer_from_gguf(f: &GgufFile) -> Result<Tokenizer>
pub fn chat_template_from_gguf(f: &GgufFile) -> Option<String>
```

รูปแบบไฟล์ (ตาม `ggml/docs/gguf.md`, little-endian):
- header: `"GGUF"`, u32 `version`, u64 `tensor_count`, u64 `metadata_kv_count` สเปกปัจจุบันกำหนดเวอร์ชัน 3 ให้รับ 2 ด้วยเพราะไฟล์เก่าในเว็บยังมี (โครงสร้างเหมือนกัน) ส่วนค่าอื่นให้ error
- string: u64 ความยาว + ไบต์ UTF-8
- ชนิดค่าใน metadata: 0 u8, 1 i8, 2 u16, 3 i16, 4 u32, 5 i32, 6 f32, 7 bool, 8 string, 9 array (u32 ชนิด + u64 จำนวน + ค่า), 10 u64, 11 i64, 12 f64
- ข้อมูล tensor: ชื่อ (ยาวไม่เกิน 64 ไบต์), u32 n_dims (ไม่เกิน 4), u64 dims[n] (**dims[0] คือแกนในสุด = คอลัมน์** เพราะ GGUF เก็บแกนกลับลำดับจาก PyTorch ดังนั้น rows = dims[1], cols = dims[0]), u32 ชนิด, u64 offset (นับจากจุดเริ่มของส่วนข้อมูล ต้องลงตัวกับ alignment)
- ส่วนข้อมูลเริ่มที่จุดที่ปัดขึ้นให้ลงตัวกับ `general.alignment` (u32, ค่าเริ่มต้น 32, ต้องเป็นพหุคูณของ 8 ถ้าไม่ใช่ให้ error)

key ของ config (`{a}` = `general.architecture`):
- `{a}.context_length`, `embedding_length`, `block_count`, `feed_forward_length`
- `{a}.attention.head_count`, `attention.head_count_kv`, `attention.layer_norm_rms_epsilon`, `attention.key_length` (head_dim), `attention.sliding_window`
- `{a}.rope.freq_base`, `rope.dimension_count`
- `{a}.expert_count`, `expert_used_count`

ชื่อ tensor:
- `token_embd`, `output_norm`, `output` (ไม่มี = tied)
- `blk.{i}.attn_norm`, `attn_q`, `attn_k`, `attn_v`, `attn_output` (`.bias` สำหรับ qwen2), `attn_q_norm`, `attn_k_norm`
- `blk.{i}.ffn_norm`, `ffn_gate`, `ffn_up`, `ffn_down`
- phi3: `attn_qkv`, `ffn_up` เป็นก้อน gate|up ยาว 2·ffn
- Mixtral: `ffn_gate_inp` และ `ffn_{gate,up,down}_exps` (3 มิติ แกนนอกสุดคือ expert)

**จุดต่างจาก HF ที่ต้องทำให้ถูก:**
- (1) arch `llama` ใช้ `RopeStyle::Interleaved` (`LLAMA_ROPE_TYPE_NORM` หมุนเป็นคู่ติดกัน) ส่วน `qwen2`/`qwen3`/`phi3`/`gemma` ใช้ `Neox` (`LLAMA_ROPE_TYPE_NEOX`) ตรวจกับ `llama_model_rope_type` ใน `src/llama-model.cpp` แล้ว สาเหตุคือตัวแปลง (`conversion/llama.py`, `LlamaModel.permute`) เรียงแถวของ `q_proj`/`k_proj` ใหม่ตอนแปลง ส่วน Qwen2 ไม่เรียง
- (2) ตัวแปลงของ llama.cpp (`conversion/gemma.py`) **บวก 1 ให้น้ำหนักทุกตัวที่ชื่อลงท้ายด้วย `norm.weight` ไปแล้ว** ดังนั้นตอนอ่าน GGUF ของ gemma ให้ `norm_plus_one = false` แต่ `embed_scale` ยังเป็น `sqrt(dim)`

tokenizer:
- `tokenizer.ggml.model` = `"gpt2"` → BPE จาก `tokens` + `merges` โดยเลือก split จาก `tokenizer.ggml.pre` ตามตารางใน `src/llama-vocab.cpp`: `"llama3"`, `"llama-v3"`, `"llama-bpe"` → Llama3; `"qwen2"`, `"deepseek-r1-qwen"` → Qwen2; `"gpt-2"`, `"default"` → Gpt2; ค่าอื่นให้ error ว่า `unknown pre-tokenizer type "{x}"` (llama.cpp เองก็ปฏิเสธค่าที่ไม่รู้จักแบบนี้)
- `"llama"` → `spm_from_scores`
- ส่วนที่ใช้ร่วมกัน: `bos_token_id`, `eos_token_id`, `eot_token_id`, `add_bos_token`

- [x] **ขั้น 1: ขยาย `make_fixtures.py`** ใช้ `gguf.GGUFWriter` เขียน tiny_llama จาก A4 (เรียงแถวของ Q/K ใหม่ให้เข้ากับ rope แบบ interleaved ด้วยสูตร `permute` ของ `convert_hf_to_gguf.py` ส่วน `LlamaModel`) ในสามชนิด F32 / Q8_0 / Q4_0 (`gguf.quants.quantize`) และ tiny_qwen2 เป็น F16 ใส่ tokenizer จาก `tok_spm_scores` (สำหรับ llama) และ `tok_qwen2` (สำหรับ qwen2) และให้ `tokenizer.chat_template` ของ tiny_qwen2 เป็นเทมเพลต Qwen2.5 ตัวเดียวกับ `templates/qwen25.json` ของ A8 (สคริปต์เก็บสตริงนี้ไว้ที่เดียวแล้วใช้ทั้งสองที่) ค่า logits อ้างอิงของชนิดที่ quantize ให้คำนวณจากโมเดล HF ที่แทนน้ำหนักด้วยค่า dequant แล้ว (โมเดลเดียวกันแต่ใช้น้ำหนักที่ถูก quantize แล้ว)
- [x] **ขั้น 2: เขียนเทสต์ที่ยังไม่ผ่าน**
  - `gguf_models_match_their_references`: ทั้งสี่ไฟล์ logits ห่าง ≤ 1e-4 ทั้งแบบป้อนครั้งเดียวและทีละ token
  - `gguf_tokenizers_match`: `tokenizer_from_gguf` encode ข้อความใน `encodings.json` ได้ตรงกับไฟล์ต้นทาง
  - `gguf_metadata_and_template`: `chat_template_from_gguf` คืนสตริงที่เขียนไว้ และ `meta["general.architecture"]` เป็น `"llama"`
  - `gguf_truncated_file_is_an_error`: ตัดไฟล์ให้เหลือ 70% → `open` หรือ `from_gguf` คืน `Err` (ห้าม panic) ส่วน string ที่ประกาศความยาว 2^40 → `Err` โดยไม่จองหน่วยความจำ (จำกัด string ไว้ที่ 16 MB และ array ไว้ที่ 2^28 ตัว)
  - `gguf_unknown_quant_type_names_it`: แก้ชนิดของ tensor หนึ่งเป็น 10 (Q2_K) → error มีคำว่า `Q2_K`
- [x] **ขั้น 3: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 4: เขียนโค้ด**
- [x] **ขั้น 5: รันเทสต์ให้ผ่าน** และ clippy ต้องสะอาด
- [x] **ขั้น 6: Commit** `feat(ml): load GGUF models and tokenizers` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A8: Chat template ด้วย minijinja

**ไฟล์:**
- แก้: `crates/runtime/ml/Cargo.toml` เพิ่ม `minijinja = { version = "3.1", features = ["json", "loop_controls"] }` (`json` ใส่ filter `tojson` และ `loop_controls` ใส่ `{% break %}`/`{% continue %}` ซึ่งเทมเพลตของ HF ใช้) และ `minijinja-contrib = { version = "3.1", features = ["pycompat"] }` (method แบบ Python เช่น `.strip()`, `.startswith()` ผ่าน `minijinja_contrib::pycompat::unknown_method_callback`) ให้เปิดฟีเจอร์ที่ต้องใช้แปลง `serde_json::Value` เป็นค่าของ minijinja ด้วย (ดูรายการฟีเจอร์ที่ https://docs.rs/crate/minijinja/latest/features ฟีเจอร์ `serde` ปิดอยู่เป็นค่าเริ่มต้น) ต้องคอมไพล์บน wasm32 ได้ (playground ทางการของ minijinja เป็น build แบบ wasm)
- สร้าง: `crates/runtime/ml/src/llm/template.rs`
- สร้าง fixture: `tests/llm/templates/{qwen25,llama31,mistral_v03,gemma,phi3}.json` (แต่ละไฟล์มี `template`, `bos_token`, `eos_token`, `cases`: list ของ `{messages, add_generation_prompt, want}`)

**Interface ที่สร้าง:**
```rust
pub fn render_chat(template: &str, messages: &serde_json::Value, bos: &str, eos: &str, add_generation_prompt: bool, extra: &serde_json::Map<String, serde_json::Value>) -> Result<String>
impl Tokenizer { pub fn chat_template(&self) -> Option<&str>; pub fn bos_text(&self) -> String; pub fn eos_text(&self) -> String }
```
- โหลดเทมเพลตจาก `tokenizer_config.json` → `chat_template` (ถ้าเป็น list ให้เลือกตัวที่ `name == "default"`) หรือจาก GGUF
- ฟังก์ชันที่เทมเพลตจริงเรียกใช้ต้องมีให้: `raise_exception(msg)` คืน error ที่มีข้อความนั้น และ `strftime_now(fmt)` คืนวันที่ปัจจุบันตาม fmt (ใช้ `std::time` แปลงวันที่เอง หรือใช้ jiff ถ้ามีใน workspace) ตัวแปรที่ส่งเข้าไป: `messages`, `bos_token`, `eos_token`, `add_generation_prompt`
- เทมเพลตที่อ่านแล้ว parse ไม่ผ่าน ต้องได้ error ที่ขึ้นต้นด้วย `"chat template: "`

- [x] **ขั้น 1: ขยาย `make_fixtures.py`** ใส่ chat template ของจริงจากห้าตระกูล (ตัดมาเป็นสตริง) แล้วเรนเดอร์ 3 กรณีต่อเทมเพลตด้วย `transformers` `apply_chat_template(tokenize=False)`: user อย่างเดียว / system+user / system+user+assistant+user ทั้งแบบมีและไม่มี generation prompt สำหรับ llama31 ให้ส่ง `date_string="26 Jul 2024"` เป็น kwarg เพิ่ม (`apply_chat_template` ส่ง `**kwargs` เข้าเทมเพลตตามเอกสาร ส่วนชื่อ `date_string` มาจากตัวเทมเพลตของ Llama 3.1 เอง ให้ตรวจว่าเทมเพลตที่ใส่ใน fixture อ้างตัวแปรนี้จริง ถ้าไม่มี ให้ใช้ชื่อที่เทมเพลตอ้าง) แล้ว `render_chat` ต้องรับตัวแปรเพิ่มแบบเดียวกันได้: เพิ่มพารามิเตอร์ `extra: &serde_json::Map<String, Value>` ต่อท้าย ซึ่งเทสต์ใช้ส่ง `date_string` และ FFI ส่ง map ว่าง
- [x] **ขั้น 2: เขียนเทสต์ที่ยังไม่ผ่าน**
  - `templates_match_transformers`: ทุกกรณีของทุกไฟล์ต้องได้สตริงตรงกันทุกไบต์
  - `template_errors_are_reported`: เทมเพลต `{{ raise_exception('no system') }}` → error มีคำว่า `no system` และเทมเพลต `{% for %}` → error ขึ้นต้นด้วย `chat template: `
- [x] **ขั้น 3: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 4: เขียนโค้ด**
- [x] **ขั้น 5: รันเทสต์ให้ผ่าน** และคอมไพล์ qb-ml สำหรับ wasm ให้ผ่าน (`cargo check -p qb-ml --target wasm32-unknown-unknown`) clippy ต้องสะอาด
- [x] **ขั้น 6: Commit** `feat(ml): render model chat templates with minijinja` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A9: BASIC API, เอกสาร, ตัวอย่าง

**ไฟล์:**
- สร้าง: `crates/runtime/ml/src/llm/bot.rs`
- แก้: `crates/runtime/ml/src/ffi/llm.rs`, `compiler/stdlib/llm.bas`, `crates/compiler/syntax/src/library_data.rs` (สร้างใหม่ด้วยสคริปต์)
- แก้: `docs/manual/en/stdlib.md`, `docs/manual/th/stdlib.md` (หัวข้อ `## llm`), `examples/stdlib/ai_gpt2_hf.bas`, `examples/stdlib/README.md`
- สร้าง: `tests/conformance/cases/stdlib/ml_llm_chat.bas` + `.out` + `.deviation`

**Interface ที่สร้าง (BASIC ชั้นล่าง):**
```basic
FUNCTION LLM_Load& (path AS STRING, OPTIONAL options AS STRING = "")   ' โฟลเดอร์ HF (gpt2 และตระกูลในตาราง) หรือไฟล์ .gguf หรือ "hf:..."/ชื่อย่อ (Task A13)
                                                                       ' options คั่นด้วยช่องว่าง: "q8_0" = quantize ตอนโหลด, "cpu"/"gpu" = บังคับอุปกรณ์ (ไม่ใส่ = เลือกให้เอง)
FUNCTION LLM_Tokenizer& (model AS LONG)                                ' tokenizer ที่แนบมากับโมเดล (0 ถ้าไม่มี)
SUB LLM_SetTokenizer (model AS LONG, tok AS LONG)                      ' แนบ tokenizer ให้โมเดลที่สร้างเอง (เช่น LLM_GPT)
FUNCTION LLM_Info$ (model AS LONG)                                     ' เช่น "qwen2: 24 layers, 14 heads (2 kv), 896 wide, 151936 tokens, context 32768, weights q8_0, 494 M, gpu, chat template"
FUNCTION LLM_ChatPrompt$ (model AS LONG, system AS STRING, text AS STRING)  ' ข้อความที่เทมเพลตสร้างจาก system + user หนึ่งข้อความ (ไว้ดูว่าโมเดลเห็นอะไร) ไม่ต้องเขียน JSON
```
ไม่มี `LLM_Chat$` ใน BASIC การคุยทำผ่าน TYPE `AI` (Task C1) ซึ่งเรียก `LocalBot` ข้างล่างผ่าน export

**Interface ที่สร้าง (Rust, `llm/bot.rs`):**
```rust
pub enum Role { System, User, Assistant }
pub struct LocalBot { /* model handle, Vec<(Role, String)>, system: String, sampling (temperature 0.7, top_k 40, top_p 0.95), max_tokens 512, last: String, tokens_in/out: u64 */ }
impl LocalBot {
    pub fn new(model: i64) -> Result<LocalBot, String>            // model ต้องมี tokenizer แนบอยู่
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String>  // "temperature", "max_tokens", "top_k", "top_p" ชื่ออื่น → error ที่บอกชื่อที่ใช้ได้
    pub fn system(&mut self, text: &str); pub fn add(&mut self, role: &str, text: &str) -> Result<(), String>  // role: "user" | "ai" | "assistant"
    pub fn ask(&mut self, g: &mut Graph, text: &str) -> Result<String, String>   // เพิ่ม user → ตอบ → เพิ่ม assistant
    pub fn forget(&mut self); pub fn history(&self) -> String; pub fn restore(&mut self, json: &str) -> Result<(), String>
    pub fn messages_json(&self) -> serde_json::Value               // ส่งให้เทมเพลต
}
```
export (`ffi/llm.rs`): `qb_ml_llm_bot_new(model) -> i64`, `_set(b, name, value)`, `_system`, `_add`, `_ask` (ข้อความผ่าน result buffer), `_forget`, `_history`, `_restore`, `_last`, `_tokens(b, which)`, `_free` เก็บใน `thread_local` แบบ handle อื่นของ qb-ml เพราะ `Graph` อยู่ในเธรดของโปรแกรม
- `LLM_LoadGPT2` ถูกลบ (`qb_ml_llm_load_gpt2` เปลี่ยนเป็น `qb_ml_llm_load(p, l, opt_p, opt_l)` ซึ่งเลือกเส้นทางตาม `model_type` หรือนามสกุล `.gguf`)
- `LLM_Load` แนบ tokenizer ให้เอง (โฟลเดอร์ HF: `Tokenizer::load(dir)` ถ้ามีไฟล์ tokenizer; GGUF: `tokenizer_from_gguf`) และเลือกอุปกรณ์ตาม "การตัดสินใจออกแบบ" ข้อ 10 เก็บความผูกโมเดล→tokenizer ไว้ในตารางของ `ffi/llm.rs` (key = handle ของโมเดล) แล้วลบออกเมื่อโมเดลถูก free ก่อน A10 เสร็จ "เลือกให้เอง" = CPU เสมอ (A10 เปลี่ยนให้ขึ้น GPU เมื่อทำได้ และตัวเลือก `"gpu"` ที่ขึ้นไม่ได้ต้อง error พร้อมเหตุผล)
- คำเตือนหน่วยความจำ: ก่อนอ่านน้ำหนัก ให้ประเมินขนาดจากผลรวมไบต์ของ tensor (ทั้ง HF และ GGUF รู้ได้จาก header) บวก KV cache ของ context เต็ม เทียบกับหน่วยความจำว่างของระบบ (Windows `GlobalMemoryStatusEx`, Linux `/proc/meminfo` `MemAvailable`, macOS `host_statistics64` ถ้าอ่านไม่ได้ให้ข้าม) ถ้าเกิน ให้ใส่ข้อความเตือนตามข้อ 10 ลง `LastError` แต่โหลดต่อ (ห้ามดึง crate ที่มีโค้ด C มาเพื่อเรื่องนี้ ถ้าต้องใช้ API ของระบบให้ใช้ crate ที่ workspace มีอยู่แล้ว หรือเขียน `extern` เองในโมดูลที่มี `cfg` ครบสามระบบ)
- `LLM_Generate$` และฟังก์ชันอื่นที่รับ `tok`: ส่ง `0` = ใช้ tokenizer ของโมเดล ถ้าไม่มี ให้ error `"this model has no tokenizer: pass one or use LLM_SetTokenizer"`
- `LLM_LoadTokenizer` รับไฟล์ `.gguf` ได้
- `LLM_Generate$` ใช้ `encode_prompt` (เติม BOS ให้ถ้าจำเป็น) และหยุดที่ `stop_ids()`
- `LocalBot::ask` = เรนเดอร์เทมเพลต → encode (ไม่เติม BOS ซ้ำ เพราะเทมเพลตใส่ไว้แล้ว) → generate โดยหยุดที่ `stop_ids()` → decode โดยไม่รวม token หยุด
- โมเดลที่ไม่มีเทมเพลตใช้รูปแบบสำรองตาม "การตัดสินใจออกแบบ" ข้อ 10 (ทำเป็น `fn fallback_prompt(messages: &Value) -> String` ใน `template.rs`) และเพิ่มข้อความ `"\nUser:"` เป็นตัวหยุดแบบข้อความ (ตัดคำตอบตรงที่เจอ)

- [x] **ขั้น 1: เขียนเทสต์ FFI ที่ยังไม่ผ่าน** ใน `ffi/llm.rs` `mod tests` (ใช้ฟังก์ชัน fixture ที่มีอยู่แล้วบรรทัด ~380)
  - `load_any_model_through_ffi`: `qb_ml_llm_load` กับ tiny_gpt2, tiny_qwen2 และ `gguf/tiny_llama_q4_0.gguf` คืน handle > 0 ทั้งสามไฟล์ และ `info` ของตัวที่สองขึ้นต้นด้วย `"qwen2:"`
  - `loaded_models_carry_their_tokenizer`: หลัง `qb_ml_llm_load(tiny_qwen2)` แล้ว `qb_ml_llm_tokenizer(model) > 0` และ `generate` ที่ส่ง tok = 0 ได้ผลเท่ากับส่ง tokenizer ตรงๆ ส่วนโมเดลจาก `LLM_GPT` ที่ไม่ได้แนบ tokenizer → error ข้อความตามข้างบน
  - `chat_prompt_through_ffi`: โมเดล `gguf/tiny_qwen2_f16.gguf` กับข้อความ `[{"role":"user","content":"hi"}]` ต้องได้สตริงเดียวกับ `want` ของกรณี "user อย่างเดียว + generation prompt" ใน `templates/qwen25.json` (แทนข้อความ user ในกรณีนั้นด้วย `hi` ตอนสร้าง fixture)
  - `chat_without_template_uses_the_fallback`: tiny_gpt2 (ไม่มีเทมเพลต) กับ system `"Be brief."` และ user `"hi"` → `LLM_ChatPrompt$` ได้ `"Be brief.\n\nUser: hi\nAssistant:"` และ `LLM_Info$` มีคำว่า `fallback chat format`
  - `local_bot_remembers_the_conversation` (ใน `bot.rs`): tiny_llama, temperature 0, ถามสองครั้ง → `messages_json` มี 4 ข้อความเรียง user/assistant/user/assistant, `forget` แล้วเหลือแค่ system, `history` → `restore` ได้สถานะเดิม, `add("robot", ..)` → error, `set("colour", ..)` → error ที่มีคำว่า `temperature`
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 3: เขียน export และตัวห่อใน `llm.bas`** (คอมเมนต์หัวไฟล์ต้องอัปเดตตัวอย่างให้ใช้ `LLM_Load`) แล้วรัน `gen-library.ps1`
- [x] **ขั้น 4: เขียนเอกสาร**
  - หัวข้อ `## llm` ทั้งสองภาษา: เพิ่มย่อหน้า "โมเดลที่โหลดได้" (ตารางตระกูลแบบย่อ, GGUF และชนิด quantization, ตัวเลือก q8_0) และประโยค "อยากคุยกับโมเดล ใช้ `DIM bot AS AI` แล้ว `bot.UseModel m` (ดูหัวข้อ ai)" กับ `LLM_ChatPrompt$` แล้วแก้บรรทัด `LLM_LoadGPT2` ให้เป็น `LLM_Load`
  - ตัวอย่างโค้ดที่ต้องใช้ไฟล์โมเดลจริงให้ใส่ `<!-- docs-test: skip needs a model file -->`
- [x] **ขั้น 5: conformance** `ml_llm_chat.bas` โหลด `crates/runtime/ml/tests/llm/gguf/tiny_llama_q8_0.gguf` ด้วยพาธที่อิงจากโฟลเดอร์ของ case (ดูว่า case อื่นอ้างไฟล์อย่างไร ถ้า runner ไม่รองรับพาธ ให้ข้ามการโหลดแล้วทดสอบแค่ `LLM_ChatPrompt$` กับ `LLM_Info$` ของ tokenizer/โมเดลที่สร้างในโปรแกรม) พิมพ์ `LLM_Info$` และผล greedy 5 token ออกมา แล้วเขียน `.deviation` แบบเดียวกับ `ml_llm.deviation`
- [x] **ขั้น 6: ตรวจ** สคริปต์ buildlock `llm-a9`: `cargo test -p qb-ml`, `cargo clippy -p qb-ml --all-targets -- -D warnings`, `scripts\setup_win.cmd` (QBNEX_CI=1), `cargo run -p qbnex-conformance -- --qb D:\QBNex-Rust\qb.exe --filter ml_llm` แล้วรัน `D:\QBNex-Rust\qb.exe` คอมไพล์ `examples\stdlib\ai_gpt2_hf.bas` ให้ผ่าน (แค่คอมไพล์)
- [x] **ขั้น 7: Commit** `feat(llm): LLM_Load for every supported model, chat templates and a local chat bot` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A12: stream คำตอบของโมเดลในเครื่องทีละชิ้น

**ไฟล์:**
- แก้: `crates/runtime/ml/src/llm.rs` (`GenSession`), `crates/runtime/ml/src/llm/bot.rs`, `crates/runtime/ml/src/ffi/llm.rs`

**Interface ที่สร้าง:**
```rust
pub struct GenSession { /* model, tokenizer, cache, ids ที่สร้างแล้ว, ไบต์ UTF-8 ที่ค้างอยู่, sampling, stop ids, stop text, max_new, done */ }
impl GenSession {
    pub fn new(g: &mut Graph, model: &Model, tok: &Tokenizer, prompt_ids: Vec<u32>, max_new: usize, s: Sampling, stop: Vec<u32>, stop_text: Option<String>) -> Result<GenSession>  // ทำ prefill ทันที
    pub fn next_piece(&mut self, g: &mut Graph) -> Result<Option<String>>  // สร้าง token ถัดไปหนึ่งตัวแล้วคืนข้อความที่ "ครบเป็นตัวอักษร" แล้ว (อาจเป็น "" ถ้าไบต์ยังไม่ครบ); None = จบแล้ว
    pub fn text(&self) -> String   // ข้อความทั้งหมดที่ได้จนถึงตอนนี้
}
```
```rust
impl LocalBot {
    pub fn start(&mut self, g: &mut Graph, text: &str) -> Result<(), String>   // เพิ่ม user แล้วเปิด GenSession (เปิดใหม่ระหว่างที่อันเก่ายังไม่จบ = ทิ้งอันเก่า)
    pub fn more(&mut self, g: &mut Graph) -> bool      // สร้าง token ไปเรื่อยๆ จนมีข้อความที่ครบตัวอักษรรอส่ง (true) หรือจบ (false; ตอนจบเพิ่ม assistant ลงประวัติ)
    pub fn piece(&mut self) -> String                  // คืนข้อความที่รอส่งแล้วล้างทิ้ง
}
```
export: `qb_ml_llm_bot_start`, `qb_ml_llm_bot_more`, `qb_ml_llm_bot_piece` (TYPE `AI` ใช้ใน `bot.Start`/`bot.More`/`bot.Piece`)
- รันในเธรดของโปรแกรม (ไม่ใช่เธรดแยก) เพราะ `Graph` อยู่ใน thread_local `more` จึงเป็นตัวสร้าง token ลูป `DO WHILE bot.More: PRINT bot.Piece;: LOOP` แสดงผลทีละคำได้โดยไม่ต้องวนรอ
- กติกา UTF-8: ไบต์ที่ decode ได้เก็บต่อท้ายบัฟเฟอร์ แล้วปล่อยออกเฉพาะส่วนนำที่เป็น UTF-8 สมบูรณ์ ไบต์ที่ไม่สมบูรณ์ค้างไว้รอ token ถัดไป ถ้าจบแล้วยังมีไบต์ค้าง ให้ปล่อยเป็น `U+FFFD`
- `stop_text` (รูปแบบสำรอง `"\nUser:"`) ต้องไม่หลุดออกไปบนจอ: กักข้อความท้ายไว้ยาวเท่ากับ `stop_text` จนกว่าจะแน่ใจว่าไม่ใช่จุดเริ่มของมัน
- `LocalBot::ask` (A9) ให้เขียนใหม่เป็น `start` แล้ววน `more`/`piece` จนจบ เพื่อให้มีทางเดียว

- [x] **ขั้น 1: เขียนเทสต์ที่ยังไม่ผ่าน**
  - `session_matches_generate`: ใช้ tiny_llama ที่ greedy ข้อความที่ต่อกันจาก `next_piece` ทุกชิ้นต้องเท่ากับ decode ของ `generate`
  - `stream_never_splits_a_character`: tokenizer `tok_qwen2` (ByteLevel) กับข้อความไทย `"ภาษาไทยสวัสดี"` แล้วจำลองการปล่อยทีละ token ของข้อความนี้ (ฟังก์ชันภายในที่รับ ids ตรงๆ) ทุกชิ้นต้องผ่าน `std::str::from_utf8` ได้และต่อกันได้ข้อความเดิม
  - `stop_text_is_not_shown`: ป้อน token ที่ decode เป็น `"ok\nUser: x"` → ข้อความที่ปล่อยออกรวมแล้วต้องเป็น `"ok"`
  - `bot_stream_equals_ask`: `LocalBot` สองตัวที่ตั้งเหมือนกัน (temperature 0) ตัวหนึ่ง `ask` อีกตัว `start` + `more`/`piece` จนจบ → ข้อความเท่ากันและประวัติเท่ากัน
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 3: เขียนโค้ดและ export** (ไม่มีตัวห่อ BASIC ใน task นี้ Task C1 เป็นผู้ใช้)
- [x] **ขั้น 4: รันเทสต์ให้ผ่าน** และ clippy ต้องสะอาด
- [x] **ขั้น 5: Commit** `feat(llm): stream local model answers piece by piece` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A13: ดาวน์โหลดโมเดลจาก Hugging Face ให้อัตโนมัติ (`hf:`)

**ไฟล์:**
- สร้าง: `crates/runtime/ext/src/hub.rs` (ดาวน์โหลดและ cache อยู่ใน qb-ext เพราะมี HTTP อยู่แล้ว)
- แก้: `crates/runtime/ext/src/ffi.rs` (`qb_ext_hub_*`), `crates/runtime/ext/src/http.rs` (ใช้ `request_stream` จาก B3 ถ้า B3 ยังไม่เสร็จให้ทำ `request_stream` ใน task นี้ก่อน แล้ว B3 ใช้ต่อ), `compiler/stdlib/llm.bas`, เอกสาร

**Interface ที่สร้าง:**
```rust
pub enum HubRef { File { repo: String, file: String, revision: String }, Repo { repo: String, revision: String } }
pub fn parse_ref(s: &str) -> Result<HubRef, String>   // "hf:owner/repo/path/file.gguf", "hf:owner/repo" (+ "@revision" ต่อท้าย repo ได้ ค่าเริ่มต้น "main")
pub fn cache_dir() -> PathBuf   // QBNEX_MODELS ถ้าตั้งไว้; Windows %LOCALAPPDATA%\QBNex\models; macOS ~/Library/Caches/QBNex/models; อื่นๆ $XDG_CACHE_HOME/qbnex/models หรือ ~/.cache/qbnex/models
pub fn fetch(r: &HubRef, progress: &AtomicU64 /* ไบต์ที่ได้ */, total: &AtomicU64) -> Result<PathBuf, String>  // คืนพาธไฟล์หรือโฟลเดอร์ในเครื่อง
pub fn alias(name: &str) -> Option<&'static str>   // ชื่อย่อ (ไม่สนตัวพิมพ์เล็กใหญ่) → "hf:..."
pub fn aliases() -> &'static [(&'static str, &'static str, &'static str)]  // (ชื่อย่อ, hf ref, คำอธิบายสั้น เช่น "Qwen2.5 0.5B, ~0.4 GB, fast, OK Thai")
```
ตารางชื่อย่อเริ่มต้น (ขั้น 1 ต้องตรวจว่าแต่ละไฟล์มีอยู่จริงด้วย `https://huggingface.co/api/models/{repo}` ก่อนใส่ ถ้าชื่อไฟล์ต่างไป ให้ใช้ชื่อจริง ถ้า repo หายไป ให้ตัดแถวนั้นแล้วบอกเจ้าของ):

| ชื่อย่อ | hf ref |
|---|---|
| `qwen-0.5b` | `hf:Qwen/Qwen2.5-0.5B-Instruct-GGUF/qwen2.5-0.5b-instruct-q4_k_m.gguf` |
| `qwen-1.5b` | `hf:Qwen/Qwen2.5-1.5B-Instruct-GGUF/qwen2.5-1.5b-instruct-q4_k_m.gguf` |
| `llama-1b` | `hf:bartowski/Llama-3.2-1B-Instruct-GGUF/Llama-3.2-1B-Instruct-Q4_K_M.gguf` |
| `llama-3b` | `hf:bartowski/Llama-3.2-3B-Instruct-GGUF/Llama-3.2-3B-Instruct-Q4_K_M.gguf` |

export: `qb_ext_hub_start(ref)` (เริ่มดาวน์โหลดในเธรดแยก รับทั้ง `hf:` และชื่อย่อ ถ้ามีใน cache แล้วจบทันที), `qb_ext_hub_progress() -> f64` (0..1, -1 = error), `qb_ext_hub_total() -> i64` (ไบต์), `qb_ext_hub_path()` (พาธเมื่อเสร็จ), `qb_ext_hub_resolve(name)` (ชื่อย่อ → hf ref, อย่างอื่นคืนเดิม), `qb_ext_hub_aliases()` (หนึ่งบรรทัดต่อชื่อ: `ชื่อย่อ - คำอธิบาย`)
- URL ไฟล์: `https://huggingface.co/{repo}/resolve/{revision}/{file}` ส่วนรายชื่อไฟล์ของ repo (สำหรับแบบ `Repo`) อ่านจาก `https://huggingface.co/api/models/{repo}/revision/{revision}` (field `siblings[].rfilename`) แล้วดาวน์โหลดเฉพาะ `config.json`, `generation_config.json`, `tokenizer.json`, `tokenizer_config.json`, `vocab.json`, `merges.txt`, `*.safetensors`, `model.safetensors.index.json` (ตรวจสองที่อยู่นี้กับเอกสาร Hugging Face Hub ก่อนเขียน และเพิ่มลงหัวข้อแหล่งอ้างอิง)
- ถ้ามี env `HF_TOKEN` ให้ส่ง `Authorization: Bearer {HF_TOKEN}` (โมเดลที่ต้องขอสิทธิ์) ถ้าได้ 401/403 → error `"this model needs a Hugging Face account: accept its license on huggingface.co and set HF_TOKEN"`
- เก็บที่ `{cache_dir}/{owner}--{repo}/{revision}/{file}` เขียนลง `{file}.part` ก่อน เสร็จแล้วค่อย rename ถ้ามี `.part` อยู่แล้วให้ต่อด้วย header `Range` ถ้าเซิร์ฟเวอร์ไม่ตอบ 206 ให้เริ่มใหม่
- ถ้าไฟล์ครบอยู่ใน cache แล้ว ไม่ต้องต่อเน็ตเลย (ใช้งานออฟไลน์ได้)
- BASIC: `LLM_Load("hf:...")` และ `LLM_Load("qwen-0.5b")` ดาวน์โหลดแบบรอจนเสร็จโดยไม่แสดงอะไร (ชั้นล่าง) ส่วนการแสดงความคืบหน้าบนจออยู่ใน TYPE `AI` (Task C1) `llm.bas` ทำ `LLM_Load` ให้เรียก `qb_ext_hub_resolve` แล้วถ้าได้ `hf:` ให้ `qb_ext_hub_start` และรอด้วย `_LIMIT 20` จน progress เป็น 1 หรือ -1

- [x] **ขั้น 1: เขียนเทสต์ที่ยังไม่ผ่าน** ใน `hub.rs` ใช้ `testserver::start_scripted` (B2 ถ้ายังไม่มีให้ทำใน task นี้) และตั้ง env `QBNEX_HF_ENDPOINT` ให้ชี้ไปที่เซิร์ฟเวอร์จำลอง (ค่าเริ่มต้น `https://huggingface.co`) และ `QBNEX_MODELS` ให้ชี้ไปที่โฟลเดอร์ชั่วคราว
  - `parse_refs`: ทั้งสองรูปแบบ และ `@revision` และ `hf:onlyowner` → `Err`
  - `cache_dir_per_os`: ตรวจว่า `QBNEX_MODELS` มาก่อน (ส่วนแต่ละ OS ตรวจด้วย `cfg` เท่าที่รันบนเครื่องนั้นได้)
  - `file_is_downloaded_once`: เรียก `fetch` สองครั้ง → เซิร์ฟเวอร์ได้ request ครั้งเดียว
  - `interrupted_download_is_not_used`: เซิร์ฟเวอร์ตัดการเชื่อมต่อกลางไฟล์ → `Err`, ไม่มีไฟล์ชื่อจริง มีแค่ `.part`; ครั้งที่สองเซิร์ฟเวอร์ตอบ 206 กับส่วนที่เหลือ → ไฟล์ครบและเนื้อหาถูก
  - `gated_model_explains_the_token`: 401 → ข้อความที่มี `HF_TOKEN`
  - `repo_download_takes_only_model_files`: รายชื่อไฟล์มี `README.md` กับ `onnx/model.onnx` ด้วย → ไม่ถูกดาวน์โหลด
  - `aliases_resolve`: `alias("Qwen-0.5B")` ได้ค่าเดียวกับ `alias("qwen-0.5b")`, ชื่อที่ไม่มี → `None`, ทุกแถวใน `aliases()` ผ่าน `parse_ref`
  - `aliases_exist_online` (`#[ignore]` เพราะต้องใช้เน็ต): ทุกไฟล์ในตารางตอบ 200 กับ HEAD (รันมือครั้งเดียวตอนทำ task นี้ แล้วรายงานผล)
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน** (`cargo test -p qb-ext --lib hub`)
- [x] **ขั้น 3: เขียนโค้ด, export, ตัวห่อ**, รัน `gen-library.ps1` และเขียนเอกสาร (ที่เก็บ cache, วิธีลบ, `HF_TOKEN`, `QBNEX_MODELS`, ขนาดไฟล์ที่ควรเริ่ม: โมเดล 0.5B–1.5B แบบ q4)
- [x] **ขั้น 4: รันเทสต์ให้ผ่าน**, clippy ของ qb-ext และ `cargo check -p qb-ext --target wasm32-unknown-unknown` (ใน wasm ให้ `fetch` คืน error แบบเดียวกับ HTTP)
- [x] **ขั้น 5: Commit** `feat(llm): download models from Hugging Face with hf: paths` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A10: inference ของ decoder บน GPU

**ไฟล์:**
- สร้าง: `crates/runtime/ml/src/llm/decoder_gpu.rs`
- แก้: `crates/runtime/ml/src/gpu/kernels.rs`, `gpu/shaders.rs`, `gpu/stub.rs` (ฟังก์ชันว่างเมื่อไม่มีฟีเจอร์ `gpu`), `llm/decoder.rs`, `nn.rs` (`Model::to` ส่งต่อให้ `Decoder::to_device`)

**Interface ที่สร้าง:**
```rust
impl Decoder { pub fn to_device(&self, d: Device) -> Result<()>; pub fn on_gpu(&self) -> bool }  // เก็บน้ำหนัก GPU ไว้ใน RwLock<Option<GpuWeights>> ภายใน Decoder
// kernels ใหม่ (ตั้งชื่อตามแบบใน kernels.rs):
pub fn rms_norm(x: &Buf, w: &Buf, rows: usize, c: usize, eps: f32, plus_one: bool) -> Arc<Buf>
pub fn rope(x: &Buf, t: usize, heads: usize, head_dim: usize, rot_dims: usize, past: usize, cos: &Buf, sin: &Buf, interleaved: bool) -> Arc<Buf>
pub fn swiglu(gate: &Buf, up: &Buf, n: usize, gelu: bool) -> Arc<Buf>
pub fn attend_cached_gqa(q: &Buf, kc: &Buf, vc: &Buf, t: usize, heads: usize, kv_heads: usize, d: usize, cap: usize, past: usize, scale: f32, window: u32) -> Arc<Buf>  // window 0 = ไม่จำกัด
```
- ขอบเขต: เฉพาะน้ำหนัก F32/F16/BF16 (ตอนอัปโหลดให้แปลงเป็น f32) ถ้ามี Matrix ที่ quantize อยู่แม้แต่ตัวเดียว `to_device(gpu)` ต้อง error ว่า `"quantized weights run on the CPU only"` แล้วทุกอย่างยังอยู่บน CPU
- MoE ไม่ขึ้น GPU (error ข้อความเดียวกันแต่เปลี่ยนเหตุผลเป็น `"mixture-of-experts models run on the CPU only"`)

- [x] **ขั้น 1: เขียนเทสต์ที่ยังไม่ผ่าน** ใน `gpu/tests.rs` ทำแบบเดียวกับ `gpt2_inference_on_the_gpu_matches_transformers` (ใช้ `gpu_or_skip()`)
  - `decoder_inference_on_the_gpu_matches_the_cpu`: ทั้งหกตระกูลของ A4 (ไม่รวม mixtral) ทั้งแบบป้อนครั้งเดียวและทีละ token ห่าง ≤ 1e-3
  - `quantized_decoder_stays_on_the_cpu`
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน** (`cargo test -p qb-ml --features gpu --lib gpu::tests::decoder`)
- [x] **ขั้น 3: เขียน kernel และ `decoder_gpu::infer`** (ตามแบบ `llm/gpu.rs` เดิม)
- [x] **ขั้น 4: รันเทสต์ให้ผ่าน** ทั้งแบบมีและไม่มีฟีเจอร์ `gpu` และ clippy ทั้งสองแบบต้องสะอาด
- [x] **ขั้น 5: Commit** `feat(ml): run decoder models on the GPU` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task A11: Mixtral (MoE)

**ไฟล์:**
- แก้: `crates/runtime/ml/src/llm/decoder.rs`, `llm/gguf.rs`
- สร้าง fixture: `tests/llm/tiny_mixtral/` (HF, 4 experts top-2) และ `gguf/tiny_mixtral_f32.gguf` (`ffn_*_exps` แบบ 3 มิติ)

**Interface ที่สร้าง:** `impl GgufFile { pub fn tensor_stack(&self, name: &str) -> Result<Option<Vec<Matrix>>> }` แบ่ง tensor 3 มิติ (แกนนอกสุดคือ expert) ออกเป็น Matrix ละ expert

ส่วนที่เหลือของตัวโหลดและ inference ของ MoE ต่อจาก A4 (ใน A4 ให้ `experts: Some(..)` error ว่า `"mixture-of-experts layers are not supported yet"` ก่อน แล้วค่อยเอาออกใน task นี้)

- [x] **ขั้น 1: ขยาย `make_fixtures.py`** สร้าง `MixtralForCausalLM` ตามขนาดใน A4 โดยตั้ง `num_local_experts=4`, `num_experts_per_tok=2` และเขียน GGUF ด้วย tensor `ffn_{gate,up,down}_exps` กับ `ffn_gate_inp`
- [x] **ขั้น 2: เขียนเทสต์ที่ยังไม่ผ่าน** `mixtral_matches_transformers` (HF และ GGUF, ป้อนครั้งเดียวและทีละ token, ห่าง ≤ 1e-4) และ `mixtral_greedy_generation_matches_transformers`
- [x] **ขั้น 3: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 4: เขียนโค้ด** (คำนวณ expert ทีละ token แบบขนานด้วย rayon)
- [x] **ขั้น 5: รันเทสต์ให้ผ่าน** และ clippy ต้องสะอาด
- [x] **ขั้น 6: Commit** `feat(ml): Mixtral mixture-of-experts models` — commit รวมตามทาง (ดู "สถานะล่าสุด")

---

# ทาง B — โมเดลผ่าน HTTP API

### Task B1: preset, ประกอบ request และแยก reply (ไม่ใช้ network)

**ไฟล์:**
- สร้าง: `crates/runtime/ext/src/chat.rs`
- แก้: `crates/runtime/ext/src/lib.rs` (`pub mod chat;`), `crates/runtime/ext/Cargo.toml` (เพิ่ม `serde_json = "1"` ใน `[dependencies]`)

**Interface ที่สร้าง:**
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api { Anthropic, OpenAi, Gemini }
pub struct Preset { pub name: &'static str, pub api: Api, pub base_url: &'static str, pub key_env: &'static [&'static str], pub key_required: bool, pub default_model: Option<&'static str> }  // key_env: อ่านตามลำดับ ตัวแรกที่มีค่าชนะ
pub const PRESETS: &[Preset];
pub fn preset(name: &str) -> Result<&'static Preset, String>  // ไม่สนตัวพิมพ์เล็กใหญ่; ชื่อที่ไม่รู้จัก -> "unknown chat service \"x\"; known: anthropic, openai, ..."
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Role { User, Assistant }
pub struct Chat {
    pub preset: &'static Preset, pub model: String, pub base_url: String, pub key: Option<String>,
    pub system: String, pub history: Vec<(Role, String)>, pub max_tokens: u32,
    pub temperature: Option<f32>, pub timeout_ms: i64,
}
pub struct Request { pub url: String, pub headers: String, pub body: String }   // headers = "Name: value\r\n..." ตามที่ http::request รับ
pub struct Reply { pub text: String, pub stop: String, pub input_tokens: u64, pub output_tokens: u64 }
impl Chat {
    pub fn new(service: &str, model: &str) -> Result<Chat, String>   // model "" ใช้ default_model ถ้า preset ไม่มีค่าเริ่มต้นจะ error "model is required for {service}"
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> // "key", "base_url", "max_tokens", "temperature", "top_p", "timeout" (วินาที เหมือนที่ผู้ใช้พิมพ์ใน `bot.Timeout`); ชื่ออื่นให้ error ที่บอกชื่อที่ใช้ได้
    pub fn request(&self, stream: bool) -> Result<Request, String>     // key: ใช้ self.key ก่อน ถ้าไม่มีอ่านจาก env ใน key_env ตามลำดับ ถ้า key_required แต่ไม่มีเลย -> "no API key: set the {ENV ตัวแรก} environment variable or the \"key\" setting" (ข้อความนี้อยู่ใน Rust จึงไม่เอ่ยชื่อคำสั่ง BASIC เอกสาร `ai` อธิบายว่า "key setting" คือ `bot.Key`) ถ้าไม่ required และไม่มี key ก็ไม่ใส่ header auth
}
pub fn parse_reply(api: Api, status: u16, body: &[u8]) -> Result<Reply, String>
```

ค่า preset (ตรวจกับเอกสารทางการแล้วเมื่อ 2026-12-07 แหล่งอยู่ในหัวข้อ "แหล่งอ้างอิง" ท้ายแผน):
| name | api | base_url | key_env | key_required | default_model |
|---|---|---|---|---|---|
| anthropic | Anthropic | `https://api.anthropic.com/v1` | `ANTHROPIC_API_KEY` | ใช่ | `claude-opus-5-5` |
| openai | OpenAi | `https://api.openai.com/v1` | `OPENAI_API_KEY` | ใช่ | — |
| gemini | Gemini | `https://generativelanguage.googleapis.com/v1beta` | `GOOGLE_API_KEY`, `GEMINI_API_KEY` (เอกสาร Google บอกว่าถ้ามีทั้งคู่ `GOOGLE_API_KEY` ชนะ) | ใช่ | — |
| openrouter | OpenAi | `https://openrouter.ai/api/v1` | `OPENROUTER_API_KEY` | ใช่ | — |
| groq | OpenAi | `https://api.groq.com/openai/v1` | `GROQ_API_KEY` | ใช่ | — |
| mistral | OpenAi | `https://api.mistral.ai/v1` | `MISTRAL_API_KEY` | ใช่ | — |
| deepseek | OpenAi | `https://api.deepseek.com` (**ไม่มี** `/v1` เอกสารไม่ได้รับรองว่า `/v1` ใช้ได้) | `DEEPSEEK_API_KEY` | ใช่ | — |
| ollama | OpenAi | `http://localhost:11434/v1` | `OLLAMA_API_KEY` | ไม่ | — |
| lmstudio | OpenAi | `http://localhost:1234/v1` | — | ไม่ | — |
| llamacpp | OpenAi | `http://127.0.0.1:9931/v1` (README ของ llama.cpp server ตอนนี้บอกว่าพอร์ตเริ่มต้นคือ 9931 ส่วน 8080 มีเฉพาะในตัวอย่าง Docker) | `LLAMA_API_KEY` (ใช้เฉพาะเมื่อเปิดเซิร์ฟเวอร์ด้วย `--api-key`) | ไม่ | — |

หมายเหตุจากเอกสาร:
- พอร์ตของ LM Studio และ llama.cpp เป็นค่าเริ่มต้นที่ผู้ใช้เปลี่ยนได้ เอกสาร BASIC ต้องบอกให้ใช้ `bot.Server "http://localhost:<พอร์ต>/v1"` เมื่อเปิดเซิร์ฟเวอร์ที่พอร์ตอื่น
- OpenAI แนะนำ Responses API (`/v1/responses`) สำหรับโปรเจกต์ใหม่ แต่ Chat Completions ยังเป็น endpoint ที่ใช้งานอยู่และไม่มีประกาศเลิกใช้ แผนนี้ใช้ Chat Completions เพราะเป็นรูปแบบที่เซิร์ฟเวอร์อื่นทุกตัวในตารางรองรับ
- OpenRouter มี header เสริม `HTTP-Referer` และ `X-OpenRouter-Title` ไว้สำหรับจัดอันดับ ไม่ต้องส่ง

รูปแบบ request:
- **Anthropic:** `POST {base}/messages`
  - header: `x-api-key: {key}`, `anthropic-version: 2026-10-21`, `content-type: application/json`
  - body: `{"model","max_tokens","system"?,"messages":[{"role":"user"|"assistant","content":"..."}],"stream"?}` ไม่ส่ง temperature (ดูการตัดสินใจข้อ 9)
  - reply: ต่อ `text` ของทุก block ใน `content` ที่ `type == "text"` (ข้าม `thinking`); `stop_reason`; `usage.input_tokens`/`output_tokens`
  - ถ้า `stop_reason == "refusal"` → `Err("anthropic declined the request (refusal)")`
- **OpenAi:** `POST {base}/chat/completions`
  - header: `Authorization: Bearer {key}` (ไม่มี key ก็ไม่ใส่), `content-type: application/json`
  - body: `{"model","messages":[{"role":"system",...}?, ...],"temperature"?,"stream"?}` ส่วนจำนวน token: preset `openai` ใช้ `max_completion_tokens` (เอกสาร OpenAI บอกว่า `max_tokens` เลิกใช้แล้วและใช้กับโมเดล o-series ไม่ได้) preset อื่นใช้ `max_tokens` (Groq, Mistral, DeepSeek, Ollama รับค่านี้ตามเอกสาร) ถ้าเป็น stream ให้ใส่ `"stream_options":{"include_usage":true}` เพื่อให้ได้จำนวน token
  - ส่ง `temperature` เฉพาะเมื่อผู้ใช้ตั้งค่าไว้ (โมเดล reasoning บางตัวไม่รับพารามิเตอร์ sampling)
  - reply: `choices[0].message.content` (อาจเป็น `null` ให้ถือเป็น `""`), `choices[0].finish_reason`, `usage.prompt_tokens`/`completion_tokens`
- **Gemini:** `POST {base}/models/{model}:generateContent` (ถ้า stream ใช้ `:streamGenerateContent?alt=sse`)
  - header: `x-goog-api-key: {key}` (ตัวอย่าง REST ของ generateContent ในเอกสารส่ง key เป็น `?key=` ใน URL ส่วน header นี้เอกสารใช้กับ endpoint อื่นของ Gemini API เราเลือก header เพื่อให้ key ไม่อยู่ใน URL ห้ามเปลี่ยนเป็น `?key=` ถ้า header ใช้ไม่ได้จริง ให้หยุดแล้วรายงานเจ้าของ)
  - body (camelCase ตามเอกสารอ้างอิง): `{"systemInstruction":{"parts":[{"text":...}]}?,"contents":[{"role":"user"|"model","parts":[{"text":...}]}],"generationConfig":{"maxOutputTokens","temperature"?}}` (Gemini 3.6 ขึ้นไปไม่สนใจ temperature ส่งไปก็ไม่ error)
  - reply: ต่อ `text` ของ `candidates[0].content.parts[*]` **โดยข้าม part ที่มี `"thought": true`** (ส่วนความคิดของโมเดล thinking), `candidates[0].finishReason`, `usageMetadata.promptTokenCount`/`candidatesTokenCount` (ไม่รวม `thoughtsTokenCount`)
  - `finishReason` ที่เป็น `SAFETY`, `PROHIBITED_CONTENT`, `BLOCKLIST`, `SPII` → `Err("gemini blocked the answer ({reason})")`; ถ้าไม่มี `candidates` แต่มี `promptFeedback.blockReason` → `Err` แบบเดียวกัน
- **Error (status ≥ 400):** `Err(format!("{api} {status}: {message}"))` message มาจาก `error.message` (Anthropic ใช้ `{"type":"error","error":{"type","message"}}` ส่วน OpenAI กับ Gemini ก็ใช้ object `error` ที่มี `message` แต่เอกสารที่อ่านไม่ได้แสดงตัวอย่าง body เต็มของสองเจ้านี้ ดังนั้นต้องอ่านแบบไม่บังคับ) ถ้าอ่านไม่ได้ ใช้ 200 ไบต์แรกของ body ถ้า body ไม่ใช่ JSON → `Err("{api}: the answer is not JSON")`
- ถ้ามี header `Retry-After` ในคำตอบ 429/503 ให้ต่อท้าย error ว่า `" (retry after {n} s)"` แต่ไม่ต้อง retry เอง

- [x] **ขั้น 1: เขียนเทสต์ที่ยังไม่ผ่าน** ใน `chat.rs` `mod tests`
  - `anthropic_request_shape`: system + 2 รอบ ต้องได้ URL, header สามตัว และ body ที่ parse แล้วเท่ากับ JSON ที่คาดไว้ (เทียบเป็น `serde_json::Value`) และเมื่อตั้ง temperature แล้ว body ต้องไม่มี key `temperature`
  - `openai_request_shape`: preset `openai` ใช้ `max_completion_tokens` แต่ preset `ollama` ใช้ `max_tokens` และไม่มี header `Authorization`
  - `gemini_request_shape`: assistant กลายเป็น role `model` และ system อยู่ใน `systemInstruction`
  - `replies_of_each_api`: body ตัวอย่างของแต่ละ API แยกได้ `text`, `stop` และจำนวน token ครบ ตัวอย่างของ Anthropic ให้มี block `thinking` ข้อความว่างนำหน้า ตัวอย่างของ Gemini ให้มี part `{"thought": true, "text": "..."}` นำหน้า (ต้องไม่อยู่ในผล) ตัวอย่างของ OpenAI ให้มีกรณี `content: null`
  - `gemini_safety_block_is_an_error`: `finishReason: "SAFETY"` → `Err` ที่มีคำว่า `SAFETY`
  - `deepseek_and_llamacpp_urls`: preset `deepseek` ได้ URL `https://api.deepseek.com/chat/completions` และ preset `llamacpp` ได้ `http://127.0.0.1:9931/v1/chat/completions`
  - `errors_and_refusals`: 401 ของแต่ละ API ให้ข้อความที่มี status กับ message; Anthropic ที่ `stop_reason: "refusal"` → `Err` และ body `"<html>"` → `Err` ว่าไม่ใช่ JSON
  - `missing_key_and_unknown_service`
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน** (`cargo test -p qb-ext --lib chat`)
- [x] **ขั้น 3: เขียนโค้ด**
- [x] **ขั้น 4: รันเทสต์ให้ผ่าน** และ clippy ต้องสะอาด
- [x] **ขั้น 5: Commit** `feat(ext): chat request and reply formats for Anthropic, OpenAI and Gemini` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task B2: ส่งจริงผ่าน HTTP + เซิร์ฟเวอร์จำลองสำหรับเทสต์

**ไฟล์:**
- แก้: `crates/runtime/ext/src/http.rs` (`testserver::start_scripted`), `crates/runtime/ext/src/chat.rs`

**Interface ที่สร้าง:**
```rust
// http::testserver
pub struct Seen { pub method: String, pub path: String, pub headers: Vec<(String, String)>, pub body: Vec<u8> }
/// ตอบตามลำดับ ครั้งละหนึ่ง response (status, content-type, body เป็นก้อนๆ ส่งทีละก้อนโดย flush ทุกก้อน, ตัดการเชื่อมต่อก่อนจบหรือไม่)
/// แล้วส่ง request ที่ได้รับกลับมาทาง channel
pub fn start_scripted(replies: Vec<(u16, String, Vec<Vec<u8>>, bool)>) -> (String, std::sync::mpsc::Receiver<Seen>)
// chat
impl Chat { pub fn ask(&mut self, text: &str) -> Result<Reply, String> }  // เพิ่ม user เข้า history, ส่ง, ถ้าสำเร็จเพิ่ม assistant ถ้าไม่สำเร็จเอา user ที่เพิ่งเพิ่มออก
```

- [x] **ขั้น 1: เขียนเทสต์ที่ยังไม่ผ่าน**
  - `ask_round_trip_against_a_local_server`: ทั้งสาม API ตั้ง `base_url` เป็นเซิร์ฟเวอร์จำลอง แล้ว `ask("hi")` ได้ข้อความที่ตอบ history ยาว 2 และ `Seen` มี path กับ header ถูกต้อง
  - `failed_ask_leaves_history_unchanged`: เซิร์ฟเวอร์ตอบ 500 → `Err` และ history ไม่เปลี่ยน
  - `errors_never_contain_the_key`: ตั้ง key `"sk-secret-123"` แล้วให้เซิร์ฟเวอร์ตอบ 401 พร้อม message ที่สะท้อน header กลับมา (body `{"error":{"message":"bad key sk-secret-123"}}`) ข้อความ error ต้องไม่มี `sk-secret-123` (ให้แทนด้วย `***` ทุกที่ก่อนคืน)
  - `refused_connection_names_the_service`: base_url ชี้ไปที่พอร์ตปิด → `Err` ขึ้นต้นด้วยชื่อ API
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 3: เขียน `start_scripted` และ `Chat::ask`** (ใช้ `http::request` เดิม ใน wasm ให้คืน error แบบเดียวกับ http)
- [x] **ขั้น 4: รันเทสต์ให้ผ่าน** และ clippy ต้องสะอาด
- [x] **ขั้น 5: Commit** `feat(ext): send chat requests and keep the conversation` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task B3: Streaming (SSE) แบบถามหาชิ้นข้อความ

**ไฟล์:**
- แก้: `crates/runtime/ext/src/http.rs` (`request_stream`), `crates/runtime/ext/src/chat.rs`

**Interface ที่สร้าง:**
```rust
// http
/// เหมือน request แต่ส่ง body ของคำตอบมาทีละชิ้นให้ on_chunk (ถ้าคืน false = หยุดอ่าน) แล้วคืน status กับ header
pub fn request_stream(method: &str, url: &str, headers: &str, body: &[u8], timeout_ms: i64, on_chunk: &mut dyn FnMut(&[u8]) -> bool) -> Result<(u16, Vec<u8>), String>
// chat
pub struct SseParser { /* บัฟเฟอร์บรรทัด */ }
impl SseParser { pub fn feed(&mut self, bytes: &[u8]) -> Vec<(String, String)> }  // คืน (event, data) ทุกเหตุการณ์ที่ครบแล้ว รองรับ \n และ \r\n และ data หลายบรรทัด
pub fn stream_piece(api: Api, event: &str, data: &str) -> Result<Option<StreamStep>, String>
pub enum StreamStep { Text(String), Done { stop: String } }
pub struct Stream { /* Arc<Mutex<VecDeque<String>>>, done: Arc<AtomicBool>, error: Arc<Mutex<Option<String>>>, thread handle */ }
impl Chat { pub fn start(&mut self, text: &str) -> Result<Stream, String> }  // ส่งในเธรดใหม่ เมื่อจบให้เพิ่ม user+assistant (ข้อความเต็ม) เข้า history
impl Stream { pub fn next(&self) -> Option<String>; pub fn done(&self) -> bool; pub fn error(&self) -> Option<String> }
```
เหตุการณ์ที่ใช้:
- Anthropic: `content_block_delta` ที่ `delta.type == "text_delta"` → Text, `message_stop` → Done, `error` → Err
- OpenAI: `choices[0].delta.content` ที่ไม่ว่าง → Text, chunk ที่ `choices` ว่างแต่มี `usage` → เก็บจำนวน token, บรรทัด `data: [DONE]` → Done (chunk แรกมีแค่ `delta.role` ให้ข้าม)
- Gemini: ทุก `data:` เป็น `GenerateContentResponse` หนึ่งก้อน → ต่อ text ของ parts (ข้าม `thought: true`) เก็บ `usageMetadata` ล่าสุด และเมื่อมี `finishReason` → Done (เอกสารไม่ได้ระบุเครื่องหมายจบ stream การเห็น `finishReason` จึงเป็นตัวบอกว่าจบครบ)

ถ้าการเชื่อมต่อจบก่อนเจอ Done ให้ `error = "the {api} stream ended before the answer was complete"` และ `done = true`

- [x] **ขั้น 1: เขียนเทสต์ที่ยังไม่ผ่าน**
  - `sse_parser_handles_split_chunks`: ป้อนข้อความ SSE ตัวอย่างของ Anthropic (ตามลำดับใน `curl/examples.md` ของ claude-api: `message_start` … `message_stop`) ที่หั่นทีละ 7 ไบต์ ต้องได้เหตุการณ์เท่ากับการป้อนทีเดียว
  - `stream_each_api_against_a_local_server`: เซิร์ฟเวอร์จำลองส่ง 3 ชิ้นแยกกัน วน `next()` จนกว่า `done()` ข้อความที่ต่อกันต้องเท่ากับคำตอบเต็ม และ history ได้รับ assistant
  - `stream_cut_short_ends_with_an_error`: เซิร์ฟเวอร์ตัดการเชื่อมต่อหลังชิ้นแรก → ภายใน 5 วินาที `done()` เป็นจริงและ `error()` มีคำว่า `ended before`
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 3: เขียนโค้ด** ใน `request_stream` ให้ใช้ redirect/TLS/timeout ร่วมกับ `request_with_roots` (แยกเป็นฟังก์ชันภายในที่ใช้ร่วมกัน ไม่คัดลอกโค้ด)
- [x] **ขั้น 4: รันเทสต์ให้ผ่าน** และเทสต์ http เดิมต้องยังผ่าน clippy ต้องสะอาด
- [x] **ขั้น 5: Commit** `feat(ext): stream chat answers piece by piece` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task B4: export ของ chat สำหรับ TYPE `AI` และเซิร์ฟเวอร์จำลอง

ไม่มีโมดูล BASIC `chat` (ผู้ใช้ใช้ TYPE `AI` ของ Task C1) task นี้ทำแค่ export ฝั่ง Rust ให้ `ai.bas` เรียก

**ไฟล์:**
- แก้: `crates/runtime/ext/src/ffi.rs` (export ทั้งหมดอยู่ที่นี่)

**Interface ที่สร้าง (export, handle เป็น i64 นับจาก 1, ข้อความ error เก็บต่อ handle และใน result buffer):**
`qb_ext_chat_new(spec_p, spec_l) -> i64` (spec = `"service"` หรือ `"service:model"` แยกที่ `:` ตัวแรก), `qb_ext_chat_set(h, name, value) -> i32`, `qb_ext_chat_system(h, text)`, `qb_ext_chat_add(h, role, text) -> i32` (role `user`/`ai`/`assistant`), `qb_ext_chat_ask(h, text) -> i32` (คำตอบผ่าน result buffer), `qb_ext_chat_start(h, text) -> i32`, `qb_ext_chat_more(h) -> i32` (รอจนมีชิ้นใหม่หรือจบ ใช้ `Condvar` ไม่วน CPU; 1 = มีชิ้นรอ, 0 = จบ), `qb_ext_chat_piece(h)`, `qb_ext_chat_last(h)`, `qb_ext_chat_tokens(h, which) -> i64`, `qb_ext_chat_forget(h)`, `qb_ext_chat_history(h)`, `qb_ext_chat_restore(h, json) -> i32`, `qb_ext_chat_error(h)`, `qb_ext_chat_info(h)` (`"anthropic claude-opus-5-5"` ไม่มี key), `qb_ext_chat_free(h)`, `qb_ext_chat_services()` (ชื่อ preset ทั้งหมด หนึ่งบรรทัดต่อชื่อ)
- `Stream` ของ B3 ต้องมีตัวรอ (`Condvar` คู่กับคิว) เพื่อให้ `more` บล็อกได้จนชิ้นถัดไปมาถึง
- Rust: เก็บ handle ใน `static CHATS: Mutex<Vec<Option<ChatSlot>>>` (ไม่ใช้ thread_local เพราะ stream อยู่ในอีกเธรด)
- ส่งข้อความกลับด้วยกลไก result buffer เดิมของ qb-ext (ทำแบบเดียวกับ `qb_ext_http` + `Ext_Result$`)
- เพิ่ม export สำหรับเทสต์ `qb_ext_test_chat_server(api: i32, reply_p, reply_l) -> i64` ที่คืน base URL ผ่าน result buffer (ตามแบบ `qb_ext_test_http_server`) ให้ conformance ใช้โดยไม่ออก internet เซิร์ฟเวอร์นี้ตอบได้หลายครั้ง (อย่างน้อย 8 request) ทั้งแบบปกติและแบบ stream (ดูจาก `"stream": true` ใน body) ในรูปแบบของ API ที่เลือก ถ้า reply เป็นสตริง `"{count}"` ให้แทนด้วยจำนวน message ที่ได้รับใน request นั้น (Task C1 ใช้ตรวจว่าส่งประวัติครบ)

- [x] **ขั้น 1: เขียนเทสต์ FFI ที่ยังไม่ผ่าน** ใน `ffi.rs` `mod tests`
  - `chat_ffi_round_trip`: ทั้งสาม API กับเซิร์ฟเวอร์จำลอง: new → set base_url/key → ask สองครั้ง (ครั้งที่สองเซิร์ฟเวอร์ตอบ `{count}` ต้องได้ `3`) → start + more/piece จนจบได้ข้อความเต็ม → tokens > 0 → free แล้ว handle เดิมต้อง error
  - `chat_more_blocks_without_spinning`: เซิร์ฟเวอร์ส่งชิ้นห่างกัน 200 ms → `more` คืน 1 สามครั้งแล้ว 0 และเวลา CPU ของเธรดเทสต์น้อยกว่าครึ่งของเวลาที่ผ่านไป (ถ้าวัดเวลา CPU ข้ามระบบไม่ได้ ให้ตรวจแค่จำนวนครั้งที่ `more` ถูกเรียกเท่ากับ 4)
  - `chat_spec_parsing`: `"anthropic"`, `"ollama:llama3.2:3b"` (โมเดลคือ `llama3.2:3b`), `"nope"` → error ที่ลิสต์ชื่อบริการ, `"openai"` เปล่า → `model is required for openai`
  - `info_never_shows_the_key`
- [x] **ขั้น 2: รันให้เห็นว่าไม่ผ่าน**
- [x] **ขั้น 3: เขียน export** (ไม่มีไฟล์ `.bas` ใน task นี้)
- [x] **ขั้น 4: ตรวจ** สคริปต์ buildlock `chat-b4`: `cargo test -p qb-ext`, clippy ของ qb-ext, `cargo check -p qb-ext --target wasm32-unknown-unknown`
- [x] **ขั้น 5: Commit** `feat(ext): chat exports for Anthropic, OpenAI-compatible and Gemini APIs` — commit รวมตามทาง (ดู "สถานะล่าสุด")

---

# ชั้นใช้งานง่าย

### Task C1: TYPE `AI` — คำสั่งชุดเดียวสำหรับทุกโมเดล

ทำหลัง A9, A12, A13 และ B4 เสร็จ รูปแบบทั้งหมดตาม "การตัดสินใจออกแบบ" ข้อ 11

**ไฟล์:**
- สร้าง: `compiler/stdlib/ai.bas` (`'$IMPORT:'llm'`) เรียก export `qb_ext_chat_*`, `qb_ext_hub_*` (B4, A13) และ `qb_ml_llm_bot_*` (A9, A12) ด้วย `DECLARE LIBRARY`
- สร้าง: `examples/stdlib/ai_hello.bas`, `examples/stdlib/ai_chatbot.bas`, `examples/stdlib/ai_two_bots.bas`, `tests/conformance/cases/stdlib/ai_easy.bas`, `ai_api.bas` + `.out` + `.deviation`
- แก้: `docs/manual/{en,th}/stdlib.md` (ตารางโมดูล + หัวข้อ `## ai` วางไว้**ก่อน** `## llm`), `docs/manual/{en,th}/language.md` เฉพาะประโยคที่ลิสต์ library types (`List`, `Dict`, ... ให้เพิ่ม `AI`), `examples/stdlib/README.md`, `crates/compiler/syntax/src/library_data.rs` (สร้างใหม่ด้วยสคริปต์), `crates/compiler/syntax/tools/gen-library.ps1` ถ้าต้องซ่อน helper ภายในที่ขึ้นต้นด้วย `AIx_`

**Interface ที่สร้าง (BASIC):** ผู้ใช้เขียนแบบ method (คอลัมน์ซ้าย) ซึ่งคอมไพเลอร์แปลงเป็น procedure `AI_<ชื่อ>` (ประกาศใน `ai.bas` ตามคอลัมน์ขวา)
```basic
TYPE AI
    AiKind AS LONG       ' 0 = ยังไม่เลือก, 1 = API, 2 = ในเครื่อง
    AiHandle AS LONG     ' handle ของชั้นล่าง (qb_ext_chat_* หรือ qb_ml_llm_bot_*)
    AiSpec AS STRING     ' สตริงจาก Use ที่ยังไม่ได้โหลด
    AiPending AS STRING  ' การตั้งค่าที่สั่งก่อนโหลด (ชื่อ=ค่า คั่นด้วย CHR$(0)) ส่งต่อทั้งหมดตอนโหลด
END TYPE

' --- เลือกและโหลด ---
bot.Use "anthropic"                   ' SUB AI_Use (b AS AI, spec AS STRING)   ดู "สตริงเดียวบอกว่าคุยกับใคร" ในข้อ 11
bot.UseModel m                        ' SUB AI_UseModel (b AS AI, model AS LONG)   โมเดลที่โหลด/สร้างด้วย llm แล้ว
bot.Load                              ' SUB AI_Load (b AS AI)   โหลด/ดาวน์โหลดตอนนี้เลย (ปกติทำให้เองตอนถามครั้งแรก)
' --- คุย ---
bot.Say "สวัสดี"                       ' SUB AI_Say (b AS AI, text AS STRING)   ถามแล้วพิมพ์คำตอบไหลขึ้นจอ จบแล้วขึ้นบรรทัดใหม่
a$ = bot.Ask("2+2 เท่ากับเท่าไร")       ' FUNCTION AI_Ask$ (b AS AI, text AS STRING)   รอคำตอบทั้งก้อน
bot.Start "เล่านิทาน"                   ' SUB AI_Start (b AS AI, text AS STRING)   stream เอง:
DO WHILE bot.More                      ' FUNCTION AI_More& (b AS AI)   รอจนมีชิ้นใหม่ (-1) หรือจบ (0) ไม่กิน CPU ระหว่างรอ
    PRINT bot.Piece;                   ' FUNCTION AI_Piece$ (b AS AI)
LOOP
PRINT bot.Last                         ' FUNCTION AI_Last$ (b AS AI)   คำตอบล่าสุด
' --- ตั้งค่า (สั่งก่อนหรือหลัง Use ก็ได้) ---
bot.System "ตอบเป็นกลอน"                ' SUB AI_System (b AS AI, text AS STRING)
bot.Temperature 0.2                    ' SUB AI_Temperature (b AS AI, v AS DOUBLE)
bot.MaxTokens 800                      ' SUB AI_MaxTokens (b AS AI, n AS LONG)
bot.Key "..."                          ' SUB AI_Key (b AS AI, k AS STRING)   ปกติไม่ต้องใช้ อ่านจาก env ให้เอง
bot.Server "http://192.168.1.5:11434/v1"   ' SUB AI_Server (b AS AI, url AS STRING)
bot.Timeout 120                        ' SUB AI_Timeout (b AS AI, seconds AS LONG)
bot.Option "top_p", "0.9"              ' SUB AI_Option (b AS AI, name AS STRING, value AS STRING)   ทุกอย่างที่เหลือ (top_k, top_p, device=cpu/gpu, quantize=q8_0, progress=off)
' --- บทสนทนา ---
bot.Add "user", "ตัวอย่างคำถาม"          ' SUB AI_Add (b AS AI, role AS STRING, text AS STRING)   role: user / ai / assistant
bot.Forget                             ' SUB AI_Forget (b AS AI)   ลืมบทสนทนา (System ยังอยู่)
h$ = bot.History                       ' FUNCTION AI_History$ (b AS AI)   JSON ไว้เซฟลงไฟล์
bot.Restore h$                         ' SUB AI_Restore (b AS AI, json AS STRING)
' --- ข้อมูล ---
PRINT bot.Info                         ' FUNCTION AI_Info$ (b AS AI)   "anthropic claude-opus-5-5" หรือ LLM_Info$ ของโมเดลในเครื่อง
PRINT bot.Error                        ' FUNCTION AI_Error$ (b AS AI)   "" = ไม่มี error
PRINT bot.TokensIn; bot.TokensOut      ' FUNCTION AI_TokensIn& / AI_TokensOut& (b AS AI)
bot.Free                               ' SUB AI_Free (b AS AI)   คืนหน่วยความจำ (ไม่จำเป็น จบโปรแกรมก็คืนเอง) ใช้ bot ต่อได้โดย Use ใหม่
' --- ไม่ผูกกับบอต ---
PRINT AI_Models                        ' FUNCTION AI_Models$ ()   ชื่อย่อโมเดลในเครื่อง + ชื่อบริการ API ทั้งหมด หนึ่งบรรทัดต่อชื่อ
p$ = AI_Download("qwen-1.5b")          ' FUNCTION AI_Download$ (ref AS STRING)   ดาวน์โหลดล่วงหน้าพร้อมแสดงความคืบหน้า คืนพาธ
```
- **ทุก method เรียก `AIx_Ready b` ก่อน** (ภายใน ซ่อนจาก completion): ถ้า `AiKind = 0` ให้เลือกบริการตาม "เลือกบริการให้เอง" ในข้อ 11; ถ้ามี `AiSpec` ที่ยังไม่โหลด ให้โหลดเดี๋ยวนี้ (local ที่เป็น `hf:`/ชื่อย่อ: `qb_ext_hub_start` แล้วพิมพ์ความคืบหน้าทุก 10% เป็นบรรทัด `downloading qwen2.5-0.5b-instruct-q4_k_m.gguf: 40% of 491 MB` วนรอด้วย `_LIMIT 20`, เสร็จแล้ว `LLM_Load` → `qb_ml_llm_bot_new`) แล้วส่ง `AiPending` ทั้งหมดต่อให้ชั้นล่าง method ที่ตั้งค่าอย่างเดียว (`System`, `Temperature`, ...) ถ้ายังไม่โหลด ให้ต่อท้าย `AiPending` แทนการโหลด
- `bot.Use` ซ้ำ = ทิ้งของเดิม (`Free`) แล้วเริ่มใหม่ แต่**คง** System และการตั้งค่าไว้ (ย้ายไปบอตใหม่) เพื่อให้สลับโมเดลกลางบทสนทนาได้ง่าย ส่วนประวัติย้ายด้วย `History`/`Restore`
- `bot.Say` = `Start` แล้ววน `More`/`Piece` พิมพ์ทีละชิ้น จบด้วย `PRINT` หนึ่งครั้ง ถ้า error ให้พิมพ์ `[AI error] ` + ข้อความ
- `bot.Option` ส่งต่อไปที่ `set` ของชั้นล่าง ชื่อที่ไม่รู้จักให้ error ที่ลิสต์ชื่อที่ใช้ได้ ส่วน `progress=off` จัดการใน BASIC (ไม่พิมพ์ความคืบหน้าดาวน์โหลด)
- ไม่ใช้ thread หรือ `_LIMIT` วนรอระหว่าง stream: `More` บล็อกใน Rust เอง (B4 ใช้ Condvar, A12 สร้าง token ในเธรดเดียวกัน)

- [x] **ขั้น 0: ตรวจ syntax ก่อนเขียนอะไร** เขียนโปรแกรมทดลองใน `target\ai-c1\probe.bas` ที่มี TYPE ชื่อ `AI` และ SUB `AI_System`, `AI_Say`, FUNCTION `AI_More&` แล้วเรียก `bot.System "x"`, `bot.Say "y"`, `DO WHILE bot.More ... LOOP`, `PRINT bot.Ask("z")`, `DIM team(1 TO 2) AS AI: team(1).Say "a"`, และ `SUB T (b AS AI): b.Say "q": END SUB` คอมไพล์ด้วย `D:\QBNex-Rust\qb.exe` ถ้า `bot.System` ใช้ไม่ได้ เปลี่ยนเป็น `Persona` ทั้งแผนตามข้อ 11 ถ้าอย่างอื่นใช้ไม่ได้ ให้หยุดและรายงานเจ้าของ (อย่าแก้คอมไพเลอร์ใน task นี้)
- [x] **ขั้น 1: เขียน conformance ที่ยังไม่ผ่าน**
  - `ai_api.bas` (เซิร์ฟเวอร์จำลองของ B2 ผ่าน `qb_ext_test_chat_server`): ทั้งสาม API: `bot.Use "openai:test-model"` → `bot.Server url$` → `bot.Key "x"` → `PRINT bot.Ask(...)` สองรอบ (รอบสองต้องได้ `3` จาก `{count}`) → `bot.Say` หนึ่งรอบ → ลูป `Start`/`More`/`Piece` → `bot.TokensIn > 0` → `bot.Forget` แล้วถามอีกรอบได้ `1` → `bot.History`/`Restore` แล้วถามได้ค่าต่อจากเดิม; ตั้ง `bot.Temperature` **ก่อน** `bot.Use` แล้วตรวจว่าค่าไปถึง request (เซิร์ฟเวอร์จำลองตอบ `{temperature}` ได้ เพิ่มตัวแทนนี้ใน B4 ถ้ายังไม่มี)
  - `ai_easy.bas`: `DIM bot AS AI` เปล่าๆ กับ env ที่ไม่มี key เลย (ตั้ง `QBNEX_AI=""` และลบ env key ในสคริปต์ runner ถ้า runner ตั้ง env ไม่ได้ ให้ย้ายกรณีนี้ไปเป็นเทสต์ Rust ที่เรียก `qb.exe`) → `bot.Say "hi"` ต้องพิมพ์ `[AI error] no AI service chosen: ...`; `bot.Use "nope:x"` → `bot.Error` บอกชื่อบริการที่มี; `bot.Option "colour", "red"` → error ที่ลิสต์ชื่อ; `PRINT AI_Models` มี `qwen-0.5b`; ส่วน local: ถ้า A9 ขั้น 5 พบว่า case อ้างไฟล์ fixture ได้ ให้ `bot.Use <tiny_llama_q8_0.gguf>` + `bot.Temperature 0` + `bot.Say` และ `bot.UseModel` กับโมเดลจาก `LLM_Load`
  - เขียน `.out` ด้วยมือ และ `.deviation` (ส่วนขยายของ QBNex ที่ QB64 ไม่มี)
- [x] **ขั้น 2: เขียน `ai.bas`** (คอมเมนต์หัวไฟล์ = ตัวอย่าง 3 บรรทัดจาก "การตัดสินใจออกแบบ" ข้อ 10) แล้วรัน `gen-library.ps1` และตรวจว่า completion ของ `bot.` เสนอ method ครบแต่ไม่เสนอ `AIx_*` หรือ field `Ai*`
- [x] **ขั้น 3: ตัวอย่างและเอกสาร**
  - `ai_hello.bas`: 3 บรรทัดตามข้อ 10
  - `ai_chatbot.bas`: บอตคุยในคอนโซล ถ้าผู้ใช้ส่ง `COMMAND$` มา ใช้เป็นสตริงของ `Use` ไม่งั้นพิมพ์ `AI_Models` ให้เลือก แล้ววน `LINE INPUT "> "; q$` → `bot.Say q$` จนพิมพ์ `exit` ตอนจบเซฟ `bot.History` ลง `chat_history.json` และตอนเริ่มถ้ามีไฟล์นี้ให้ `Restore`
  - `ai_two_bots.bas`: `DIM team(1 TO 2) AS AI` สองบอตที่ System ต่างกันคุยโต้กันเองสามรอบ (โชว์ว่าเป็นค่าธรรมดาของ BASIC)
  - หัวข้อ `## ai` สองภาษา เรียงจาก "เริ่มใน 3 บรรทัด" → "คุยต่อเนื่อง" → "เลือกโมเดล (`Use`)" พร้อมตารางสตริงที่ใช้ได้ → "ใช้โมเดลในเครื่อง (ดาวน์โหลดเอง, ไม่ต้องต่อเน็ตหลังดาวน์โหลด)" → "ตั้งค่า" → "stream เอง" → "เก็บบทสนทนา" → "ถ้าใช้ Python มาก่อน" (ตารางเทียบสั้นๆ: `bot = AI()` ↔ `DIM bot AS AI`, `bot.ask(x)` ↔ `bot.Ask(x)`, `bot.temperature = 0.2` ↔ `bot.Temperature 0.2`, `for p in bot.stream(x)` ↔ `bot.Start x: DO WHILE bot.More: PRINT bot.Piece;: LOOP`) → "เลือกโมเดลในเครื่องขนาดไหนดี" (RAM โดยประมาณของโมเดล 0.5B/1.5B/3B/7B แบบ q4 และ q8) → ลิงก์ไปหัวข้อ `llm` สำหรับคนที่อยากคุมเอง ตัวอย่างที่ต้องใช้เน็ตหรือ key ให้ใส่ `<!-- docs-test: skip needs an API key -->` หรือ `<!-- docs-test: skip needs a model file -->`
  - คู่มือภาษาไทยให้ใช้คำง่าย อธิบายคำว่า "โมเดล", "API key", "token" ครั้งแรกที่ใช้
- [x] **ขั้น 4: ตรวจ** สคริปต์ buildlock `ai-c1`: `scripts\setup_win.cmd` (QBNEX_CI=1), conformance `--filter ai_`, คอมไพล์ `examples\stdlib\ai_hello.bas`, `ai_chatbot.bas` และ `ai_two_bots.bas` ด้วย `D:\QBNex-Rust\qb.exe` ให้ผ่าน
- [x] **ขั้น 5: Commit** `feat(stdlib): ai module, one way to talk to local and online models` — commit รวมตามทาง (ดู "สถานะล่าสุด")

---

# ทาง D — ส่วนขยาย (เดิมคือ "งานต่อยอด" ตอนนี้อยู่ในแผนแล้ว)

ทุก task ในทางนี้ใช้กติกาเดียวกับ A/B/C (TDD, buildlock, fixture เล็กที่สุ่มน้ำหนัก, ห้าม commit โมเดลจริง) ข้อเท็จจริงเรื่องรูปแบบไฟล์และสูตรในแต่ละ task มาจากความรู้ทั่วไปของ llama.cpp/transformers และ**ยังไม่ได้ตรวจกับซอร์สในรอบนี้**: ขั้นแรกของทุก task คืออ่านไฟล์อ้างอิงที่ระบุ แล้วถ้าสิ่งที่เขียนไว้ต่างจากซอร์ส ให้เชื่อซอร์สและแก้ข้อความในแผนนี้ให้ตรง

### Task D1: GGUF ชนิดที่เหลือ

ทำหลัง A7

**ไฟล์:** แก้ `crates/runtime/ml/src/llm/weights.rs`, `llm/gguf.rs`, `tests/llm/make_fixtures.py`; สร้าง `crates/runtime/ml/src/llm/iq_tables.rs`

- ชนิดที่เพิ่ม: `Q4_1`, `Q5_0`, `Q5_1`, `Q8_1` (บล็อก 32), `Q2_K`, `Q3_K`, `Q8_K` (บล็อก 256), `IQ4_NL` (บล็อก 32, ตาราง `kvalues_iq4nl` 16 ค่า), `IQ4_XS`, `IQ3_XXS`, `IQ3_S`, `IQ2_XXS`, `IQ2_XS`, `IQ2_S`, `IQ1_S`, `IQ1_M` (บล็อก 256 ใช้ตาราง grid)
- ขนาดไบต์ต่อบล็อกและลำดับฟิลด์ให้คัดจาก `ggml/src/ggml-common.h` (struct `block_*`) ห้ามเดา ตาราง grid (`iq2xxs_grid`, `iq2xs_grid`, `iq2s_grid`, `iq3xxs_grid`, `iq3s_grid`, `iq1s_grid`, `ksigns_iq2xs`, `kmask_iq2xs`) คัดลอกจาก `ggml-common.h` ลง `iq_tables.rs` พร้อมคอมเมนต์บอกแหล่งและสัญญาอนุญาต MIT ของ ggml (เพิ่มลงไฟล์ third-party notice ของ repo ถ้ามี)
- สูตร dequant คัดจาก `dequantize_row_*` ใน `ggml/src/ggml-quants.c`
- [x] **ขั้น 1:** ขยาย `make_fixtures.py`: สำหรับแต่ละชนิด สร้างไบต์สุ่มของ 2 บล็อก (ตั้ง scale เป็น f16 ที่จำกัดค่าให้ไม่เป็น inf/nan) แล้วให้ `gguf.quants.dequantize` ของ gguf-py คำนวณค่าอ้างอิง (ถ้า gguf-py ไม่รองรับชนิดไหน ให้ข้ามชนิดนั้นในเทสต์ และเขียนเหตุผลใน README ของ fixture) และเพิ่ม `gguf/tiny_llama_q2_k.gguf`, `tiny_llama_iq4_xs.gguf` ที่น้ำหนักทุกก้อนเป็นชนิดนั้น
- [x] **ขั้น 2: เทสต์ที่ยังไม่ผ่าน** `dequant_matches_gguf_py_for_every_type` (ห่าง ≤ 1e-6 สัมพัทธ์), `matvec_matches_dequant_then_f32_for_every_type`, `gguf_q2_k_and_iq4_xs_models_load_and_generate` (logits ตรงกับการ dequant ทั้งก้อนแล้วรันแบบ f32 ห่าง ≤ 1e-4)
- [x] **ขั้น 3–4:** เขียนโค้ด รันจนผ่าน clippy สะอาด แล้วแก้ข้อความ error ของ A2 ให้ลิสต์ชนิดที่รองรับใหม่
- [x] **ขั้น 5: Commit** `feat(ml): every GGUF quantization type` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task D2: น้ำหนัก quantized และ f16 บน GPU

ทำหลัง A10 และ D1

**ไฟล์:** แก้ `crates/runtime/ml/src/llm/decoder_gpu.rs`, `gpu/kernels.rs`, `gpu/shaders.rs`

- เก็บน้ำหนักบน GPU ในรูปเดิม (ไบต์ของบล็อก) ใน storage buffer แบบ `array<u32>` แล้ว dequant ภายใน kernel matvec/matmul ทีละบล็อก ไม่แปลงเป็น f32 ทั้งก้อน
- f16/bf16: เก็บสองค่าต่อ `u32` แล้วคลายด้วย `unpack2x16float` (f16) หรือเลื่อนบิตเป็น f32 (bf16) ซึ่งเป็น WGSL พื้นฐาน ไม่ต้องใช้ฟีเจอร์ `shader-f16` (มีบางเครื่องไม่รองรับ) ถ้าอุปกรณ์มี `shader-f16` ก็ยังใช้ทางเดียวกัน เพื่อให้มีทางเดียว
- kernel ต่อชนิด: เริ่มที่ Q8_0, Q4_0, Q4_K, Q5_K, Q6_K (ชนิดที่ไฟล์ยอดนิยมใช้) ชนิดอื่นของ D1 ให้ทำเท่าที่เวลาเหลือ ชนิดที่ยังไม่มี kernel → `to_device(gpu)` error ว่า `"{type} weights run on the CPU only"` แล้วอยู่ CPU ตามเดิม
- เลือกอุปกรณ์ให้เอง (ข้อ 10) เปลี่ยนเป็น: ขึ้น GPU ถ้ามี GPU และทุก Matrix มี kernel และหน่วยความจำ GPU พอ (อ่านจาก `wgpu::Limits::max_buffer_size`/`max_storage_buffer_binding_size` ถ้าน้ำหนักก้อนไหนใหญ่กว่า limit ให้แบ่ง buffer ตามแถว ถ้าแบ่งไม่ได้ให้อยู่ CPU)
- MoE (A11) ขึ้น GPU ได้ใน task นี้: คำนวณ router บน CPU แล้วเรียก matvec ของ expert ที่ถูกเลือกบน GPU
- [x] **ขั้น 1: เทสต์ที่ยังไม่ผ่าน** (ใช้ `gpu_or_skip()`): `quantized_matvec_on_the_gpu_matches_the_cpu` ทุกชนิดที่มี kernel (ห่าง ≤ 1e-4), `quantized_decoder_on_the_gpu_matches_the_cpu` (tiny_llama q8_0, q4_k), `mixtral_on_the_gpu_matches_the_cpu`, แล้วเปลี่ยนเทสต์ `quantized_decoder_stays_on_the_cpu` ของ A10 ให้ใช้ชนิดที่ยังไม่มี kernel
- [x] **ขั้น 2–4:** เขียน kernel รันจนผ่านทั้งแบบมีและไม่มีฟีเจอร์ `gpu` clippy ทั้งสองแบบสะอาด แล้ววัดความเร็ว token/วินาทีของ tiny model เทียบ CPU ใส่ใน commit message
- [x] **ขั้น 5: Commit** `feat(ml): quantized and f16 weights on the GPU` ทำจริง: kernel เดียว (`qmatvec`) คลายค่าทีละตัวตามชนิด ใช้ทั้ง projection, embedding และชั้น output; ไม่มี fixture q4_k ของทั้งโมเดล จึงทดสอบ Q4_K/Q5_K/Q6_K ระดับ matvec และทดสอบทั้งโมเดลด้วย q8_0, q4_0, f16; ไม่ได้แบ่ง buffer ตามแถวเมื่อน้ำหนักก้อนเดียวใหญ่เกิน limit (ก้อนนั้นทำให้ `to_device` error แล้วอยู่ CPU); บนโมเดลจิ๋ว GPU ช้ากว่า CPU (เวลาเรียก kernel ครอบงำ) ยังไม่ได้วัดกับโมเดลจริง

### Task D3: rope แบบ YaRN, LongRoPE, linear และ dynamic

ทำหลัง A4

**ไฟล์:** แก้ `crates/runtime/ml/src/llm/arch.rs`, `llm/decoder.rs`, `decoder_gpu.rs` (ตาราง cos/sin เป็นข้อมูลเข้า kernel อยู่แล้ว จึงแก้แค่ตอนสร้างตาราง)

- อ่าน `rope_scaling.type`/`rope_type` จาก `config.json` และ `{arch}.rope.scaling.*` จาก GGUF
- `linear`: หาร position ด้วย `factor`
- `dynamic` (NTK): ถ้าความยาวเกิน `max_position_embeddings` (transformers ไม่ใช้ `original_max_position_embeddings` กับแบบนี้) ปรับ base ตามสูตรใน `_compute_dynamic_ntk_parameters` แล้วสร้างตารางใหม่ (ทำครั้งเดียวต่อความยาวที่เกิน ไม่ใช่ทุก token) — transformers คำนวณใหม่ทุก forward ตามความยาวขณะนั้น ส่วนเราสร้างตารางครั้งเดียวตอนสร้าง cache ตามความจุของ cache จึงตรงกับ transformers แบบป้อนครั้งเดียวทั้งลำดับ
- `yarn`: ความถี่ต่อมิติผสมระหว่างแบบเดิมกับแบบหาร `factor` ตาม ramp ระหว่าง `beta_fast` (32) กับ `beta_slow` (1) และคูณ cos/sin ด้วย `mscale` ตาม `_compute_yarn_parameters` (รวม `mscale`/`mscale_all_dim` ที่ DeepSeek ใช้)
- `longrope` (Phi-3/3.5 แบบ 128k): `short_factor`/`long_factor` ต่อมิติ เลือกชุดตามความยาวที่ใช้อยู่เทียบ `original_max_position_embeddings` (ตำแหน่งใหม่ใช้ชุดของความยาวที่ถึง key ที่ cache ไว้แล้วคงเดิม เหมือน transformers) และคูณ cos/sin (ไม่ใช่ attention score) ด้วยตัวปรับตาม `_compute_longrope_parameters`; ไม่มี `factor` ให้ใช้ `max_position_embeddings / original_max_position_embeddings` (yarn ก็เช่นกัน)
- GGUF: llama.cpp รองรับแค่ `none`/`linear`/`yarn`/`longrope` (longrope ใช้ tensor `rope_factors_long/short`) ส่วน dynamic ไม่มี key ใน GGUF; ทำ linear และ yarn (`.factor`, `.original_context_length`, `.yarn_attn_factor`, `.yarn_beta_fast/slow`, `.yarn_truncate`)
- อ้างอิง: `src/transformers/modeling_rope_utils.py` (สูตรทั้งหมด) และ `llama.cpp/src/llama-model.cpp` (ชื่อ key ใน GGUF)
- [x] **ขั้น 1:** fixture สี่ชุดใน `make_fixtures.py`: tiny_llama กับ rope_scaling แต่ละแบบ (ให้ context เดิมสั้น 16 แล้วทดสอบที่ความยาว 40 เพื่อให้เข้าโหมดยืด) ค่าอ้างอิงจาก transformers
- [x] **ขั้น 2: เทสต์ที่ยังไม่ผ่าน** `rope_scaling_matches_transformers` (ทั้งสี่แบบ, ป้อนครั้งเดียวและทีละ token, ห่าง ≤ 1e-4) และลบ error "ไม่รองรับ" ของแบบเหล่านี้ออกจาก A1
- [x] **ขั้น 3–4:** เขียนโค้ด รันจนผ่าน และ GPU ต้องตรงกับ CPU ด้วย
- [x] **ขั้น 5: Commit** `feat(ml): YaRN, LongRoPE, linear and dynamic rope scaling` — commit รวมตามทาง (ดู "สถานะล่าสุด")

### Task D4: Gemma 2 และ Gemma 3 (ข้อความ)

ทำหลัง A4 และ D3

**ไฟล์:** แก้ `llm/arch.rs`, `llm/decoder.rs`, `decoder_gpu.rs`, `gguf.rs`

- Gemma 2 (`gemma2`): logit soft-capping ที่ attention (`attn_logit_softcapping`) และที่ผลลัพธ์ (`final_logit_softcapping`) = `cap * tanh(x / cap)`; norm แบบ sandwich (`pre_feedforward_layernorm`, `post_feedforward_layernorm`, `post_attention_layernorm` นอกเหนือจาก input norm) ทุกตัวคูณ `(1 + w)`; สลับชั้น sliding window กับ global; scale ของ attention ใช้ `query_pre_attn_scalar`
- Gemma 3 (`gemma3_text`, GGUF `gemma3`): ไม่มี soft-capping แต่มี `q_norm`/`k_norm` แบบ Qwen3; ชั้น local:global ตาม `sliding_window_pattern` (หรือ `layer_types`) โดยชั้น local ใช้ `rope_local_base_freq` และชั้น global ใช้ `rope_theta` กับ `rope_scaling` (D3); โหลดได้เฉพาะส่วนข้อความ ถ้าโฟลเดอร์/GGUF มี vision tower ให้ข้ามน้ำหนักชุดนั้นโดยไม่ error และ `LLM_Info$` บอก `text only`
- Chat template ของ Gemma ใช้ minijinja ได้ตามเดิม (ตรวจด้วย fixture template)
- อ้างอิง: `models/gemma2/modeling_gemma2.py`, `models/gemma3/modeling_gemma3.py` ใน transformers
- [x] **ขั้น 1:** fixture tiny_gemma2 และ tiny_gemma3 (HF + GGUF f32) ขนาดตาม A4 แต่ 4 ชั้นเพื่อให้มีทั้งชั้น local และ global
- [x] **ขั้น 2: เทสต์ที่ยังไม่ผ่าน** `gemma2_matches_transformers`, `gemma3_matches_transformers` (ห่าง ≤ 1e-4 ทั้งป้อนครั้งเดียวและทีละ token ที่ความยาวเกิน sliding window), `gemma3_with_vision_weights_loads_text_only`
- [x] **ขั้น 3–4:** เขียนโค้ด รันจนผ่าน, GPU ตรงกับ CPU, ลบ Gemma 2/3 ออกจากรายการไม่รองรับในข้อ 1 และเพิ่มลงตาราง
- [x] **ขั้น 5: Commit** `feat(ml): Gemma 2 and Gemma 3 text models` (รวมกับ D5 ใน commit เดียว เพราะแก้ไฟล์เดียวกัน) ทำจริง: fixture ของ Gemma 2 มี 4 ชั้น Gemma 3 มี 6 ชั้น (ให้มีชั้น global ตาม pattern 6) ชื่อ arch ของ Gemma 3 เป็น `gemma3` ทั้งจาก HF และ GGUF

### Task D5: DeepSeek V2/V3 (MLA + MoE แบบมี shared experts)

ทำหลัง A11 และ D3

**ไฟล์:** แก้ `llm/arch.rs`, `llm/decoder.rs`, `gguf.rs`; สร้าง `llm/mla.rs`

- Multi-head Latent Attention: q ผ่าน `q_a_proj` → norm → `q_b_proj` (หรือ `q_proj` ตรงเมื่อ `q_lora_rank` ว่าง แบบ V2-Lite), kv ผ่าน `kv_a_proj_with_mqa` ได้ latent ขนาด `kv_lora_rank` + ส่วน rope ขนาด `qk_rope_head_dim` → norm → `kv_b_proj` ได้ k ส่วน nope (`qk_nope_head_dim`) กับ v (`v_head_dim`); rope ใช้กับส่วน rope เท่านั้น (แบบ interleaved ต้องตรวจกับซอร์ส) และ scale ของ attention รวม `mscale` ของ YaRN (D3)
- KV cache เก็บ latent + ส่วน rope (ไม่ใช่ k/v เต็ม) เพื่อประหยัดหน่วยความจำ แล้วขยายด้วย `kv_b_proj` ตอนคำนวณ (ทำแบบตรงไปตรงมาก่อน การ absorb น้ำหนักเป็นงานเพิ่มประสิทธิภาพที่ไม่อยู่ใน task นี้)
- MoE: `first_k_dense_replace` ชั้นแรกเป็น MLP ธรรมดา, ที่เหลือมี `n_shared_experts` (รวมผลทุก token) + routed experts top-k; V2 ใช้ softmax + group-limited greedy (`n_group`, `topk_group`), V3 ใช้ sigmoid + `e_score_correction_bias` + normalize top-k และคูณ `routed_scaling_factor`
- อ้างอิง: `models/deepseek_v2/modeling_deepseek_v2.py`, `models/deepseek_v3/modeling_deepseek_v3.py` ใน transformers และ arch `deepseek2` ใน llama.cpp (GGUF เก็บ `kv_b_proj` แยกเป็น `attn_k_b`/`attn_v_b` ในไฟล์รุ่นใหม่ ต้องรองรับทั้งสองแบบ)
- MLA บน GPU ไม่อยู่ใน task นี้ (error `"MLA models run on the CPU only"`)
- [x] **ขั้น 1:** fixture tiny_deepseek_v2 (ไม่มี q_lora) และ tiny_deepseek_v3 (มี q_lora, sigmoid router) HF + GGUF
- [x] **ขั้น 2: เทสต์ที่ยังไม่ผ่าน** `deepseek_v2_matches_transformers`, `deepseek_v3_matches_transformers` (ห่าง ≤ 1e-4), `mla_cache_holds_the_latent_only` (ขนาด cache ต่อ token = `kv_lora_rank + qk_rope_head_dim`)
- [x] **ขั้น 3–4:** เขียนโค้ด รันจนผ่าน, ลบ DeepSeek ออกจากรายการไม่รองรับ
- [x] **ขั้น 5: Commit** `feat(ml): DeepSeek V2 and V3 models` (รวมกับ D4) ทำจริง: attention ใช้แบบ absorb (คูณ query เข้าพื้นที่ latent) แทนการขยาย k/v ทุกตำแหน่ง เพราะเขียนได้สั้นกว่าและ cache เก็บแค่ latent อยู่แล้ว ผลตรงกับ transformers ≤ 1e-4; fixture มี 8 experts 4 กลุ่ม เลือก 2 กลุ่ม; transformers 5.8 มีบั๊กใน `group_limited_greedy` ของ V2 (อ่าน `num_experts` ที่ไม่เคยตั้ง) fixture จึงตั้งค่านี้เอง; ข้อจำกัดที่เหลือ: GGUF ของ V3 ที่ใช้ YaRN พร้อม `yarn_log_multiplier` ยังถูกปฏิเสธ (ความหมายต่างกันตามรุ่นของ converter) และ mscale ของ YaRN ทาง HF ยังไม่ได้ทดสอบกับโมเดลจริง

### Task D6: เรียกเครื่องมือ (tool use) ใน TYPE `AI`

ทำหลัง C1

**ไฟล์:** แก้ `crates/runtime/ext/src/chat.rs`, `ffi.rs`, `crates/runtime/ml/src/llm/bot.rs`, `llm/template.rs`, `ffi/llm.rs`, `compiler/stdlib/ai.bas`, เอกสาร `## ai`; สร้าง `examples/stdlib/ai_tools.bas`, conformance `ai_tools.bas`

ภาษายังไม่มี function pointer จึงใช้ลูปแบบ BASIC แทน callback (แบบเดียวกับ "manual loop" ของ SDK ฝั่ง Python):
```basic
bot.Tool "weather", "อากาศตอนนี้ของเมืองที่ระบุ", "city"      ' SUB AI_Tool (b AS AI, name$, description$, OPTIONAL params$ = "")  params = ชื่อพารามิเตอร์ชนิดสตริงคั่นด้วยจุลภาค หรือ JSON schema เต็ม (ขึ้นต้นด้วย "{")
a$ = bot.Ask("ที่เชียงใหม่ฝนตกไหม")
DO WHILE bot.ToolCalled                                     ' FUNCTION AI_ToolCalled& (b AS AI)  -1 เมื่อโมเดลขอเรียกเครื่องมือแทนการตอบ
    SELECT CASE bot.ToolName                                ' FUNCTION AI_ToolName$ (b AS AI)
        CASE "weather": bot.ToolResult "ฝนตกเล็กน้อย 24 องศา (" + bot.ToolArg("city") + ")"   ' AI_ToolArg$ (b, name$), SUB AI_ToolResult (b, text$)
    END SELECT
    a$ = bot.Continue                                       ' FUNCTION AI_Continue$ (b AS AI)  ส่งผลกลับแล้วรับคำตอบ/คำขอถัดไป
LOOP
PRINT a$
```
- โมเดลขอหลายเครื่องมือพร้อมกัน: `ToolName`/`ToolArg` ชี้ที่คำขอแรกที่ยังไม่มีผล, `ToolResult` ตอบคำขอนั้นแล้วเลื่อนไปคำขอถัดไป `Continue` ส่งเมื่อตอบครบ (ถ้ายังไม่ครบ → error ที่บอกชื่อที่ค้าง) `bot.ToolArgs` คืน JSON ของอาร์กิวเมนต์ทั้งหมด
- `bot.Say` เมื่อโมเดลขอเรียกเครื่องมือ: พิมพ์ `[AI wants tool weather]` แล้วจบ (ผู้ใช้ต้องใช้ลูปข้างบน)
- API: Anthropic `tools` + บล็อก `tool_use`/`tool_result`, OpenAI `tools` (`type: function`) + `tool_calls`/role `tool`, Gemini `functionDeclarations` + `functionCall`/`functionResponse` (ตรวจรูปแบบกับเอกสารทางการของแต่ละเจ้าก่อนเขียน และเพิ่มลงหัวข้อแหล่งอ้างอิง) ระหว่าง stream ให้ประกอบ JSON อาร์กิวเมนต์จาก delta ให้ครบก่อนตั้ง `ToolCalled`
- ในเครื่อง: ส่ง `tools` เข้าเทมเพลต (ตัวแปร `tools` ของ `apply_chat_template`) แล้วแยกคำตอบสองรูปแบบ: `<tool_call>{json}</tool_call>` (Qwen2.5/Qwen3 แบบ Hermes) และ JSON ล้วน `{"name": ..., "parameters": ...}` (Llama 3.1+) ผลเครื่องมือส่งกลับเป็น role `tool` (หรือ `ipython` ถ้าเทมเพลตใช้) โมเดลที่เทมเพลตไม่อ้าง `tools` เลย → `bot.Tool` ตั้ง error `"this model was not trained to call tools"` ตอนโหลด
- [x] **ขั้น 1: เทสต์ที่ยังไม่ผ่าน:** Rust `tool_requests_and_results_round_trip` ทั้งสาม API (request ที่ส่งต้องมีรูปแบบถูก, reply แยกได้ชื่อ+อาร์กิวเมนต์, ส่งผลกลับแล้วได้ข้อความ) กับเซิร์ฟเวอร์จำลอง (ขยายให้ตอบคำขอเครื่องมือได้), `streamed_tool_arguments_are_joined`, `local_tool_calls_are_parsed` (สตริงตัวอย่างของทั้งสองรูปแบบ + template fixture ของ qwen25 ที่มี tools); conformance `ai_tools.bas` ตามโค้ดข้างบนกับเซิร์ฟเวอร์จำลอง
- [x] **ขั้น 2–4:** เขียนโค้ด, `gen-library.ps1`, เอกสาร (หัวข้อย่อย "ให้ AI เรียกโปรแกรมของเรา") และ `ai_tools.bas` (เครื่องคิดเลข + เวลาปัจจุบัน)
- [x] **ขั้น 5: Commit** `feat(ai): tool calls for API and local models`

### Task D7: ส่งรูปภาพให้ AI (vision ผ่าน API)

ทำหลัง C1

**ไฟล์:** แก้ `chat.rs`, `ffi.rs`, `ai.bas`, เอกสาร; conformance `ai_image.bas`

```basic
bot.Image "cat.jpg"                    ' SUB AI_Image (b AS AI, path$)  แนบกับข้อความถัดไป เรียกหลายครั้งได้ รับ .png .jpg .jpeg .gif .webp หรือ URL http(s)
bot.Say "ในรูปมีอะไร"
```
- อ่านไฟล์แล้วเข้ารหัส base64 (ใช้ตัวเข้ารหัสที่ qb-ext มีอยู่ ถ้าไม่มีให้เขียนเองในโมดูลนั้น ห้ามเพิ่ม crate ที่มีโค้ด C) ชนิดสื่อดูจากไบต์หัวไฟล์ ไม่ดูนามสกุลอย่างเดียว
- Anthropic: บล็อก `image` (`source.type` `base64` หรือ `url`), OpenAI: `content` เป็นอาร์เรย์ที่มี `image_url` (data URL), Gemini: `inline_data` (`mime_type`, `data`) — ตรวจกับเอกสารทางการก่อนเขียน รวมถึงขนาดไฟล์สูงสุด ถ้าเกินให้ error บอกขนาดที่รับได้ก่อนส่ง
- `History` เก็บรูปเป็นพาธ ไม่ใส่ base64 ลง JSON (ไฟล์ประวัติจะได้ไม่ใหญ่)
- บอตในเครื่อง: `bot.Image` แนบภาพให้ Gemma 3 ที่เห็นภาพ (โฟลเดอร์ หรือ GGUF + `mmproj=`) โมเดลอื่นได้ error `"this model cannot see pictures: use one that can, such as Gemma 3 (4B or larger), or an API service"`
- [x] **ขั้น 1: เทสต์ที่ยังไม่ผ่าน:** Rust `image_parts_per_api` (body ที่ประกอบตรงตามรูปแบบ, ตรวจชนิดสื่อจากไบต์), `too_large_image_is_refused`; conformance กับเซิร์ฟเวอร์จำลองที่ตอบชนิดสื่อและจำนวนรูปที่ได้รับ
- [x] **ขั้น 2–4:** เขียนโค้ด, เอกสาร, ตัวอย่างใน `## ai` (เอกสาร `bot.Image` ในตารางคำสั่งของ `## ai` ทั้ง en/th)
- [x] **ขั้น 5: Commit** `feat(ai): send images to API models` — โค้ดอยู่ใน `dbde5cb8` ส่วนเอกสารอยู่ใน commit แยก

### Task D8: สอนโมเดลในเครื่องเพิ่มด้วย LoRA

ทำหลัง A9, A12 และ D1 (ใช้ dequant ทุกชนิด)

**ไฟล์:** สร้าง `crates/runtime/ml/src/llm/lora.rs`, `llm/decoder_train.rs`; แก้ `nn.rs` (op ใหม่ถ้าขาด), `ffi/llm.rs`, `ai.bas`, `llm.bas`, เอกสาร; fixture ใหม่

- **แนวทาง (แบบ QLoRA):** น้ำหนักฐานแช่แข็ง ไม่ต้องมี gradient จึงคงรูป quantized ไว้ได้ เพิ่ม adapter `A` (r × in) และ `B` (out × r) ที่ q_proj, k_proj, v_proj, o_proj (ค่าเริ่มต้น; ตั้ง `targets` ได้) ผล = `W·x + (alpha/r)·B·(A·x)`, `B` เริ่มที่ศูนย์, `A` สุ่มแบบ Kaiming
- **forward สำหรับเทรน** สร้างบน `Graph` ของ `nn` (มี autograd อยู่แล้วสำหรับ GPT-2) ใน `decoder_train.rs` op ที่ต้องมี: matmul กับน้ำหนักฐานแบบค่าคงที่ (op `frozen_matvec` ที่ forward dequant ทีละบล็อก และ backward คืน gradient ของ x เท่านั้น = `Wᵀ·dy` ด้วย dequant ทีละบล็อกเช่นกัน), RMSNorm, rope, SwiGLU, causal attention แบบ GQA, cross-entropy ที่คิด loss เฉพาะ token ของคำตอบ (mask ส่วน prompt) ตรวจใน `nn.rs` ว่ามี op ไหนอยู่แล้ว ที่ขาดให้เพิ่มพร้อม backward และเทสต์ gradient check ด้วยผลต่างจำกัด
- ขอบเขต: ตระกูลใน A4 ที่ไม่ใช่ MoE/MLA, CPU (GPU เทรนไม่อยู่ใน task นี้), optimizer AdamW ที่มีอยู่ใน `nn`
- **รูปแบบไฟล์ adapter เข้ากับ PEFT:** `adapter_model.safetensors` (ชื่อ tensor `base_model.model.model.layers.{i}.self_attn.{q,k,v,o}_proj.lora_{A,B}.weight`) + `adapter_config.json` (`r`, `lora_alpha`, `target_modules`, `base_model_name_or_path`) ตรวจชื่อกับเอกสาร PEFT ก่อนเขียน เพื่อให้ไฟล์ที่ได้ใช้กับเครื่องมืออื่นได้และโหลด adapter ที่คนอื่นเทรนได้
- BASIC (รูปแบบเดียวกับ TYPE `AI`):
  ```basic
  bot.Use "qwen-0.5b"
  bot.Example "ร้านเปิดกี่โมง", "เปิด 9 โมงถึง 2 ทุ่มทุกวันค่ะ"   ' SUB AI_Example (b, question$, answer$)  เก็บตัวอย่าง (ใช้ System ปัจจุบันด้วย)
  bot.ExamplesFrom "faq.jsonl"                                  ' SUB AI_ExamplesFrom (b, path$)  บรรทัดละ {"q": "...", "a": "..."} หรือ {"messages": [...]}
  bot.Train 3                                                   ' SUB AI_Train (b, OPTIONAL epochs& = 3)  พิมพ์ loss ทุก epoch; Option "lora_rank" (8), "lora_alpha" (16), "learning_rate" (2e-4), "batch" (4)
  bot.SaveSkill "shop_skill"                                    ' SUB AI_SaveSkill (b, folder$)  เขียนไฟล์ adapter
  ' ครั้งหน้า: bot.Use "qwen-0.5b+shop_skill"  (ต่อ "+โฟลเดอร์ adapter" ท้ายสตริงของ Use)
  ```
  ชั้นล่าง: `LLM_Load(path, "lora=folder")`, `qb_ml_llm_bot_train`, `qb_ml_llm_bot_save_lora`; บอตแบบ API → `bot.Train` error `"only models on this computer can be trained"`
- คำเตือนหน่วยความจำแบบเดียวกับ A9 แต่คิด activation ของการเทรนด้วย และเตือนว่าโมเดลเกิน 1.5B บน CPU จะช้ามาก (พิมพ์เวลาโดยประมาณต่อ epoch หลังทำ 1 step แรก)
- [x] **ขั้น 1: เทสต์ที่ยังไม่ผ่าน:** `new_ops_pass_gradient_check` (ทุก op ใหม่), `training_forward_matches_inference` (tiny_llama ที่ adapter เป็นศูนย์: logits ของ forward แบบเทรน = ของ A4 ห่าง ≤ 1e-4), `lora_learns_a_tiny_dataset` (tiny_llama สุ่ม, ตัวอย่าง 4 คู่, 50 step → loss ลดลงอย่างน้อยครึ่ง และ greedy ตอบตรงตัวอย่างอย่างน้อย 3 ใน 4), `lora_matches_peft` (fixture: adapter สุ่มที่สร้างด้วย PEFT ใน `make_fixtures.py` → logits ตรงกับ transformers+PEFT ห่าง ≤ 1e-4), `saved_adapter_round_trips`, `quantized_base_trains` (tiny_llama q8_0)
- [x] **ขั้น 2–4:** เขียนโค้ด รันจนผ่าน, เอกสารหัวข้อย่อย "สอนเรื่องใหม่ให้โมเดลในเครื่อง" + ตัวอย่าง `examples/stdlib/ai_teach.bas`
- [x] **ขั้น 5: Commit** `feat(ai): teach local models with LoRA adapters`
- ที่ทำต่างจากแผน: forward/backward เขียนตรงใน `decoder_train.rs` (f32 บน CPU, AdamW ในตัว) แทนการสร้างบน `Graph` ของ `nn` เพราะ `Graph` เก็บค่าเป็น tensor f32 ทั้งก้อน ใช้น้ำหนัก quantized แบบแช่แข็งไม่ได้; ทุก op มี gradient check ด้วยผลต่างจำกัดใน `new_ops_pass_gradient_check` (llama, mistral, qwen2, qwen3, gemma) แทน `lora_matches_peft` มี `lora_matches_transformers` (fixture ส่วน `lora` ใน `make_fixtures.py`: adapter ในรูปไฟล์ของ PEFT รวม `rank_pattern`/`alpha_pattern` บวกเข้า projection ของ transformers ด้วย hook ไม่ต้องลง peft) เทียบ logits และ gradient ของทุก A/B บน llama, gemma2, phi3, mixtral; เทรนได้ทุกตระกูลยกเว้น DeepSeek (latent attention); Mixtral ใส่ adapter ที่ attention และ backward ผ่าน expert กับ softmax ของ router; Phi-3 บันทึกเป็น `qkv_proj`/`gate_up_proj`; step แรกเตือนหน่วยความจำและโมเดลเกิน 1.5B

### Task D9: เปิดโมเดลในเครื่องเป็นเซิร์ฟเวอร์แบบ OpenAI

ทำหลัง C1 (และ D6 ถ้าอยากให้รองรับเครื่องมือ)

งานเดิม "ให้ `chat` ใช้โมเดลในเครื่องเป็น service" ทำเสร็จแล้วใน C1 (`bot.Use "qwen-0.5b"` ใช้คำสั่งชุดเดียวกับ API) task นี้ทำทิศกลับ: ให้โปรแกรมอื่น (หรือ QBNex เครื่องอื่นด้วย `bot.Use "llamacpp"` + `bot.Server`) ใช้โมเดลที่ QBNex โหลดไว้

**ไฟล์:** สร้าง `crates/runtime/ext/src/serve.rs` หรือใน qb-ml ถ้าต้องเข้าถึง `Graph` (ตัดสินใจตามข้อจำกัด thread_local: ถ้า `Graph` ต้องอยู่เธรดเดียว ให้เซิร์ฟเวอร์รับ request ในเธรดแยกแล้วส่งงานเข้าคิวที่เธรดโปรแกรมดึงไปทำใน `bot.Serve`), แก้ `ai.bas`, เอกสาร

```basic
bot.Use "qwen-0.5b"
bot.Serve 9931          ' SUB AI_Serve (b AS AI, OPTIONAL port& = 9931)  รับ POST /v1/chat/completions และ GET /v1/models จนกด Ctrl+C หรือ ESC; พิมพ์ทุก request หนึ่งบรรทัด
```
- ฟังแค่ `127.0.0.1` เป็นค่าเริ่มต้น เปิดให้เครื่องอื่นต้องตั้ง `bot.Option "listen", "0.0.0.0"` และพิมพ์คำเตือนว่าใครในเครือข่ายก็ใช้ได้ ตั้ง `bot.Option "api_key", "..."` เพื่อบังคับ header `Authorization`
- รองรับ `stream: true` (SSE แบบ OpenAI) และ `max_completion_tokens`/`max_tokens`, `temperature`, `top_p`
- [x] **ขั้น 1: เทสต์ที่ยังไม่ผ่าน:** `served_model_answers_openai_requests` (เปิดเซิร์ฟเวอร์ด้วย tiny_llama แล้วใช้ `Chat` ของ B1–B3 preset `llamacpp` + base_url ชี้มา ทั้งแบบปกติและ stream ได้ข้อความเดียวกับ `LocalBot::ask` ที่ temperature 0), `serve_refuses_without_the_key_when_set`
- [x] **ขั้น 2–4:** เขียนโค้ด, `cargo check --target wasm32-unknown-unknown` (ใน wasm → error), เอกสาร
- [x] **ขั้น 5: Commit** `feat(ai): serve a local model with an OpenAI-compatible API` (conformance `ai_serve.bas` ตรวจเฉพาะการปฏิเสธก่อนเปิดพอร์ต เพราะ `bot.Serve` รอกด ESC ส่วนการตอบ request ตรวจในเทสต์ Rust)

---

### Task Z: ตรวจทั้งชุดครั้งเดียวก่อนส่ง

- [x] **ขั้น 1:** รันสคริปต์ตรวจเต็ม `target\audit\full.ps1` ผ่าน buildlock (ถ้าไม่มีไฟล์นี้ ให้เขียนสคริปต์ที่มี: `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check --workspace --target wasm32-unknown-unknown` เฉพาะ crate ที่รองรับ wasm, `cargo check -p qb-ml -p qb-ext --target x86_64-unknown-linux-gnu` ถ้ามี target นี้ติดตั้งอยู่ (ถ้าไม่มี ให้บอกว่าข้าม), `scripts\setup_win.cmd`, `cargo test --workspace`, `cargo run -p qbnex-conformance -- --qb D:\QBNex-Rust\qb.exe`)
  ต้องผ่านทั้งหมด หรือรายงานรายการที่ไม่ผ่านพร้อม output
  ทำจริง (2026-12-08, `target\auditz\full.ps1`): clippy ทั้ง workspace, `cargo check -p qb-ml -p qb-ext` บน wasm32 และ x86_64-unknown-linux-gnu, setup, `cargo test --workspace`, selfhost fixpoint, conformance 253/253 และ smoke ทุกตัวผ่าน; clippy ของ qb-web บน wasm ฟ้อง `drop(f)` ที่ `hub.rs` (บน wasm `File` ไม่มี `Drop`) แก้เป็นบล็อกที่ปิดไฟล์ก่อน rename แล้วรันซ้ำผ่าน
- [x] **ขั้น 1.5: ลองแบบผู้ใช้จริง** (ต้องใช้เน็ตและ key ถ้าไม่มี key ให้ข้ามส่วน API แล้วบอกเจ้าของ) คอมไพล์และรัน `examples\stdlib\ai_hello.bas` กับ `ai_chatbot.bas` แบบ local ด้วยโมเดลเล็ก `hf:` จริงหนึ่งตัว ตรวจว่า: ดาวน์โหลดครั้งแรกแล้วครั้งที่สองไม่ดาวน์โหลดซ้ำ, ภาษาไทยไม่แตก, คำตอบไหลขึ้นจอทีละคำ, พิมพ์ `exit` แล้วจบ รายงานเวลาโหลดและความเร็ว (token/วินาที) ให้เจ้าของ
  ทำจริง (2026-12-08, CPU, ไม่มี API key จึงข้ามส่วน API): `qwen-0.5b` (qwen2.5-0.5b-instruct-q4_k_m.gguf 468 MB) ดาวน์โหลดครั้งแรกพร้อมความคืบหน้าทุก 10% ใช้ 886 วินาที (เวลาเกือบทั้งหมดคือดาวน์โหลด) ครั้งที่สองไม่ดาวน์โหลดซ้ำ จบใน 3 วินาที; คำตอบไหลทีละ token (ตัวแรกหลัง 1.05 วินาที, 21.3 token/วินาที); ภาษาไทยไม่แตก; `ai_chatbot.bas` พิมพ์ `bye` แล้วจบและบันทึก `chat.json` ครบ 5 ข้อความ; พบและแก้ `bot.Info` ที่คืน `"` เมื่อเลือกบริการผ่าน `QBNEX_AI` แต่ยังไม่ได้ถาม (ตอนนี้คืนชื่อบริการที่จะใช้); ข้อสังเกต: โมเดล 0.5B ที่ temperature 0 วนซ้ำคำจนครบ 512 token และจำชื่อในบทสนทนาไม่ได้ ซึ่งเป็นขีดความสามารถของโมเดลเล็ก ไม่ใช่บั๊ก
  ลองต่อกับโมเดลเดียวกัน (2026-12-08) เจอและแก้สามเรื่อง: ไฟล์ q4_k_m ของ Qwen 2.5 0.5B มีน้ำหนัก q5_0 (llama.cpp ใช้กับแถวที่กว้าง 896 ไม่ลงตัวกับ 256) ทั้งโมเดลจึงขึ้น GPU ไม่ได้ → เพิ่มการคลายค่า q4_1, q5_0, q5_1 ใน kernel; โมเดลลอกปีกกาซ้อน `{{"name": ...}}}` จาก template ของ Qwen 2.5 เอง ทำให้การเรียกเครื่องมือไม่ถูกอ่าน → ตัวอ่านลอกปีกกาออกหนึ่งคู่; `bot.Use "llamacpp"` บังคับชื่อโมเดล ทั้งที่ `bot.Serve` และ llama.cpp ตอบด้วยโมเดลเดียวที่ถืออยู่ → ตั้งชื่อเริ่มต้น `local` หลังแก้: GPU ตอบตรงกับ CPU ทุกตัวอักษร, เรียก multiply ได้ 7006652, Serve ตอบทั้ง REST และ client ของ QBNex (ปกติและ stream), สอนสามตัวอย่างภาษาไทย 12 epoch บน GPU ใน 107 วินาที (loss 1.65 → 0.004) ตอบถูก บันทึกแล้วโหลดกลับมาตอบถูก
- [x] **ขั้น 2:** อ่านหัวข้อ `## ai` และ `## llm` ในเอกสารสองภาษาเทียบกับชื่อฟังก์ชันจริงใน `ai.bas`/`llm.bas` ต้องไม่มีชื่อเก่า (`LLM_LoadGPT2`) หลงเหลือ: ใช้ Grep ค้น `LLM_LoadGPT2` ทั้ง repo แล้วต้องไม่พบ
  ทำจริง: พบ `LLM_LoadGPT2` แค่ในแผนนี้; ทุก `LLM_*` และทุกเมธอดของ `AI` มีในเอกสารทั้งสองภาษา (`AI_Models$` กับ `AI_Download$` อยู่ในรูปฟังก์ชัน)
- [ ] **ขั้น 3:** สรุปให้เจ้าของ: commit ที่เพิ่ม, เทสต์ที่ผ่าน/ข้าม, รายการ "งานต่อยอด" ด้านล่างที่ยังไม่ได้ทำ

---

## แหล่งอ้างอิง (ตรวจเมื่อ 2026-12-07)

ถ้าลงมือทำหลังจากนี้นานแล้ว ให้เปิดหน้าเหล่านี้ดูใหม่ก่อนเขียน task ที่เกี่ยวข้อง เพราะ API และพอร์ตเริ่มต้นเปลี่ยนได้

- Anthropic Messages API (header `anthropic-version: 2026-10-21`, ไม่รับ temperature/top_p/top_k, เหตุการณ์ SSE): ข้อมูลอ้างอิงของ skill `claude-api` (`curl/examples.md`)
- OpenAI Chat Completions: https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create, https://developers.openai.com/api/reference/resources/chat/subresources/completions/streaming-events, https://developers.openai.com/api/docs/guides/error-codes
- Gemini: https://aistudio.google.com/api-reference/generate-content/generate-content, https://aistudio.google.com/api-reference/generate-content/stream-generate-content, https://aistudio.google.com/docs/api-key, https://aistudio.google.com/docs/openai
- Preset: https://openrouter.ai/docs/quickstart, https://console.groq.com/docs/openai, https://docs.mistral.ai/api/endpoint/chat, https://api-docs.deepseek.com/, https://docs.ollama.com/api/openai-compatibility, https://lmstudio.ai/docs/developer/openai-compat, https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md
- GGUF และ llama.cpp: https://github.com/ggml-org/ggml/blob/master/docs/gguf.md, `ggml/include/ggml.h`, `ggml/src/ggml-common.h`, `src/llama-model.cpp` (`llama_model_rope_type`), `src/llama-vocab.cpp`, `conversion/{llama,gemma,qwen}.py` ใน https://github.com/ggml-org/llama.cpp
- minijinja: https://docs.rs/minijinja, https://docs.rs/minijinja-contrib
- gguf-py: `gguf-py/gguf/quants.py` ใน llama.cpp
- transformers: `src/transformers/modeling_rope_utils.py`, https://huggingface.co/docs/transformers/main/en/internal/tokenization_utils (`apply_chat_template(**kwargs)`)

ยังไม่ได้ยืนยันจากเอกสาร (ผู้ทำต้องตรวจตอนเขียนเทสต์):
- Gemini รับ header `x-goog-api-key` กับ `generateContent` (ตัวอย่างในเอกสารใช้ `?key=`)
- รูปแบบ body error เต็มของ OpenAI และ Gemini
- llama.cpp server ใช้ path `/v1/chat/completions` (README อ้าง "OAI-compatible chat endpoint" แต่ไม่ได้เขียน path ตรงๆ)
- ฟีเจอร์ minijinja ตัวไหนเปิดเป็นค่าเริ่มต้น

## งานต่อยอด (ไม่อยู่ในแผนนี้ ห้ามทำโดยไม่ได้รับสั่ง)

รายการเดิมทั้งหมดย้ายเข้าทาง D แล้ว (D1–D9) ที่เหลือคือสิ่งที่เพิ่งเห็นระหว่างเขียนทาง D:
- โมเดล vision ในเครื่อง (Qwen2-VL, LLaVA, Gemma 3 ส่วนภาพ)
- ตระกูล RWKV, Mamba, Falcon และ T5 (Unigram tokenizer)

ทำแล้วหลังจบแผน (ตามคำสั่ง "ทำทั้งหมด"): adapter บน latent attention ของ DeepSeek (q_a/q_b/kv_a/kv_b/o เทียบ logits และ gradient กับ transformers), การเทรนและการตอบด้วย adapter บน GPU (ใช้ `qmatvec_t` สำหรับ backward ผ่านน้ำหนัก quantized; MLA ย้ายขึ้น GPU ในรอบถัดมา), GGUF ของ DeepSeek V3 ที่ใช้ YaRN (แยก `yarn_log_multiplier` ของ converter รุ่นเก่า 0.1·mscale_all_dim กับรุ่นใหม่ด้วยเกณฑ์ 0.3), YaRN ทาง HF เทียบกับ Qwen3 จริง (เทสต์ ignored `real_model_with_yarn_matches_transformers`), fixture ทั้งโมเดลแบบ Q4_K/Q5_K/Q6_K บน GPU และ `auto` ให้โมเดลต่ำกว่า 4 ล้านพารามิเตอร์อยู่บน CPU

ทำต่อ (ตามคำสั่ง "ทำ MLA บน GPU ต่อ และงานค้าง"): MLA บน GPU ด้วย kernel `attend_mla` (ย้าย query เข้า latent, ให้คะแนน cache, แปลงผลรวม latent เป็นค่าของ head) และ `mla_store` (norm latent แล้วเก็บลง cache) ผลตรงกับ CPU ทั้ง HF, GGUF, YaRN และ q8_0 รวมถึงเทรนและตอบด้วย adapter บน GPU; LoRA บน expert แบบเดียวกับ `target_parameters` ของ PEFT 0.22 (A [r·E, in] เรียงทีละ expert, B [out, r·E] คอลัมน์สลับตาม expert, ซ้อนเป็น `mlp.experts.base_layer` เมื่อมีทั้งสองตัว) เทียบ logits และ gradient กับ PEFT จริง (fixture ส่วน `lora_experts`) บน Mixtral และ DeepSeek V2/V3 รวม shared expert
