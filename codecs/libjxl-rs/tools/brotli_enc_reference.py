#!/usr/bin/env python3
"""Build and run the pinned Brotli C encoder/decoder differential oracle.

Compiles the pinned upstream C Brotli library (third_party/brotli at db24a98)
into a standalone framed binary oracle executable, and can optionally run the
Rust differential test suite (`cargo test -p ferrisma-libjxl --test brotli_enc`)
against that exact oracle.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import platform
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BROTLI_C = ROOT / "upstream" / "libjxl" / "third_party" / "brotli" / "c"
PIN = "db24a98aed38a16de78cc05ca15cdd8dc2a0d92d"

ORACLE_C_SOURCE = r"""
#include <brotli/decode.h>
#include <brotli/encode.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int read_exact(void* dst, size_t n) {
  uint8_t* p = (uint8_t*)dst;
  while (n > 0) {
    size_t got = fread(p, 1, n, stdin);
    if (got == 0) return 0;
    p += got;
    n -= got;
  }
  return 1;
}

static int write_exact(const void* src, size_t n) {
  const uint8_t* p = (const uint8_t*)src;
  while (n > 0) {
    size_t put = fwrite(p, 1, n, stdout);
    if (put == 0) return 0;
    p += put;
    n -= put;
  }
  return 1;
}

static int read_u8(uint8_t* v) { return read_exact(v, 1); }
static int read_u32(uint32_t* v) {
  uint8_t b[4];
  if (!read_exact(b, 4)) return 0;
  *v = ((uint32_t)b[0]) | ((uint32_t)b[1] << 8) |
       ((uint32_t)b[2] << 16) | ((uint32_t)b[3] << 24);
  return 1;
}
static int write_u8(uint8_t v) { return write_exact(&v, 1); }
static int write_u32(uint32_t v) {
  uint8_t b[4];
  b[0] = (uint8_t)(v & 0xFF);
  b[1] = (uint8_t)((v >> 8) & 0xFF);
  b[2] = (uint8_t)((v >> 16) & 0xFF);
  b[3] = (uint8_t)((v >> 24) & 0xFF);
  return write_exact(b, 4);
}

typedef struct {
  uint8_t* data;
  size_t len;
  size_t cap;
} ByteBuf;

static int buf_append(ByteBuf* b, const uint8_t* src, size_t n) {
  if (n == 0) return 1;
  if (b->len + n > b->cap) {
    size_t new_cap = b->cap ? b->cap : 4096;
    while (new_cap < b->len + n) new_cap *= 2;
    uint8_t* p = (uint8_t*)realloc(b->data, new_cap);
    if (!p) return 0;
    b->data = p;
    b->cap = new_cap;
  }
  memcpy(b->data + b->len, src, n);
  b->len += n;
  return 1;
}

static int handle_encode_stream(void) {
  uint32_t num_params = 0, num_steps = 0;
  if (!read_u32(&num_params)) return 0;

  BrotliEncoderState* s = BrotliEncoderCreateInstance(NULL, NULL, NULL);
  if (!s) return 0;

  int ok = 1;
  for (uint32_t i = 0; i < num_params; ++i) {
    uint32_t pid = 0, pval = 0;
    if (!read_u32(&pid) || !read_u32(&pval)) {
      BrotliEncoderDestroyInstance(s);
      return 0;
    }
    if (!BrotliEncoderSetParameter(s, (BrotliEncoderParameter)pid, pval)) {
      ok = 0;
    }
  }

  if (!read_u32(&num_steps)) {
    BrotliEncoderDestroyInstance(s);
    return 0;
  }

  ByteBuf out = {NULL, 0, 0};
  for (uint32_t i = 0; i < num_steps; ++i) {
    uint8_t op = 0;
    uint32_t out_chunk = 0, in_len = 0;
    if (!read_u8(&op) || !read_u32(&out_chunk) || !read_u32(&in_len)) {
      free(out.data);
      BrotliEncoderDestroyInstance(s);
      return 0;
    }
    uint8_t* in_buf = in_len ? (uint8_t*)malloc(in_len) : NULL;
    if (in_len && (!in_buf || !read_exact(in_buf, in_len))) {
      free(in_buf);
      free(out.data);
      BrotliEncoderDestroyInstance(s);
      return 0;
    }
    if (ok) {
      size_t avail_in = in_len;
      const uint8_t* next_in = in_buf;
      if (out_chunk == 0) {
        /* TakeOutput mode */
        for (;;) {
          size_t avail_out = 0;
          uint8_t* next_out = NULL;
          size_t total_out = 0;
          if (!BrotliEncoderCompressStream(
                  s, (BrotliEncoderOperation)op, &avail_in, &next_in,
                  &avail_out, &next_out, &total_out)) {
            ok = 0;
            break;
          }
          int took_any = 0;
          while (BrotliEncoderHasMoreOutput(s)) {
            size_t sz = 0;
            const uint8_t* ptr = BrotliEncoderTakeOutput(s, &sz);
            if (sz > 0) took_any = 1;
            if (!buf_append(&out, ptr, sz)) {
              ok = 0;
              break;
            }
          }
          if (!ok) break;
          if (avail_in == 0 && !took_any && !BrotliEncoderHasMoreOutput(s)) {
            if (op == BROTLI_OPERATION_FINISH && !BrotliEncoderIsFinished(s)) {
              continue;
            }
            break;
          }
        }
      } else {
        uint8_t* tmp = (uint8_t*)malloc(out_chunk);
        if (!tmp) {
          ok = 0;
        } else {
          for (;;) {
            size_t avail_out = out_chunk;
            uint8_t* next_out = tmp;
            size_t total_out = 0;
            if (!BrotliEncoderCompressStream(
                    s, (BrotliEncoderOperation)op, &avail_in, &next_in,
                    &avail_out, &next_out, &total_out)) {
              ok = 0;
              break;
            }
            size_t produced = (size_t)(next_out - tmp);
            if (!buf_append(&out, tmp, produced)) {
              ok = 0;
              break;
            }
            if (avail_in == 0 && !BrotliEncoderHasMoreOutput(s)) {
              if (op == BROTLI_OPERATION_FINISH && !BrotliEncoderIsFinished(s)) {
                continue;
              }
              break;
            }
          }
          free(tmp);
        }
      }
    }
    free(in_buf);
  }

  uint8_t is_fin = (uint8_t)BrotliEncoderIsFinished(s);
  uint8_t has_more = (uint8_t)BrotliEncoderHasMoreOutput(s);
  BrotliEncoderDestroyInstance(s);

  int w = write_u8((uint8_t)ok) &&
          write_u32((uint32_t)out.len) &&
          write_exact(out.data, out.len) &&
          write_u8(is_fin) &&
          write_u8(has_more);
  free(out.data);
  return w;
}

static int handle_encode_oneshot(void) {
  uint32_t q_u = 0, lgwin_u = 0, mode_u = 0, out_cap_u = 0, in_len = 0;
  if (!read_u32(&q_u) || !read_u32(&lgwin_u) || !read_u32(&mode_u) ||
      !read_u32(&out_cap_u) || !read_u32(&in_len)) {
    return 0;
  }
  uint8_t* in_buf = in_len ? (uint8_t*)malloc(in_len) : NULL;
  if (in_len && (!in_buf || !read_exact(in_buf, in_len))) {
    free(in_buf);
    return 0;
  }
  size_t out_cap = out_cap_u ? (size_t)out_cap_u
                             : BrotliEncoderMaxCompressedSize(in_len) + 1024;
  uint8_t* out_buf = out_cap ? (uint8_t*)malloc(out_cap) : NULL;
  size_t encoded_size = out_cap;
  BROTLI_BOOL ok = BrotliEncoderCompress(
      (int)q_u, (int)lgwin_u, (BrotliEncoderMode)mode_u,
      in_len, in_buf, &encoded_size, out_buf);
  int w = write_u8((uint8_t)ok) &&
          write_u32((uint32_t)(ok ? encoded_size : 0)) &&
          (ok ? write_exact(out_buf, encoded_size) : 1);
  free(out_buf);
  free(in_buf);
  return w;
}

static int handle_decode_oneshot(void) {
  uint8_t large_window = 0;
  uint32_t in_len = 0;
  if (!read_u8(&large_window) || !read_u32(&in_len)) return 0;
  uint8_t* in_buf = in_len ? (uint8_t*)malloc(in_len) : NULL;
  if (in_len && (!in_buf || !read_exact(in_buf, in_len))) {
    free(in_buf);
    return 0;
  }
  BrotliDecoderState* d = BrotliDecoderCreateInstance(NULL, NULL, NULL);
  if (!d) {
    free(in_buf);
    return 0;
  }
  if (large_window) {
    BrotliDecoderSetParameter(d, BROTLI_DECODER_PARAM_LARGE_WINDOW, 1);
  }
  ByteBuf out = {NULL, 0, 0};
  size_t avail_in = in_len;
  const uint8_t* next_in = in_buf;
  uint8_t chunk[16384];
  int ok = 1;
  for (;;) {
    size_t avail_out = sizeof(chunk);
    uint8_t* next_out = chunk;
    BrotliDecoderResult r = BrotliDecoderDecompressStream(
        d, &avail_in, &next_in, &avail_out, &next_out, NULL);
    if (!buf_append(&out, chunk, (size_t)(next_out - chunk))) {
      ok = 0;
      break;
    }
    if (r == BROTLI_DECODER_RESULT_SUCCESS) {
      break;
    } else if (r == BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT) {
      continue;
    } else {
      ok = 0;
      break;
    }
  }
  BrotliDecoderDestroyInstance(d);
  free(in_buf);
  int w = write_u8((uint8_t)ok) &&
          write_u32((uint32_t)(ok ? out.len : 0)) &&
          (ok ? write_exact(out.data, out.len) : 1);
  free(out.data);
  return w;
}

static int handle_encode_brob(void) {
  uint32_t quality = 0, in_len = 0;
  if (!read_u32(&quality) || !read_u32(&in_len)) return 0;
  uint8_t* in_buf = in_len ? (uint8_t*)malloc(in_len) : NULL;
  if (in_len && (!in_buf || !read_exact(in_buf, in_len))) {
    free(in_buf);
    return 0;
  }
  BrotliEncoderState* enc = BrotliEncoderCreateInstance(NULL, NULL, NULL);
  int ok = enc != NULL;
  ByteBuf out = {NULL, 0, 0};
  if (ok) {
    BrotliEncoderSetParameter(enc, BROTLI_PARAM_QUALITY, quality);
    BrotliEncoderSetParameter(enc, BROTLI_PARAM_SIZE_HINT, in_len);
    const size_t kBufferSize = 128 * 1024;
    uint8_t* temp = (uint8_t*)malloc(kBufferSize);
    size_t avail_in = in_len;
    const uint8_t* next_in = in_buf;
    size_t total_out = 0;
    if (!temp) {
      ok = 0;
    } else {
      for (;;) {
        size_t avail_out = kBufferSize;
        uint8_t* next_out = temp;
        if (!BrotliEncoderCompressStream(enc, BROTLI_OPERATION_FINISH,
                                         &avail_in, &next_in,
                                         &avail_out, &next_out, &total_out)) {
          ok = 0;
          break;
        }
        size_t out_size = (size_t)(next_out - temp);
        if (!buf_append(&out, temp, out_size)) {
          ok = 0;
          break;
        }
        if (BrotliEncoderIsFinished(enc)) break;
      }
      free(temp);
    }
    BrotliEncoderDestroyInstance(enc);
  }
  free(in_buf);
  int w = write_u8((uint8_t)ok) &&
          write_u32((uint32_t)(ok ? out.len : 0)) &&
          (ok ? write_exact(out.data, out.len) : 1);
  free(out.data);
  return w;
}

int main(void) {
  uint8_t op = 0;
  while (read_u8(&op)) {
    int ok = 0;
    if (op == 1) {
      ok = handle_encode_stream();
    } else if (op == 2) {
      ok = handle_encode_oneshot();
    } else if (op == 3) {
      ok = handle_decode_oneshot();
    } else if (op == 5) {
      ok = handle_encode_brob();
    } else if (op == 6) {
      ok = write_u32(BrotliEncoderVersion());
    } else {
      return 2;
    }
    if (!ok) return 1;
    fflush(stdout);
  }
  return 0;
}
"""


def collect_brotli_sources():
    sources = []
    for subdir in ("common", "dec", "enc"):
        sources.extend(sorted((BROTLI_C / subdir).glob("*.c")))
    if not sources:
        raise FileNotFoundError(f"Pinned Brotli sources not found under {BROTLI_C}")
    return sources


def build_oracle(output_path: Path, arch: str | None = None, compiler: str | None = None) -> Path:
    cc = compiler or shutil.which("clang") or shutil.which("cc") or shutil.which("gcc")
    if not cc:
        raise RuntimeError("No C compiler (clang/cc/gcc) found in PATH")

    output_path = output_path.resolve()
    output_path.parent.mkdir(parents=True, exist_ok=True)
    sources = collect_brotli_sources()

    with tempfile.TemporaryDirectory(prefix="brotli-enc-oracle-") as tmp:
        driver_c = Path(tmp) / "oracle.c"
        driver_c.write_text(ORACLE_C_SOURCE, encoding="utf-8")
        cmd = [
            cc,
            "-O2",
            "-DNDEBUG",
            f"-I{BROTLI_C / 'include'}",
            str(driver_c),
            *[str(s) for s in sources],
            "-lm",
            "-o",
            str(output_path),
        ]
        if arch and platform.system() == "Darwin":
            cmd.insert(1, "-arch")
            cmd.insert(2, arch)
        subprocess.run(cmd, check=True)
    return output_path


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--build-only",
        type=Path,
        help="Build the pinned C Brotli encoder/decoder oracle executable to this path and exit.",
    )
    parser.add_argument(
        "--arch",
        choices=("arm64", "x86_64"),
        help="Optional macOS target architecture for the C oracle binary.",
    )
    parser.add_argument(
        "--compiler",
        help="Override C compiler binary path.",
    )
    parser.add_argument(
        "--release",
        action="store_true",
        help="Run the Rust differential test suite in --release mode.",
    )
    parser.add_argument(
        "--target",
        help="Optional cargo --target triple (e.g. x86_64-apple-darwin).",
    )
    args = parser.parse_args()

    if args.build_only:
        built = build_oracle(args.build_only, arch=args.arch, compiler=args.compiler)
        print(f"Built pinned Brotli oracle ({PIN[:7]}): {built}")
        return 0

    with tempfile.TemporaryDirectory(prefix="brotli-enc-ref-") as tmp:
        arch = args.arch
        if arch is None and args.target and platform.system() == "Darwin":
            if args.target.startswith("x86_64"):
                arch = "x86_64"
            elif args.target.startswith("aarch64"):
                arch = "arm64"
        oracle = build_oracle(Path(tmp) / "brotli_enc_oracle", arch=arch, compiler=args.compiler)
        env = os.environ.copy()
        env["BROTLI_ENC_ORACLE_BIN"] = str(oracle)
        cmd = ["cargo", "test", "-p", "ferrisma-libjxl", "--test", "brotli_enc"]
        if args.release:
            cmd.append("--release")
        if args.target:
            cmd.extend(["--target", args.target])
        print(f"Running differential suite with oracle {oracle} (pin {PIN[:7]})...")
        subprocess.run(cmd, cwd=ROOT.parent.parent, env=env, check=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
