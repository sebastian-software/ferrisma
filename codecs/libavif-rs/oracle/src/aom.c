// The original libaom for `aom.rs`, with simple functions around its structures.
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "aom/aom_codec.h"
#include "aom/aom_decoder.h"
#include "aom/aom_encoder.h"
#include "aom/aom_image.h"
#include "aom/aomcx.h"
#include "aom/aomdx.h"

#if !defined(ORACLE_AOM_SIMD) && !defined(_WIN32)
// The default oracle builds portable C libaom without SIMD. Upstream libaom's
// own SIMD kernels differ from its scalar C on some paths, so keep the port on
// scalar unless the caller passed ORACLE_AOM or a non-empty AOM_SIMD_CAPS*
// value (ADR-0041: scalar vs scalar, SIMD vs SIMD). libaom treats empty env
// strings as unset, so overwrite an empty AOM_SIMD_CAPS_MASK with "0".
__attribute__((constructor))
static void oracle_aom_default_scalar(void) {
    const char *caps = getenv("AOM_SIMD_CAPS");
    const char *mask = getenv("AOM_SIMD_CAPS_MASK");
    if ((!caps || caps[0] == '\0') && (!mask || mask[0] == '\0')) {
        if (setenv("AOM_SIMD_CAPS_MASK", "0", 1) != 0) {
            abort();
        }
    }
}
#endif

void oracle_aom_link(void) {}

typedef struct {
    int kind;
    int64_t pts;
    uint64_t duration;
    uint32_t flags;
    int partition_id;
    size_t vis_frame_size;
    const uint8_t *buf;
    size_t sz;
} OracleAomPacket;

typedef struct {
    uint32_t fmt;
    uint32_t d_w;
    uint32_t d_h;
    uint32_t bit_depth;
    int monochrome;
    uint32_t x_chroma_shift;
    uint32_t y_chroma_shift;
    uint32_t cp;
    uint32_t tc;
    uint32_t mc;
    uint32_t range;
    uint32_t csp;
    int spatial_id;
    int temporal_id;
    const uint8_t *planes[3];
    int stride[3];
    size_t num_metadata;
    const aom_image_t *img;
} OracleAomImage;

int oracle_aom_version(void) {
    return aom_codec_version();
}

const char *oracle_aom_version_str(void) {
    return aom_codec_version_str();
}

const char *oracle_aom_err_to_string(int err) {
    return aom_codec_err_to_string((aom_codec_err_t)err);
}

void oracle_aom_entry_points(uintptr_t out[4]) {
    out[0] = (uintptr_t)&aom_codec_version;
    out[1] = (uintptr_t)&aom_codec_av1_cx;
    out[2] = (uintptr_t)&aom_codec_av1_dx;
    out[3] = (uintptr_t)&aom_codec_encode;
}

void oracle_aom_sizes(size_t sizes[6]) {
    sizes[0] = sizeof(aom_codec_enc_cfg_t);
    sizes[1] = sizeof(aom_codec_dec_cfg_t);
    sizes[2] = sizeof(aom_image_t);
    sizes[3] = sizeof(aom_codec_stream_info_t);
    sizes[4] = sizeof(aom_codec_cx_pkt_t);
    sizes[5] = sizeof(aom_codec_ctx_t);
}

int oracle_aom_enc_config_default(unsigned usage, aom_codec_enc_cfg_t *cfg) {
    return (int)aom_codec_enc_config_default(aom_codec_av1_cx(), cfg, usage);
}

aom_codec_ctx_t *oracle_aom_enc_init(
    const aom_codec_enc_cfg_t *cfg,
    aom_codec_flags_t flags,
    int *err_out
) {
    aom_codec_ctx_t *ctx = calloc(1, sizeof(*ctx));
    if (!ctx) abort();
    const aom_codec_err_t err = aom_codec_enc_init(ctx, aom_codec_av1_cx(), cfg, flags);
    *err_out = (int)err;
    if (err != AOM_CODEC_OK) {
        free(ctx);
        return NULL;
    }
    return ctx;
}

int oracle_aom_enc_config_set(aom_codec_ctx_t *ctx, const aom_codec_enc_cfg_t *cfg) {
    return (int)aom_codec_enc_config_set(ctx, cfg);
}

int oracle_aom_control_int(aom_codec_ctx_t *ctx, int ctrl_id, int value) {
    return (int)aom_codec_control(ctx, ctrl_id, value);
}

int oracle_aom_control_uint(aom_codec_ctx_t *ctx, int ctrl_id, unsigned value) {
    return (int)aom_codec_control(ctx, ctrl_id, value);
}

int oracle_aom_set_option(aom_codec_ctx_t *ctx, const char *name, const char *value) {
    return (int)aom_codec_set_option(ctx, name, value);
}

int oracle_aom_encode(
    aom_codec_ctx_t *ctx,
    const aom_image_t *img,
    int64_t pts,
    uint64_t duration,
    uint32_t flags
) {
    return (int)aom_codec_encode(ctx, img, (aom_codec_pts_t)pts, (unsigned long)duration, flags);
}

int oracle_aom_get_cx_data(aom_codec_ctx_t *ctx, aom_codec_iter_t *iter, OracleAomPacket *out) {
    const aom_codec_cx_pkt_t *pkt = aom_codec_get_cx_data(ctx, iter);
    if (!pkt) return 0;
    memset(out, 0, sizeof(*out));
    out->kind = (int)pkt->kind;
    if (pkt->kind == AOM_CODEC_CX_FRAME_PKT) {
        out->pts = (int64_t)pkt->data.frame.pts;
        out->duration = (uint64_t)pkt->data.frame.duration;
        out->flags = pkt->data.frame.flags;
        out->partition_id = pkt->data.frame.partition_id;
        out->vis_frame_size = pkt->data.frame.vis_frame_size;
        out->buf = (const uint8_t *)pkt->data.frame.buf;
        out->sz = pkt->data.frame.sz;
    }
    return 1;
}

int oracle_aom_peek_stream_info(
    const uint8_t *data,
    size_t size,
    aom_codec_stream_info_t *si
) {
    return (int)aom_codec_peek_stream_info(aom_codec_av1_dx(), data, size, si);
}

aom_codec_ctx_t *oracle_aom_dec_init(
    const aom_codec_dec_cfg_t *cfg,
    aom_codec_flags_t flags,
    int *err_out
) {
    aom_codec_ctx_t *ctx = calloc(1, sizeof(*ctx));
    if (!ctx) abort();
    const aom_codec_err_t err = aom_codec_dec_init(ctx, aom_codec_av1_dx(), cfg, flags);
    *err_out = (int)err;
    if (err != AOM_CODEC_OK) {
        free(ctx);
        return NULL;
    }
    return ctx;
}

int oracle_aom_decode(aom_codec_ctx_t *ctx, const uint8_t *data, size_t size) {
    return (int)aom_codec_decode(ctx, data, size, NULL);
}

int oracle_aom_get_frame(aom_codec_ctx_t *ctx, aom_codec_iter_t *iter, OracleAomImage *out) {
    const aom_image_t *img = aom_codec_get_frame(ctx, iter);
    if (!img) return 0;
    *out = (OracleAomImage) {
        .fmt = (uint32_t)img->fmt,
        .d_w = img->d_w,
        .d_h = img->d_h,
        .bit_depth = img->bit_depth,
        .monochrome = img->monochrome,
        .x_chroma_shift = img->x_chroma_shift,
        .y_chroma_shift = img->y_chroma_shift,
        .cp = (uint32_t)img->cp,
        .tc = (uint32_t)img->tc,
        .mc = (uint32_t)img->mc,
        .range = (uint32_t)img->range,
        .csp = (uint32_t)img->csp,
        .spatial_id = img->spatial_id,
        .temporal_id = img->temporal_id,
        .planes = { img->planes[0], img->planes[1], img->planes[2] },
        .stride = { img->stride[0], img->stride[1], img->stride[2] },
        .num_metadata = aom_img_num_metadata(img),
        .img = img,
    };
    return 1;
}

const uint8_t *oracle_aom_img_metadata(
    const aom_image_t *img,
    size_t index,
    uint32_t *type_out,
    size_t *sz_out
) {
    const aom_metadata_t *meta = aom_img_get_metadata(img, index);
    if (!meta) return NULL;
    *type_out = meta->type;
    *sz_out = meta->sz;
    return meta->payload;
}

int oracle_aom_get_stream_info(aom_codec_ctx_t *ctx, aom_codec_stream_info_t *si) {
    return (int)aom_codec_get_stream_info(ctx, si);
}

const char *oracle_aom_error(const aom_codec_ctx_t *ctx) {
    return aom_codec_error(ctx);
}

const char *oracle_aom_error_detail(const aom_codec_ctx_t *ctx) {
    return aom_codec_error_detail(ctx);
}

int oracle_aom_destroy(aom_codec_ctx_t *ctx) {
    const aom_codec_err_t err = aom_codec_destroy(ctx);
    free(ctx);
    return (int)err;
}
