/* Supplemental allocation failure oracle; identical caller for the C and Rust archives.
 * Only codec object references are rewritten to these allocator observers.
 * The observer, caller, system runtime, and Rust unwind payload stay unhooked.
 *
 * Uses a mutex-protected open-addressed hash table so both single-threaded and
 * multi-threaded codec configurations (`g_threads > 1`, tiles, row-mt) are
 * observed without data races.
 */
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "aom/aom_decoder.h"
#include "aom/aom_encoder.h"
#include "aom/aomcx.h"
#include "aom/aomdx.h"

#define TABLE_CAPACITY 131072u
#define TABLE_MASK (TABLE_CAPACITY - 1u)

enum slot_state { SLOT_EMPTY = 0, SLOT_OCCUPIED = 1, SLOT_TOMBSTONE = 2 };
enum alloc_scope { SCOPE_ALL = 0, SCOPE_MAIN = 1, SCOPE_WORKER = 2 };

static struct {
  void *pointer;
  size_t bytes;
  unsigned char state;
} allocations[TABLE_CAPACITY];

static pthread_mutex_t observer_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_t main_thread;
static int observing = 0;
static int fault_scope = SCOPE_ALL;
static size_t calls, failure_point, failures, live, live_bytes, unknown_frees;
static size_t main_alloc_calls, thread_alloc_calls;

static size_t hash_pointer(const void *p) {
  uintptr_t x = (uintptr_t)p;
  x ^= x >> 16;
  x *= (uintptr_t)0x45d9f3bu;
  x ^= x >> 16;
  return (size_t)(x & TABLE_MASK);
}

static void remember_locked(void *p, size_t bytes) {
  if (!p) return;
  size_t index = hash_pointer(p);
  size_t first_tombstone = TABLE_CAPACITY;
  for (size_t probe = 0; probe < TABLE_CAPACITY; ++probe) {
    const unsigned char state = allocations[index].state;
    if (state == SLOT_EMPTY) {
      const size_t target = (first_tombstone != TABLE_CAPACITY) ? first_tombstone : index;
      allocations[target].pointer = p;
      allocations[target].bytes = bytes;
      allocations[target].state = SLOT_OCCUPIED;
      ++live;
      live_bytes += bytes;
      return;
    }
    if (state == SLOT_TOMBSTONE && first_tombstone == TABLE_CAPACITY) {
      first_tombstone = index;
    }
    index = (index + 1u) & TABLE_MASK;
  }
  abort();
}

static void forget_locked(void *p) {
  if (!p) return;
  size_t index = hash_pointer(p);
  for (size_t probe = 0; probe < TABLE_CAPACITY; ++probe) {
    const unsigned char state = allocations[index].state;
    if (state == SLOT_EMPTY) {
      ++unknown_frees;
      return;
    }
    if (state == SLOT_OCCUPIED && allocations[index].pointer == p) {
      --live;
      live_bytes -= allocations[index].bytes;
      allocations[index].pointer = NULL;
      allocations[index].bytes = 0;
      allocations[index].state = SLOT_TOMBSTONE;
      return;
    }
    index = (index + 1u) & TABLE_MASK;
  }
  ++unknown_frees;
}

static int should_fail_locked(void) {
  if (!observing) return 0;
  const int is_main = pthread_equal(pthread_self(), main_thread) != 0;
  if (is_main) ++main_alloc_calls;
  else ++thread_alloc_calls;
  if (fault_scope == SCOPE_MAIN && !is_main) return 0;
  if (fault_scope == SCOPE_WORKER && is_main) return 0;
  ++calls;
  if (failure_point && calls == failure_point) {
    ++failures;
    return 1;
  }
  return 0;
}

void *port_aom_malloc(size_t bytes) {
  pthread_mutex_lock(&observer_lock);
  if (should_fail_locked()) {
    pthread_mutex_unlock(&observer_lock);
    return NULL;
  }
  void *p = malloc(bytes);
  if (observing) remember_locked(p, bytes);
  pthread_mutex_unlock(&observer_lock);
  return p;
}

void *port_aom_calloc(size_t count, size_t bytes) {
  pthread_mutex_lock(&observer_lock);
  if (should_fail_locked()) {
    pthread_mutex_unlock(&observer_lock);
    return NULL;
  }
  void *p = calloc(count, bytes);
  if (observing) remember_locked(p, count * bytes);
  pthread_mutex_unlock(&observer_lock);
  return p;
}

void *port_aom_realloc(void *old, size_t bytes) {
  pthread_mutex_lock(&observer_lock);
  if (should_fail_locked()) {
    pthread_mutex_unlock(&observer_lock);
    return NULL;
  }
  void *p = realloc(old, bytes);
  if (observing && (p || bytes == 0)) {
    forget_locked(old);
    remember_locked(p, bytes);
  }
  pthread_mutex_unlock(&observer_lock);
  return p;
}

void port_aom_free(void *p) {
  pthread_mutex_lock(&observer_lock);
  if (observing) forget_locked(p);
  free(p);
  pthread_mutex_unlock(&observer_lock);
}

static void quote(const char *s) {
  putchar('"');
  for (; *s; ++s) {
    const unsigned char c = (unsigned char)*s;
    if (c == '"' || c == '\\') printf("\\%c", c);
    else if (c < 32) printf("\\u%04x", c);
    else putchar(c);
  }
  putchar('"');
}

static void fill_i420_pattern(unsigned char *samples, unsigned width, unsigned height,
                              unsigned frame_index) {
  const size_t y_size = (size_t)width * (size_t)height;
  const size_t uv_size = (size_t)(width / 2u) * (size_t)(height / 2u);
  for (size_t i = 0; i < y_size + 2u * uv_size; ++i) {
    samples[i] = (unsigned char)(i * 97u + i / 31u + frame_index * 53u);
  }
}

static int write_ivf_single_frame(const char *path, unsigned width, unsigned height,
                                  const unsigned char *data, size_t size) {
  FILE *file = fopen(path, "wb");
  if (!file) return -1;
  unsigned char header[44];
  memset(header, 0, sizeof(header));
  memcpy(header, "DKIF", 4);
  header[6] = 32;
  memcpy(header + 8, "AV01", 4);
  header[12] = (unsigned char)(width & 0xffu);
  header[13] = (unsigned char)((width >> 8) & 0xffu);
  header[14] = (unsigned char)(height & 0xffu);
  header[15] = (unsigned char)((height >> 8) & 0xffu);
  header[16] = 30;
  header[20] = 1;
  header[24] = 1;
  header[32] = (unsigned char)(size & 0xffu);
  header[33] = (unsigned char)((size >> 8) & 0xffu);
  header[34] = (unsigned char)((size >> 16) & 0xffu);
  header[35] = (unsigned char)((size >> 24) & 0xffu);
  int ok = (fwrite(header, 1, sizeof(header), file) == sizeof(header)) &&
           (fwrite(data, 1, size, file) == size);
  if (fclose(file) != 0) ok = 0;
  return ok ? 0 : -1;
}

static int generate_ivf_fixture(const char *path, unsigned width, unsigned height,
                                unsigned tile_cols_log2, unsigned tile_rows_log2) {
  aom_codec_enc_cfg_t config;
  if (aom_codec_enc_config_default(aom_codec_av1_cx(), &config, AOM_USAGE_ALL_INTRA)) return 2;
  config.g_w = width;
  config.g_h = height;
  config.g_threads = 1;
  config.g_lag_in_frames = 0;
  config.rc_end_usage = AOM_Q;
  aom_codec_ctx_t context;
  memset(&context, 0, sizeof(context));
  if (aom_codec_enc_init(&context, aom_codec_av1_cx(), &config, 0)) return 2;
  if (aom_codec_control(&context, AOME_SET_CPUUSED, 8)) return 2;
  if (tile_cols_log2 || tile_rows_log2) {
    if (aom_codec_control(&context, AV1E_SET_SUPERBLOCK_SIZE, AOM_SUPERBLOCK_SIZE_64X64)) return 2;
    if (aom_codec_control(&context, AV1E_SET_TILE_COLUMNS, tile_cols_log2)) return 2;
    if (aom_codec_control(&context, AV1E_SET_TILE_ROWS, tile_rows_log2)) return 2;
  }
  const size_t sample_bytes = (size_t)width * (size_t)height * 3u / 2u;
  unsigned char *samples = malloc(sample_bytes);
  if (!samples) return 2;
  fill_i420_pattern(samples, width, height, 0);
  aom_image_t image;
  if (!aom_img_wrap(&image, AOM_IMG_FMT_I420, width, height, 1, samples)) {
    free(samples);
    return 2;
  }
  if (aom_codec_encode(&context, &image, 0, 1, 0)) {
    aom_img_free(&image);
    free(samples);
    aom_codec_destroy(&context);
    return 2;
  }
  unsigned char *frame = NULL;
  size_t frame_size = 0;
  aom_codec_iter_t iter = NULL;
  const aom_codec_cx_pkt_t *pkt;
  while ((pkt = aom_codec_get_cx_data(&context, &iter)) != NULL) {
    if (pkt->kind == AOM_CODEC_CX_FRAME_PKT) {
      unsigned char *grown = realloc(frame, frame_size + pkt->data.frame.sz);
      if (!grown) {
        free(frame);
        aom_img_free(&image);
        free(samples);
        aom_codec_destroy(&context);
        return 2;
      }
      frame = grown;
      memcpy(frame + frame_size, pkt->data.frame.buf, pkt->data.frame.sz);
      frame_size += pkt->data.frame.sz;
    }
  }
  if (!frame_size) {
    if (!aom_codec_encode(&context, NULL, -1, 0, 0)) {
      iter = NULL;
      while ((pkt = aom_codec_get_cx_data(&context, &iter)) != NULL) {
        if (pkt->kind == AOM_CODEC_CX_FRAME_PKT) {
          unsigned char *grown = realloc(frame, frame_size + pkt->data.frame.sz);
          if (!grown) break;
          frame = grown;
          memcpy(frame + frame_size, pkt->data.frame.buf, pkt->data.frame.sz);
          frame_size += pkt->data.frame.sz;
        }
      }
    }
  }
  aom_img_free(&image);
  free(samples);
  aom_codec_destroy(&context);
  if (!frame_size) {
    free(frame);
    return 2;
  }
  int status = write_ivf_single_frame(path, width, height, frame, frame_size);
  free(frame);
  return status == 0 ? 0 : 2;
}

static int read_ivf_first_frame(const char *path, unsigned char **packet_out, size_t *bytes_out) {
  FILE *file = fopen(path, "rb");
  if (!file) return -1;
  unsigned char header[44];
  if (fread(header, 1, sizeof(header), file) != sizeof(header)) {
    fclose(file);
    return -1;
  }
  const size_t bytes = (size_t)header[32] | ((size_t)header[33] << 8) |
                       ((size_t)header[34] << 16) | ((size_t)header[35] << 24);
  unsigned char *packet = malloc(bytes);
  if (!packet || fread(packet, 1, bytes, file) != bytes) {
    free(packet);
    fclose(file);
    return -1;
  }
  fclose(file);
  *packet_out = packet;
  *bytes_out = bytes;
  return 0;
}

static int run_mt_encoder(aom_codec_ctx_t *context, unsigned usage, unsigned frames,
                          int tuning, int *control_out, int *operation_out) {
  aom_codec_enc_cfg_t config;
  if (aom_codec_enc_config_default(aom_codec_av1_cx(), &config, usage)) return -2;
  config.g_w = 128;
  config.g_h = 128;
  config.g_threads = 4;
  config.g_lag_in_frames = 0;
  config.rc_end_usage = AOM_Q;
  int init = aom_codec_enc_init(context, aom_codec_av1_cx(), &config, 0);
  if (!init) {
    int control = aom_codec_control(context, AOME_SET_CPUUSED, 8);
    if (!control) control = aom_codec_control(context, AV1E_SET_SUPERBLOCK_SIZE,
                                              AOM_SUPERBLOCK_SIZE_64X64);
    if (!control) control = aom_codec_control(context, AV1E_SET_TILE_COLUMNS, 1u);
    if (!control) control = aom_codec_control(context, AV1E_SET_TILE_ROWS, 1u);
    if (!control) control = aom_codec_control(context, AV1E_SET_ROW_MT, 1u);
    if (!control && tuning >= 0) {
      control = aom_codec_control(context, AOME_SET_TUNING, tuning);
    }
    *control_out = control;
    if (!control) {
      unsigned char samples[128 * 128 * 3 / 2];
      aom_image_t image;
      int operation = 0;
      for (unsigned frame_idx = 0; frame_idx < frames && !operation; ++frame_idx) {
        fill_i420_pattern(samples, 128, 128, frame_idx);
        if (!aom_img_wrap(&image, AOM_IMG_FMT_I420, 128, 128, 1, samples)) return -2;
        operation = aom_codec_encode(context, &image, (aom_codec_pts_t)frame_idx, 1, 0);
        aom_img_free(&image);
      }
      if (!operation) {
        operation = aom_codec_encode(context, NULL, -1, 0, 0);
      }
      *operation_out = operation;
    }
  }
  return init;
}

int main(int argc, char **argv) {
  if (argc != 4 && argc != 5) return 2;
  main_thread = pthread_self();
  const char *mode = argv[1];
  if (strcmp(mode, "generate-single") == 0) {
    return generate_ivf_fixture(argv[3], 32, 32, 0, 0);
  }
  if (strcmp(mode, "generate-mt") == 0) {
    return generate_ivf_fixture(argv[3], 128, 128, 1, 1);
  }
  if (argc == 5) {
    if (strcmp(argv[4], "all") == 0) fault_scope = SCOPE_ALL;
    else if (strcmp(argv[4], "main") == 0) fault_scope = SCOPE_MAIN;
    else if (strcmp(argv[4], "worker") == 0) fault_scope = SCOPE_WORKER;
    else return 2;
  }
  failure_point = (size_t)strtoull(argv[2], NULL, 10);
  aom_codec_ctx_t context;
  memset(&context, 0, sizeof(context));
  int init, control = -1, operation = -1, destroy = -1;
  char detail[2048] = { 0 };
  observing = 1;
  if (strcmp(mode, "encoder") == 0) {
    aom_codec_enc_cfg_t config;
    if (aom_codec_enc_config_default(aom_codec_av1_cx(), &config,
                                     AOM_USAGE_ALL_INTRA)) return 2;
    config.g_w = config.g_h = 32;
    config.g_threads = 1;
    config.g_lag_in_frames = 0;
    config.rc_end_usage = AOM_Q;
    init = aom_codec_enc_init(&context, aom_codec_av1_cx(), &config, 0);
    if (!init) {
      control = aom_codec_control(&context, AOME_SET_CPUUSED, 8);
      unsigned char samples[32 * 32 * 3 / 2];
      for (size_t i = 0; i < sizeof(samples); ++i) samples[i] = (unsigned char)(i * 97 + i / 31);
      aom_image_t image;
      if (!aom_img_wrap(&image, AOM_IMG_FMT_I420, 32, 32, 1, samples)) return 2;
      if (!control) operation = aom_codec_encode(&context, &image, 0, 1, 0);
      aom_img_free(&image);
    }
  } else if (strcmp(mode, "decoder") == 0) {
    unsigned char *packet = NULL;
    size_t bytes = 0;
    if (read_ivf_first_frame(argv[3], &packet, &bytes) != 0) return 2;
    const aom_codec_dec_cfg_t config = { 1, 0, 0, 1 };
    init = aom_codec_dec_init(&context, aom_codec_av1_dx(), &config, 0);
    if (!init) operation = aom_codec_decode(&context, packet, bytes, NULL);
    free(packet);
  } else if (strcmp(mode, "mt-encoder") == 0) {
    init = run_mt_encoder(&context, AOM_USAGE_ALL_INTRA, 1, -1, &control, &operation);
    if (init == -2) return 2;
  } else if (strcmp(mode, "mt-inter-encoder") == 0) {
    init = run_mt_encoder(&context, AOM_USAGE_REALTIME, 2, -1, &control, &operation);
    if (init == -2) return 2;
  } else if (strcmp(mode, "tune-iq-mt-encoder") == 0) {
    init = run_mt_encoder(&context, AOM_USAGE_ALL_INTRA, 1, AOM_TUNE_IQ, &control, &operation);
    if (init == -2) return 2;
  } else if (strcmp(mode, "mt-decoder") == 0) {
    unsigned char *packet = NULL;
    size_t bytes = 0;
    if (read_ivf_first_frame(argv[3], &packet, &bytes) != 0) return 2;
    const aom_codec_dec_cfg_t config = { 4, 0, 0, 1 };
    init = aom_codec_dec_init(&context, aom_codec_av1_dx(), &config, 0);
    if (!init) {
      control = aom_codec_control(&context, AV1D_SET_ROW_MT, 1u);
      if (!control) {
        operation = aom_codec_decode(&context, packet, bytes, NULL);
        if (!operation) {
          aom_codec_iter_t iter = NULL;
          (void)aom_codec_get_frame(&context, &iter);
        }
      }
    }
    free(packet);
  } else return 2;
  const char *error = aom_codec_error_detail(&context);
  if (error) snprintf(detail, sizeof(detail), "%s", error);
  /* Failed init already destroys partial private state in the original API. */
  if (!init) destroy = aom_codec_destroy(&context);
  observing = 0;
  printf("{\"init\":%d,\"control\":%d,\"operation\":%d,\"destroy\":%d,\"calls\":%zu,"
         "\"failures\":%zu,\"live\":%zu,\"live_bytes\":%zu,\"unknown_frees\":%zu,"
         "\"main_alloc_calls\":%zu,\"thread_alloc_calls\":%zu,\"detail\":",
         init, control, operation, destroy, calls, failures, live, live_bytes,
         unknown_frees, main_alloc_calls, thread_alloc_calls);
  quote(detail);
  puts("}");
  return 0;
}
