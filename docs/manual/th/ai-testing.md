# ช่วยทดสอบไลบรารี AI

ไลบรารี AI ผ่านการเทียบผลกับ PyTorch, transformers และ ultralytics บนแล็ปท็อป
Windows ที่ใช้การ์ด NVIDIA หนึ่งเครื่อง และใน CI บน Linux, Windows และ macOS
ผลจากเครื่องอื่น โดยเฉพาะการ์ด AMD, Intel และ Mac จะบอกได้ว่าใช้ได้ทุกที่จริงไหม

## 1. รันโปรแกรมตรวจระบบ

ติดตั้ง package ก่อน (`qbit install mlkit`) แล้วดาวน์โหลด
[`ai_selfcheck.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_selfcheck.bas)
จากตัวอย่างของ mlkit จากนั้น:

```bash
qb ai_selfcheck.bas -o ai_selfcheck
./ai_selfcheck
```

โปรแกรมจะรันการคูณ matrix, softmax, convolution, LSTM, GPT ขนาดเล็ก และการเทรนสั้น ๆ
สองแบบ ทั้งบน CPU และ GPU แล้วเทียบผลกัน สุดท้ายพิมพ์รายงานออกมา โมเดลเล็ก ๆ
มักรันบน GPU ช้ากว่า CPU ซึ่งเป็นเรื่องปกติ สิ่งที่ต้องดูคือ PASS หรือ FAIL

## 2. ลองตัวอย่างที่ใหญ่ขึ้น (ไม่บังคับ)

| โปรแกรม | ต้องมี | ผลที่ควรเห็น |
| --- | --- | --- |
| [`ai_gpu_train.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_gpu_train.bas) | ไม่ต้องมีอะไรเพิ่ม | loss และ accuracy เท่ากันทั้ง `cpu` และ `gpu` |
| [`ai_gpt2_hf.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_gpt2_hf.bas) | GPT-2 small จาก huggingface.co/openai-community/gpt2 | ข้อความขึ้นต้นว่า "The meaning of life is not the same as the meaning of death." |
| [`ai_yolo_detect.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_yolo_detect.bas) | `yolov8n.onnx` (`pip install ultralytics` แล้ว `yolo export model=yolov8n.pt format=onnx`) และรูปถ่าย | เจอวัตถุเดียวกับ `yolo predict model=yolov8n.onnx source=photo.jpg` |

## 3. ส่งผลกลับมา

เปิด issue พร้อมแนบรายงานท้ายโปรแกรม `ai_selfcheck` ระบบปฏิบัติการ รุ่นการ์ดจอ
และสิ่งที่ตัวอย่างใหญ่พิมพ์ออกมา (พร้อมเวลา) บรรทัด FAIL หรือโปรแกรมที่ crash
คือข้อมูลที่มีประโยชน์ที่สุด

ถ้าต้องการเทียบกับ CPU อย่างเดียว ให้รันโดยตั้ง `QBNEX_ML_GPU=0`
