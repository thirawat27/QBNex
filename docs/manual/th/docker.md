# Docker

[สารบัญคู่มือ](../README.md) · [English](../en/docker.md)

ทุกรุ่นมี image `ghcr.io/thirawat27/qbnex` สำหรับ `linux/amd64` และ `linux/arm64` สร้างจากไฟล์ดาวน์โหลด
ของ Linux ในรุ่นนั้นบน Ubuntu 22.04 มี tag เป็นเลขรุ่น (`<major>.<minor>.<patch>`), สายของรุ่น
(`<major>.<minor>`, `<major>`) และ `latest` ใน image มี `qb` กับ `qbnex` อยู่ใน PATH โฟลเดอร์ทำงานคือ
`/project` และ container ทำงานในชื่อผู้ใช้ `qbnex` (uid 1000) ที่ไม่ใช่ root ไฟล์ที่เขียนลงโฟลเดอร์ที่ mount ไว้
จึงเป็นของ uid 1000

`docker/Dockerfile` สร้าง image ที่เล็กกว่าจากซอร์ส (Ubuntu 22.04 ที่ระบุ digest ไว้, Rust 1.101.0 จาก
rustup-init ที่ตรวจ checksum แล้ว และแพ็กเกจสำหรับ build บน Linux) มีคอมไพเลอร์ ไลบรารีมาตรฐาน และ `qbit`
แต่ไม่มีเครื่องมือของ `qb fmt`, `lsp`, `dap`, `web` และ `update` และไม่มีโปรแกรมตัวอย่าง ตัวอย่างด้านล่าง
ใช้ชื่อ `qbnex` สำหรับ image ที่สร้างแบบนี้ ถ้าจะใช้ image ที่เผยแพร่ไว้ ให้ใส่ `ghcr.io/thirawat27/qbnex` แทน

```bash
# Build the image from source (the build context is the repository root)
docker build -f docker/Dockerfile -t qbnex .

# Compile a program in the current folder
docker run --rm -v "$(pwd)":/project qbnex qb yourfile.bas -o yourfile   # Linux/macOS
docker run --rm -v "${PWD}:/project" qbnex qb yourfile.bas -o yourfile   # PowerShell
docker run --rm -v "%cd%:/project" qbnex qb yourfile.bas -o yourfile     # cmd.exe

# Run the result inside the container
docker run --rm -v "$(pwd)":/project qbnex ./yourfile
```

ถ้าไม่ใส่ `-o` ไฟล์ executable จะอยู่ข้างไฟล์ source ใต้ `/project` ถ้าไม่ใส่ argument เลย
image จะแสดง `qb --help`

## Docker Compose

`docker/docker-compose.yml` มีสอง service ที่ mount โฟลเดอร์บนสุดของ repository ไว้ที่ `/project` และส่งต่อ
`DISPLAY` ทั้งคู่ใช้เครือข่ายแบบ bridge ปกติ โปรแกรมจึงเชื่อมต่อออกได้ ส่วนโปรแกรมที่รอรับการเชื่อมต่อต้องเปิด port ด้วย `ports:`

```bash
QBNEX_UID=$(id -u) QBNEX_GID=$(id -g) docker compose -f docker/docker-compose.yml build
docker compose -f docker/docker-compose.yml run --rm qbnex qb yourfile.bas -o yourfile
docker compose -f docker/docker-compose.yml run --rm qbnex-dev        # bash in the dev image
```

service `qbnex-dev` ใช้ `docker/Dockerfile.dev` ซึ่งมีขั้นเดียว เก็บ cache ของ cargo ไว้ เปิด `bash`
และทำงานด้วย uid/gid จาก `QBNEX_UID` / `QBNEX_GID` (ค่าเริ่มต้น 1000) ไฟล์ที่เขียนลง repository จึงเป็นของคุณ

## โปรแกรมกราฟิก

โปรแกรมกราฟิกต้องมี X server บนเครื่องหลัก:

```bash
xhost +local:docker                                  # Linux
docker run --rm -e DISPLAY=$DISPLAY -v /tmp/.X11-unix:/tmp/.X11-unix \
    -v "$(pwd)":/project qbnex ./graphics
```

บน macOS ใช้ XQuartz (เปิด "Allow connections from network clients" แล้วตั้ง `DISPLAY=host.docker.internal:0`)
บน Windows ใช้ X server เช่น VcXsrv โดยปิด access control ส่วนโปรแกรมที่ต้องการแค่ภาพบนหน้าจอ
รันแบบไม่มีหน้าต่างได้ด้วย `-e QBNEX_HEADLESS=1`

## โปรแกรมเครือข่าย

โปรแกรมที่ใช้ `_OPENHOST` หรือ `_OPENCLIENT` ให้ใช้ `--network host` (Linux) หรือเปิด port ด้วย `-p 8080:8080`

## เสียง

เสียงไม่ถูกส่งเข้า container โปรแกรมจะใช้อุปกรณ์เสียงเงียบแทน
