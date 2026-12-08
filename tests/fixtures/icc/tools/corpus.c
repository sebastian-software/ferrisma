// Independent LittleCMS oracle for the multi-photograph ICC / Display P3 corpus
// (issue #211). Mirrors `photo.c`: LittleCMS 2.20, relative colorimetric intent,
// floating-point RGB, no black-point compensation, no cache, and a linear-light
// sRGB destination (sRGB primaries, D65, gamma 1.0).
//
// Build:
//   cc -O2 tests/fixtures/icc/tools/corpus.c -o /tmp/ferrisma-icc-corpus $(pkg-config --cflags --libs lcms2)
// Run from the repository root after extracting the JPEGs' embedded profiles to
// the directory passed as argv[1]:
//   out=$(mktemp -d)
//   magick codecs/libavif-rs/upstream/libavif/tests/data/apple_gainmap_new.jpg "icc:$out/apple-p3.icc"
//   magick codecs/libavif-rs/upstream/libavif/tests/data/seine_sdr_gainmap_srgb.jpg "icc:$out/seine-srgb-v2.icc"
//   magick codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg "icc:$out/dog-srgb.icc"
//   /tmp/ferrisma-icc-corpus "$out"
#include <lcms2.h>
#include <stdio.h>
#include <stdlib.h>

#define WIDTH 48
#define HEIGHT 32
#define SAMPLES (WIDTH * HEIGHT * 3)

static unsigned char rgb8[SAMPLES];
static float input[SAMPLES];
static float output[SAMPLES];

static void read_all(const char *path, void *data, size_t size) {
    FILE *file = fopen(path, "rb");
    if (!file || fread(data, 1, size, file) != size || fclose(file)) {
        fprintf(stderr, "failed to read %s\n", path);
        exit(1);
    }
}

static void convert(const char *rgb_path, const char *profile_path, cmsHPROFILE linear_srgb,
                    const char *out_path) {
    read_all(rgb_path, rgb8, sizeof(rgb8));
    for (size_t i = 0; i < SAMPLES; ++i) {
        input[i] = rgb8[i] / 255.0f;
    }
    cmsHPROFILE source = cmsOpenProfileFromFile(profile_path, "r");
    if (!source) {
        fprintf(stderr, "failed to open profile %s\n", profile_path);
        exit(1);
    }
    cmsHTRANSFORM transform = cmsCreateTransform(
        source, TYPE_RGB_FLT, linear_srgb, TYPE_RGB_FLT,
        INTENT_RELATIVE_COLORIMETRIC, cmsFLAGS_NOCACHE);
    if (!transform) {
        fprintf(stderr, "failed to create transform for %s\n", profile_path);
        exit(1);
    }
    cmsDoTransform(transform, input, output, WIDTH * HEIGHT);
    FILE *file = fopen(out_path, "wb");
    if (!file || fwrite(output, sizeof(float), SAMPLES, file) != SAMPLES || fclose(file)) {
        fprintf(stderr, "failed to write %s\n", out_path);
        exit(1);
    }
    cmsDeleteTransform(transform);
    cmsCloseProfile(source);
}

int main(int argc, char **argv) {
    if (argc != 2) {
        fprintf(stderr, "usage: %s <extracted-profiles-dir>\n", argv[0]);
        return 1;
    }
    char apple_icc[512], seine_icc[512], dog_icc[512];
    snprintf(apple_icc, sizeof(apple_icc), "%s/apple-p3.icc", argv[1]);
    snprintf(seine_icc, sizeof(seine_icc), "%s/seine-srgb-v2.icc", argv[1]);
    snprintf(dog_icc, sizeof(dog_icc), "%s/dog-srgb.icc", argv[1]);

    cmsCIExyY white = {0.3127, 0.3290, 1.0};
    cmsCIExyYTRIPLE srgb = {{0.64, 0.33, 1.0}, {0.30, 0.60, 1.0}, {0.15, 0.06, 1.0}};
    cmsToneCurve *curve = cmsBuildGamma(NULL, 1.0);
    cmsToneCurve *curves[3] = {curve, curve, curve};
    cmsHPROFILE linear_srgb = cmsCreateRGBProfile(&white, &srgb, curves);
    cmsFreeToneCurve(curve);
    if (!linear_srgb) return 1;

    // 1. Native embedded profiles of the three additional photographs.
    convert("tests/fixtures/icc/apple-crop.rgb", apple_icc, linear_srgb,
            "tests/fixtures/icc/apple-crop-native-p3.f32");
    convert("tests/fixtures/icc/seine-crop.rgb", seine_icc, linear_srgb,
            "tests/fixtures/icc/seine-crop-srgb-v2.f32");
    convert("tests/fixtures/icc/dog-crop.rgb", dog_icc, linear_srgb,
            "tests/fixtures/icc/dog-crop-srgb-icc.f32");

    // 2. Wide-gamut DisplayP3-v4.icc across all three crops (cross-format corpus).
    convert("tests/fixtures/icc/apple-crop.rgb", "tests/fixtures/icc/DisplayP3-v4.icc",
            linear_srgb, "tests/fixtures/icc/apple-crop-as-p3.f32");
    convert("tests/fixtures/icc/seine-crop.rgb", "tests/fixtures/icc/DisplayP3-v4.icc",
            linear_srgb, "tests/fixtures/icc/seine-crop-as-p3.f32");
    convert("tests/fixtures/icc/dog-crop.rgb", "tests/fixtures/icc/DisplayP3-v4.icc",
            linear_srgb, "tests/fixtures/icc/dog-crop-as-p3.f32");

    // 3. Real mft2 LUT16 Adobe RGB profile on the apple photograph crop.
    convert("tests/fixtures/icc/apple-crop.rgb", "tests/fixtures/icc/adobe-rgb-lut16.icc",
            linear_srgb, "tests/fixtures/icc/apple-crop-adobe-lut16.f32");

    cmsCloseProfile(linear_srgb);
    return 0;
}
