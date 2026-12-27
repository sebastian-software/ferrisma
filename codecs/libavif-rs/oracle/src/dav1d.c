// The original dav1d for `av1.rs`, with simple functions around its structures.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "dav1d/dav1d.h"

void dav1d_set_cpu_flags_mask(unsigned mask);

typedef struct {
    int threads, frame_delay, apply_grain, operating_point, all_layers;
    unsigned frame_size_limit;
    int strict, invisible_frames;
    unsigned inloop_filters, frame_type;
    void (*log)(void *cookie, const char *message);
    void *cookie;
} OracleSettings;

typedef struct {
    Dav1dContext *context;
    void (*log)(void *cookie, const char *message);
    void *cookie;
} OracleDecoder;

typedef struct {
    int width, height, layout, depth;
    int64_t timestamp, duration, offset;
    size_t size;
    const void *planes[3];
    ptrdiff_t strides[2];
    const void *sequence, *frame, *light, *mastering;
    size_t t35_count;
} OraclePicture;

static void write_log(void *cookie, const char *format, va_list arguments) {
    const OracleDecoder *decoder = cookie;
    char message[256] = "";
    vsnprintf(message, sizeof(message), format, arguments);
    decoder->log(decoder->cookie, message);
}

OracleDecoder *oracle_dav1d_open(const OracleSettings *from, int *result) {
    OracleDecoder *decoder = malloc(sizeof(*decoder));
    if (!decoder) abort();
    decoder->context = NULL;
    decoder->log = from->log;
    decoder->cookie = from->cookie;
    Dav1dSettings settings;
    dav1d_default_settings(&settings);
    settings.n_threads = from->threads;
    settings.max_frame_delay = from->frame_delay;
    settings.apply_grain = from->apply_grain;
    settings.operating_point = from->operating_point;
    settings.all_layers = from->all_layers;
    settings.frame_size_limit = from->frame_size_limit;
    settings.strict_std_compliance = from->strict;
    settings.output_invisible_frames = from->invisible_frames;
    settings.inloop_filters = from->inloop_filters;
    settings.decode_frame_type = from->frame_type;
    settings.logger.callback = write_log;
    settings.logger.cookie = decoder;
    *result = dav1d_open(&decoder->context, &settings);
    return decoder;
}

void oracle_dav1d_close(OracleDecoder *decoder) {
    if (decoder->context) dav1d_close(&decoder->context);
    free(decoder);
}

int oracle_dav1d_send(OracleDecoder *decoder, const uint8_t *bytes, size_t size, int64_t timestamp) {
    Dav1dData data = { 0 };
    uint8_t *copy = dav1d_data_create(&data, size);
    if (!copy) abort();
    memcpy(copy, bytes, size);
    data.m.timestamp = timestamp;
    const int result = dav1d_send_data(decoder->context, &data);
    // Without an effect if the decoder has taken the data.
    dav1d_data_unref(&data);
    return result;
}

// The picture stays valid until `oracle_dav1d_release`.
int oracle_dav1d_picture(OracleDecoder *decoder, Dav1dPicture **out, OraclePicture *view) {
    Dav1dPicture *picture = calloc(1, sizeof(*picture));
    if (!picture) abort();
    const int result = dav1d_get_picture(decoder->context, picture);
    if (result) {
        free(picture);
        return result;
    }
    *view = (OraclePicture) {
        .width = picture->p.w,
        .height = picture->p.h,
        .layout = picture->p.layout,
        .depth = picture->p.bpc,
        .timestamp = picture->m.timestamp,
        .duration = picture->m.duration,
        .offset = picture->m.offset,
        .size = picture->m.size,
        .planes = { picture->data[0], picture->data[1], picture->data[2] },
        .strides = { picture->stride[0], picture->stride[1] },
        .sequence = picture->seq_hdr,
        .frame = picture->frame_hdr,
        .light = picture->content_light,
        .mastering = picture->mastering_display,
        .t35_count = picture->n_itut_t35,
    };
    *out = picture;
    return 0;
}

const uint8_t *oracle_dav1d_t35(const Dav1dPicture *picture, size_t index, uint8_t country[2], size_t *size) {
    const Dav1dITUTT35 *const t35 = &picture->itut_t35[index];
    country[0] = t35->country_code;
    country[1] = t35->country_code_extension_byte;
    *size = t35->payload_size;
    return t35->payload;
}

void oracle_dav1d_release(Dav1dPicture *picture) {
    dav1d_picture_unref(picture);
    free(picture);
}

void oracle_dav1d_flush(OracleDecoder *decoder) {
    dav1d_flush(decoder->context);
}

unsigned oracle_dav1d_events(OracleDecoder *decoder) {
    enum Dav1dEventFlags flags;
    if (dav1d_get_event_flags(decoder->context, &flags)) abort();
    return flags;
}

int64_t oracle_dav1d_error_timestamp(OracleDecoder *decoder) {
    Dav1dDataProps properties = { 0 };
    if (dav1d_get_decode_error_data_props(decoder->context, &properties)) abort();
    const int64_t timestamp = properties.timestamp;
    dav1d_data_props_unref(&properties);
    return timestamp;
}

int oracle_dav1d_parse_sequence(void *out, const uint8_t *bytes, size_t size) {
    return dav1d_parse_sequence_header(out, bytes, size);
}

// The sizes of the headers that Rust reads with the structures of the port.
void oracle_dav1d_sizes(size_t sizes[4]) {
    sizes[0] = sizeof(Dav1dSequenceHeader);
    sizes[1] = sizeof(Dav1dFrameHeader);
    sizes[2] = sizeof(Dav1dContentLightLevel);
    sizes[3] = sizeof(Dav1dMasteringDisplay);
}
