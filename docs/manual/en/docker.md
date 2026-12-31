# Docker

[Manual index](../README.md) · [ภาษาไทย](../th/docker.md)

Each release publishes `ghcr.io/thirawat27/qbnex` for `linux/amd64` and `linux/arm64`, made
from the release's Linux downloads on Ubuntu 22.04. Tags: the version (`<major>.<minor>.<patch>`),
its minor and major line (`<major>.<minor>`, `<major>`) and `latest`. In the image `qb` and `qbnex` are on PATH, the work folder
is `/project`, and the container runs as the non-root user `qbnex` (uid 1000), so files it writes
into a mounted folder belong to uid 1000.

`docker/Dockerfile` builds a smaller image from source (Ubuntu 22.04 pinned by digest; Rust 1.101.0
from a checksum-verified rustup-init, plus the Linux build packages): the compiler, its standard
library and `qbit`, without the tools behind `qb fmt`, `lsp`, `dap`, `web` and `update`, and
without the example programs. The examples below use the
name `qbnex` for an image built that way; put `ghcr.io/thirawat27/qbnex` in its place to use the
published one.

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

Without `-o` the executable goes next to the source file under `/project`. Without arguments the
image prints `qb --help`.

## Docker Compose

`docker/docker-compose.yml` defines two services that mount the repository root
on `/project` and pass `DISPLAY` (they use the default bridge network: programs can connect out; publish a
port with `ports:` for a program that listens):

```bash
QBNEX_UID=$(id -u) QBNEX_GID=$(id -g) docker compose -f docker/docker-compose.yml build
docker compose -f docker/docker-compose.yml run --rm qbnex qb yourfile.bas -o yourfile
docker compose -f docker/docker-compose.yml run --rm qbnex-dev        # bash in the dev image
```

The `qbnex-dev` service uses `docker/Dockerfile.dev`: one stage that keeps the cargo build cache,
starts `bash`, and runs as a user with the uid/gid given by `QBNEX_UID` / `QBNEX_GID` (default 1000),
so files it writes into the repository belong to you.

## Graphics programs

Graphics programs need an X server on the host:

```bash
xhost +local:docker                                  # Linux
docker run --rm -e DISPLAY=$DISPLAY -v /tmp/.X11-unix:/tmp/.X11-unix \
    -v "$(pwd)":/project qbnex ./graphics
```

On macOS use XQuartz ("Allow connections from network clients", then `DISPLAY=host.docker.internal:0`);
on Windows an X server such as VcXsrv with access control disabled. Programs that only need the
screen contents can run without a window with `-e QBNEX_HEADLESS=1`.

## Network programs

For programs with `_OPENHOST` or `_OPENCLIENT` use `--network host` (Linux) or publish the
port with `-p 8080:8080`.

## Sound

Sound is not passed into the container; programs run on the silent audio device there.
