# แผนย่อย: ตระกูลโมเดลใหม่ (Falcon, Mamba, RWKV, T5) และโมเดล vision ในเครื่อง

ต่อจาก "งานต่อยอด" ท้าย `2026-12-07-llm-all-models.md` ยังไม่เริ่มทำ รอเจ้าของตอบคำถามท้ายไฟล์ก่อน

## หลักที่ใช้ทุกงาน

- TDD: เทสต์เทียบกับ transformers ด้วย fixture จิ๋วที่สุ่มน้ำหนัก (เพิ่มใน `crates/runtime/ml/tests/llm/make_fixtures.py` ไม่ดาวน์โหลดอะไร) ห่าง ≤ 1e-4 ทั้งป้อนครั้งเดียวและทีละ token และเทสต์ต้องล้มก่อนแก้
- เครื่องนี้มี Python 3.12, torch 2.15 (CPU), transformers 5.8.1 ซึ่งมี `FalconForCausalLM`, `MambaForCausalLM`, `Mamba2ForCausalLM`, `FalconMambaForCausalLM`, `RwkvForCausalLM` (RWKV-4 เท่านั้น), `T5ForConditionalGeneration`, `LlavaForConditionalGeneration`, `Qwen2VLForConditionalGeneration`, `Gemma3ForConditionalGeneration`
- โหลดได้ทั้งโฟลเดอร์ Hugging Face และ GGUF ของ llama.cpp (ชื่อ arch ใน GGUF: `falcon`, `mamba`, `mamba2`, `rwkv6`, `rwkv7`, `t5`) ตรวจชื่อ tensor และ key กับ `gguf-py` ของ llama.cpp ก่อนเขียน
- GPU: ทำบน CPU ให้ถูกก่อน แล้วค่อยย้ายขึ้น GPU ในขั้นแยก ใช้ `same_on_both` เทียบ
- หนึ่งตระกูลหนึ่งชุด commit; ทำตามลำดับด้านล่าง (ง่ายไปยาก) รายงานสั้น ๆ หลังจบแต่ละตระกูล

## 1. Falcon (เล็ก ใช้โครง decoder เดิมได้)

Falcon 7B/40B/180B และ falcon-rw (Falcon3 เป็นโครง Llama รองรับอยู่แล้ว)
- ของที่ต้องเพิ่มใน decoder: attention กับ MLP ขนานกัน (`parallel_attn`), สถาปัตยกรรมใหม่ที่มี LayerNorm สองตัว (`ln_attn`, `ln_mlp`) ของ 40B/180B, multi-query (kv head เดียว), `query_key_value` ที่รวมไว้ก้อนเดียว, MLP แบบ GELU ไม่มี gate, LayerNorm มี bias, และ ALiBi ของ falcon-rw
- เทสต์: `falcon_matches_transformers` (7B แบบ parallel + MQA), `falcon_new_arch_matches_transformers` (สอง norm + GQA), `falcon_alibi_matches_transformers`, GGUF ของ fixture เดียวกัน, บน GPU ตรงกับ CPU, LoRA เทรนได้ (target `query_key_value`, `dense`)
- สถานะ: เสร็จ — fixture `tiny_falcon` (7B), `tiny_falcon_new` (สอง norm + GQA), `tiny_falcon_seq` (ไม่ขนาน) ตรงกับ transformers ทั้งโฟลเดอร์และ GGUF, บน GPU ตรงกับ CPU, LoRA ตรงกับ transformers และบันทึกบน `query_key_value` แบบ PEFT; falcon-rw: `tiny_falcon_rw` (ALiBi 6 head ให้มี slope เกินกำลังสอง, bias ทุก projection รวม MLP) ตรงกับ transformers ทาง SDPA ซึ่งบวก ALiBi ครั้งเดียว (ทาง eager ของ transformers 5.8 บวกซ้ำสองครั้ง ใน mask อีกรอบ จึงไม่ใช้เทียบ) และปัด slope กับ slope×ตำแหน่งเป็น bfloat16 แบบ transformers; บน GPU ตรงกับ CPU (slope ของ ALiBi อยู่ใน kernel attention) เทรน adapter ได้ (`tiny_lora_falcon_rw` แบบ PEFT ให้ scores, loss และ gradient ของทุก A, B ตรงกับ transformers ทาง SDPA); llama.cpp ไม่มี falcon-rw จึงไม่มี GGUF

## 2. Mamba (กลาง ต้องมี state แบบ recurrent)

Mamba 1, Mamba 2 และ FalconMamba
- โครงใหม่ที่ใช้ร่วมกับ RWKV: แทน KV cache ด้วย "สถานะ" ของแต่ละชั้น (conv state + ssm state) ขนาดคงที่ไม่โตตามความยาว ทุกที่ที่ใช้ cache (`GenSession`, `bot.History`/`Restore`, การใช้ prefix ซ้ำ, chunked prefill) ต้องรองรับ: ย้อนกลับไป prefix ไม่ได้ จึงเก็บสำเนาสถานะไว้หลังคำถามแต่ละรอบแทน
- ชั้น: in_proj → conv1d แบบ causal → selective scan (Δ, A, B, C, D) → gate SiLU → out_proj; Mamba 2 ใช้ SSD แบบหลาย head และ group norm; FalconMamba เพิ่ม RMSNorm ที่ B, C, Δ
- tokenizer GPT-NeoX เป็น byte-level BPE ที่มีอยู่แล้ว
- เทสต์: `mamba_matches_transformers`, `mamba2_matches_transformers`, `falcon_mamba_matches_transformers` (ใช้ทางคำนวณแบบช้าของ transformers บน CPU), ป้อนทีละ token = ป้อนครั้งเดียว, History/Restore ข้ามโปรแกรมได้
- ไม่รวม: โมเดลลูกผสม (Jamba, Zamba, Granite 4, Nemotron-H, Falcon-H1) เก็บไว้ทำต่อ
- สถานะ: เสร็จ — fixture `tiny_mamba`, `tiny_falcon_mamba`, `tiny_mamba2` (สอง group) ตรงกับ transformers ทั้งโฟลเดอร์และ GGUF ทั้งป้อนครั้งเดียว ทีละ token และเป็นชิ้น; สถานะในแคชไม่โตตามความยาว; ไม่ต้องแก้ `GenSession`/History เพราะแต่ละคำถามรันพรอมต์ใหม่ทั้งหมดอยู่แล้ว; บน GPU ตรงกับ CPU (convolution, scan ของ Mamba 1 และ 2 และ norm แยก group เป็น kernel หนึ่ง thread ต่อ channel เดินตามตำแหน่ง สถานะอยู่บน GPU ใน cache) และ `bot.Train` ตอบ `cannot be trained yet` ตามค่าเริ่มต้นของคำถามข้อ 2-3; gated norm ของ Mamba 2 แบ่งตาม group แบบ mamba_ssm และ llama.cpp (transformers norm รวมทั้งหมด ต่างกันเมื่อมีหลาย group)

## 3. RWKV (กลาง ใช้โครงสถานะจากข้อ 2)

- transformers มีแค่ RWKV-4 ส่วนรุ่นที่คนใช้จริงคือ RWKV-6 (Finch) และ RWKV-7 (Goose) ซึ่งไม่มีใน transformers (มีแต่โค้ดแบบ `trust_remote_code` และแพ็กเกจ `rwkv`/`fla`)
- ชั้น: time-mix (WKV) + channel-mix, token shift, สถานะต่อชั้น; RWKV-6 มี data-dependent decay ผ่าน LoRA ขนาดเล็ก; RWKV-7 ใช้ delta rule
- tokenizer: RWKV World ใช้ trie แบบ greedy (GGUF `tokenizer.ggml.model = "rwkv"`) ต้องเขียนใหม่ RWKV-4 ใช้ GPT-NeoX BPE ที่มีอยู่
- เทสต์: `rwkv4_matches_transformers`; RWKV-6/7 ต้องได้ค่าอ้างอิงจากที่อื่น (ดูคำถามข้อ 1)
- สถานะ: เจ้าของเลือก RWKV-4 เทียบ transformers (คำถามข้อ 1 ข้อ ค) เสร็จ — fixture `tiny_rwkv` (ความกว้าง attention 24 ไม่เท่า stream 32, `rescale_every` 2 ซึ่งใน float32 ต่างแค่การปัดเศษ) ตรงกับ transformers ทั้งป้อนครั้งเดียว ทีละชิ้นที่ส่งสถานะต่อ และ greedy; สถานะในแคชคงที่ต่อชั้น; บน GPU ตรงกับ CPU (token shift และ WKV เป็น kernel สถานะอยู่บน GPU) และเทรนไม่ได้; llama.cpp ไม่มี RWKV-4 จึงไม่มี GGUF; RWKV-6/7 และ tokenizer แบบ World ยังไม่ทำ

## 4. T5 (ใหญ่ เป็น encoder-decoder ตัวแรก)

T5 v1.0, v1.1, Flan-T5 (และ `t5encoder` สำหรับ embedding ถ้าต้องการ)
- ทางใหม่ทั้งหมด: encoder แบบสองทิศ, decoder ที่มี cross-attention, relative position bias แบบ bucket (เฉพาะชั้นแรก ใช้ร่วมทุกชั้น), T5LayerNorm (RMS ไม่มี bias), FFN แบบ ReLU (v1.0) หรือ gated-GELU (v1.1/Flan), embedding ที่ผูกกับ output คูณ `d_model^-0.5`
- cache: KV ของ decoder self-attention + K/V ของ cross-attention คำนวณครั้งเดียวจาก encoder
- tokenizer Unigram (SentencePiece unigram, Viterbi) ต้องเขียนใหม่ เทียบกับแพ็กเกจ `sentencepiece` ด้วยข้อความไทย/อังกฤษ/ตัวเลข/อีโมจิ
- bot: `bot.Ask` ส่งข้อความเข้า encoder ไม่มี chat template; decoder เริ่มที่ `decoder_start_token_id`
- เทสต์: `t5_matches_transformers`, `flan_t5_matches_transformers`, `unigram_matches_sentencepiece`, GGUF `t5`
- สถานะ: เสร็จ — fixture `tiny_t5` (ReLU, output ผูก embedding และคูณ `d_model^-0.5`) และ `tiny_flan_t5` (gated-GELU, `d_kv` ไม่เท่า `d_model/heads`, lm_head ของตัวเอง) ตรงกับ transformers ทั้งป้อนครั้งเดียว ทีละ token และ greedy; GGUF `t5` ตรงกับโฟลเดอร์ (llama.cpp ตั้งระยะ bucket ไกลสุดตายตัว 128); tokenizer Unigram พร้อม precompiled charsmap ให้ token ตรงกับ `sentencepiece` ทั้งจาก `tokenizer.json` และ GGUF (ไทย, ตัวเต็มความกว้าง, อีโมจิ, ช่องว่างซ้อน, ตัวที่ไม่มีใน vocab รวมเป็น unk ตัวเดียว); `LLM_Load`/`LLM_Generate$`/bot ใช้ได้ โดย encoder อ่านพรอมต์ที่ต่อท้ายด้วย EOS และ bot ส่งเฉพาะข้อความล่าสุด; บน GPU ตรงกับ CPU ทั้งโฟลเดอร์และ GGUF (bias ตำแหน่งส่งให้ kernel attention เป็นตารางต่อ head ตามระยะ, key/value ของ cross-attention และของ decoder อยู่บน GPU) เทรนและ adapter ถูกปฏิเสธ; `t5encoder` ยังไม่ทำ

## 5. โมเดล vision ในเครื่อง (ใหญ่ที่สุด)

ลำดับ: Gemma 3 (ภาพ) → LLaVA 1.5 → Qwen2-VL / Qwen2.5-VL
- ของที่ใช้ร่วม: อ่านไฟล์ภาพ PNG/JPEG (ต้องเพิ่ม crate อ่านภาพ ข้อ 4 ของคำถาม), resize + normalize ตามแต่ละโมเดล, วาง token ภาพในตำแหน่งของ prompt, `bot.Image` บนบอตในเครื่องเลิก error สำหรับโมเดลที่มองเห็น
- Gemma 3: SigLIP ViT ที่ 896×896 → avg pool เหลือ 256 token → projector; มี fixture `tiny_gemma3_vision` ที่ตอนนี้โหลดแค่ข้อความอยู่แล้ว
- LLaVA 1.5: CLIP ViT-L/14 (ชั้นรองสุดท้าย) → MLP 2 ชั้น
- Qwen2-VL: ViT ความละเอียดไม่คงที่ + rope 2 มิติ + รวม patch 2×2, M-RoPE (3 แกน) ในตัวภาษา; Qwen2.5-VL เพิ่ม window attention
- GGUF: ส่วนภาพอยู่ในไฟล์ `mmproj` แยก (arch `clip`) โหลดด้วย `LLM_Load(path, "mmproj=file")`
- เทสต์: เทียบ embedding ของภาพและ logits ทั้งชุดกับ transformers ด้วย ViT จิ๋ว และภาพทดสอบที่สร้างในสคริปต์
- สถานะ Gemma 3: เสร็จ — fixture `tiny_gemma3_vision` เป็น `Gemma3ForConditionalGeneration` สุ่มจริง (SigLIP 2 ชั้น ภาพ 16×16 patch 4 รวมเป็น 4 token ต่อภาพ, ชื่อ tensor แบบ checkpoint ของ Google และ config ข้อความแบบเก่า) token ของภาพ, logits ของพรอมต์สองภาพ (token ในภาพเดียวกันเห็นกันสองทิศ เกิน window ได้ ภาพหลังไม่เห็นภาพแรกแบบย้อน), การต่อทีละ token หลังภาพ และข้อความล้วน ตรงกับ transformers ที่ 1e-4; GGUF ข้อความ + `mmproj` (arch `clip` projector `gemma3` ชื่อจาก map ของแพ็กเกจ gguf, soft norm +1, pool ตาม `projector.scale_factor`) โหลดด้วย `LLM_Load(path, `"mmproj=file`")` ให้ผลเท่าโฟลเดอร์; bot ในเครื่อง `bot.Image` แนบไฟล์ PNG/JPEG/BMP กับคำถามถัดไป ภาพอยู่ในบทสนทนาต่อ (พรอมต์ขยายเครื่องหมายภาพเป็น `\n\n<start_of_image>` + token ภาพ + `<end_of_image>\n\n` แบบ processor), resize แบบ bilinear ไม่ใช่ PIL antialias จึงต่างจาก processor เล็กน้อยกับภาพใหญ่; ภาพบน GPU ดูสถานะ GPU ด้านล่าง; ยังไม่ได้ลองกับไฟล์จริง (mmproj ของ Gemma 3 4B ราว 0.8 GB ต้องขออนุญาตดาวน์โหลด)
- สถานะ LLaVA 1.5: เสร็จ — fixture `tiny_llava` เป็น `LlavaForConditionalGeneration` สุ่มจริง (CLIP 3 ชั้นพร้อม class token และ norm ก่อนบล็อก, quick GELU, อ่านหลังบล็อกที่ 2 ตาม `vision_feature_layer` -2 ตัด class token ทิ้ง, projector สองชั้นคั่น GELU, ข้อความเป็น Llama, ชื่อ tensor แบบ llava-hf) token ของภาพ, logits ของพรอมต์สองภาพ (token ภาพเห็นกันแบบ causal) และการต่อหลังภาพ ตรงกับ transformers ที่ 1e-4; GGUF แบบ llama.cpp (ข้อความ `llama` ที่ไม่มี token `<image>` ภาพจึงใช้ id ถัดจากคำศัพท์, `mmproj` projector `mlp` ที่มี `mm.0`/`mm.2` และเฉพาะบล็อกที่รัน) ให้ผลเท่าโฟลเดอร์; bot ในเครื่องแยกพรอมต์ตรงเครื่องหมายภาพของแต่ละตระกูลแล้วใส่ token ภาพ (`<image>\n` ก่อนคำถาม), ภาพไม่จัตุรัสย่อด้านสั้นแล้วตัดตรงกลางแบบ processor; ยังไม่ได้ลองกับไฟล์จริง (llava-1.5-7b ราว 4 GB ต้องขออนุญาตดาวน์โหลด)
- สถานะ Qwen2-VL: เสร็จ — fixture `tiny_qwen2_vl` เป็น `Qwen2VLForConditionalGeneration` สุ่มจริง (tower 2 บล็อก patch 4 สองสำเนาตามเวลา รวม 2×2 เป็นหนึ่ง token, ข้อความ Qwen2 ที่ `mrope_section` [2, 1, 1]) พร้อม `preprocessor_config.json`: patch จากภาพเองตรงกับ image processor, token ของสองภาพต่างสัดส่วน (4×4 และ 2×4), logits ที่วางตำแหน่งด้วยเวลา/แถว/คอลัมน์ (ข้อความหลังภาพต่อจากด้านยาวของภาพ จึงเก็บส่วนต่างตำแหน่งไว้ใน cache), การต่อทีละ token, คำตอบ greedy ของ transformers และข้อความล้วน ตรงที่ 1e-4; GGUF แบบ llama.cpp (ข้อความ `qwen2vl` + `rope.dimension_sections`, mmproj `qwen2vl_merger` ที่แยก patch embedding ตามเวลาและแยก qkv, `feed_forward_length` เป็นความกว้างของภาษาจึงอ่านขนาดจาก `ffn_up`) ให้ผลเท่าโฟลเดอร์; bot ใส่ `<|vision_start|>` + token ภาพตามขนาดของแต่ละภาพ + `<|vision_end|>`; ภาพย่อแบบ bilinear (processor ใช้ bicubic) ตามขนาด smart_resize; ยังไม่ได้ลองกับไฟล์จริง
- สถานะ Qwen2.5-VL: เสร็จ — fixture `tiny_qwen2_5_vl` เป็น `Qwen2_5_VLForConditionalGeneration` สุ่มจริง (tower 3 บล็อกแบบ RMSNorm + SwiGLU ที่มี bias, หน้าต่าง 16 พิกเซล = 2×2 token ยกเว้นบล็อก 1 ที่ดูทั้งภาพ, ภาพ 32×32 และ 24×40 ให้ 4×4 และ 3×5 token ภาพที่สองจึงมีหน้าต่างไม่เต็ม): patch, token ภาพ (เรียง square ตามหน้าต่างก่อนเข้า tower แล้วเรียงกลับหลัง merger), logits และคำตอบ greedy ของ transformers ตรงที่ 1e-4; GGUF แบบ llama.cpp (ข้อความ `qwen2vl`, mmproj `qwen2.5vl_merger` ที่ norm ไม่มี bias, มี `ffn_gate`, `n_wa_pattern` และ `window_size`) ให้ผลเท่าโฟลเดอร์
- สถานะ GPU ของภาพและ ALiBi: เสร็จ — kernel attention แบบ GQA รับ "ส่วนเสริม" ได้: slope ของ ALiBi (ปัด slope×ตำแหน่งเป็น bfloat16 แบบ CPU) และช่วงที่แต่ละ query เห็น (เพิ่มเข้าไปสำหรับ token ภาพของ Gemma 3 ที่เห็นกันสองทาง หรือเป็นทั้งหมดที่เห็นสำหรับหน้าต่างของ tower); decoder บน GPU ใส่ token ภาพแทน embedding, วางตำแหน่ง M-RoPE ของ Qwen2-VL (ตารางทำบน CPU) และเก็บส่วนต่างตำแหน่งใน cache; tower ทั้งสี่แบบ (SigLIP, CLIP, Qwen2-VL, Qwen2.5-VL) ขึ้น GPU ไปพร้อมโมเดล ตัด patch บน CPU แล้วทุกบล็อกทำบน GPU (การเฉลี่ยและ soft norm ของ Gemma 3 อยู่บน CPU); falcon-rw บน GPU รวม bias ของ MLP; เทสต์บน RTX 4050: token ภาพจาก GPU ตรงกับ CPU, logits พร้อมภาพทั้งครั้งเดียวและทีละ token หลังภาพตรงกับ CPU ที่ 1e-3; ลองกับไฟล์จริง Qwen2.5-VL-3B-Instruct Q4_K_M + mmproj Q8_0 (ภาพสี่เหลี่ยมแดง วงกลมน้ำเงิน ข้อความ "HELLO 2026") ตอบถูกและเหมือนกันทั้ง GPU และ CPU (GPU ใช้หน่วยความจำราว 3.2 GB โหลด 7.6 วินาที อ่านภาพ 3.5 วินาที ตอบ 31 token ใน 15 วินาที; CPU อ่านภาพ 20 วินาที ตอบใน 28 วินาที) — ระหว่างนั้นพบว่าการโหลดโมเดลไม่มี kernel จึงไม่เคยส่งคิว สำเนาพักของค่าที่อัปโหลดค้างจนการ์ด 6 GB เต็ม แก้ให้ส่งคิวเปล่าทุก 256 MB ที่อัปโหลด และเมื่อจองไม่ได้ให้รอ GPU คืนพูลแล้วจองใหม่; matrix ที่คลายเป็น float ตอนป้อนหลายแถว (พรอมต์ ภาพ) ส่งงานทันทีเพื่อคืนเข้าพูล ไม่อย่างนั้นอ่านภาพช้าเป็น 14 วินาที

## คำถามถึงเจ้าของ (ต้องตอบก่อนเริ่ม)

1. RWKV-6/7 ไม่มีใน transformers จะเอาค่าอ้างอิงจากไหน: (ก) ติดตั้งแพ็กเกจ `rwkv` ของ BlinkDL ด้วย pip แล้วเทียบกับมัน (ข) เขียนสูตรอ้างอิงด้วย torch เองในสคริปต์ตามเอกสาร แล้วลองกับโมเดลจริงเล็ก ๆ (ค) ทำแค่ RWKV-4 ที่เทียบกับ transformers ได้
2. การเทรน LoRA บน Mamba, RWKV, T5 ทำในรอบนี้เลย หรือให้ `bot.Train` บอก error "this kind of model cannot be trained yet" ไปก่อน (Falcon เทรนได้ในรอบนี้)
3. GPU ของ Mamba/RWKV/T5/vision ทำในรอบนี้ หรือ CPU ก่อน (แผนนี้เสนอ CPU ก่อน)
4. อ่านภาพสำหรับ vision: ใช้ crate `image` (ใหญ่ รองรับหลายรูปแบบ) หรือ `png` + `jpeg-decoder` (เล็กกว่า)
5. ลองกับโมเดลจริงหลังผ่าน fixture ต้องดาวน์โหลด (จะขออนุญาตพร้อมชื่อไฟล์และขนาดตอนนั้น) เช่น mamba-130m, rwkv-4-169m, flan-t5-small (แต่ละตัวราว 0.3-0.5 GB), falcon-rw-1b (2.6 GB), mmproj ของ Gemma 3 4B
