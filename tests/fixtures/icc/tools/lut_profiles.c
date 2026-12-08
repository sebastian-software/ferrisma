// Generate compact real LUT-based ICC fixtures (mft2 LUT16) and print
// independent LittleCMS linear-sRGB oracle values (issue #211).
//
// Build: cc -O2 tests/fixtures/icc/tools/lut_profiles.c -o /tmp/ferrisma-icc-lut $(pkg-config --cflags --libs lcms2)
// Run from the repository root: /tmp/ferrisma-icc-lut
//
// Outputs:
// - tests/fixtures/icc/adobe-rgb-lut16.icc: ICC v2 mft2 (LUT16) monitor profile
//   with A2B1 (Adobe RGB 1998 -> D50 XYZ, gamma 2.19921875 input curves; all
//   nine D50 colorant entries are positive so the 2x2x2 u1Fixed15 CLUT is
//   strictly affine without unsigned clamping) and a distinct A2B0 perceptual
//   table (scaled to 0.7x XYZ) so relative colorimetric vs perceptual intent
//   selection is observable.
// - tests/fixtures/icc/cmyk-lut16.icc: compact ICC v2 mft2 CMYK -> XYZ profile
//   for fail-closed IccColorSpaceMismatch testing.
// - tests/fixtures/icc/devicelink-lut16.icc: compact ICC v2 DeviceLink (link)
//   RGB -> RGB LUT profile for fail-closed unsupported profile-class testing.
#include <lcms2.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static const unsigned char samples_u8[][3] = {
    {255, 0, 0},
    {0, 255, 0},
    {0, 0, 255},
    {51, 153, 230},
    {128, 128, 128},
    {204, 64, 38},
    {255, 255, 255},
};

static void pin_header_date(const char *path) {
    // Pin wall-clock creation time to 2026-11-10 for byte-for-byte regeneration.
    const unsigned char created[12] = {0x07, 0xea, 0x00, 0x0b, 0x00, 0x0a,
                                       0x00, 0x00, 0x00, 0x00, 0x00, 0x00};
    FILE *file = fopen(path, "r+b");
    if (!file || fseek(file, 24, SEEK_SET) ||
        fwrite(created, 1, sizeof(created), file) != sizeof(created) ||
        fclose(file)) {
        fprintf(stderr, "failed to pin date in %s\n", path);
        exit(1);
    }
}

static void set_mluc(cmsHPROFILE p, cmsTagSignature sig, const char *text) {
    cmsMLU *mlu = cmsMLUalloc(NULL, 1);
    if (!mlu || !cmsMLUsetASCII(mlu, "en", "US", text) || !cmsWriteTag(p, sig, mlu)) {
        fprintf(stderr, "failed to write tag\n");
        exit(1);
    }
    cmsMLUfree(mlu);
}

// Build an mft2 (LUT16) pipeline mapping RGB -> D50 XYZ with 256-entry Adobe
// RGB (1998) gamma-2.19921875 input curves and a 2x2x2 CLUT built from the
// D50-adapted Adobe RGB (1998) matrix scaled by `scale`.
static cmsPipeline *build_adobe_lut16(double scale) {
    // D50-adapted Adobe RGB (1998) colorant columns (Bradford from D65):
    // matches AdobeCompat-v2.icc; every entry is strictly positive.
    const double m[3][3] = {
        {0.609741, 0.205276, 0.149185},
        {0.311111, 0.625671, 0.063217},
        {0.019470, 0.060867, 0.744568},
    };
    cmsPipeline *lut = cmsPipelineAlloc(NULL, 3, 3);
    if (!lut) exit(1);

    cmsUInt16Number curve_vals[256];
    for (int i = 0; i < 256; ++i) {
        double v = pow(i / 255.0, 2.19921875);
        long q = lround(v * 65535.0);
        if (q < 0) q = 0;
        if (q > 65535) q = 65535;
        curve_vals[i] = (cmsUInt16Number)q;
    }
    cmsToneCurve *c = cmsBuildTabulatedToneCurve16(NULL, 256, curve_vals);
    cmsToneCurve *in_curves[3] = {c, c, c};
    cmsStage *in_stage = cmsStageAllocToneCurves(NULL, 3, in_curves);
    cmsFreeToneCurve(c);

    // 2x2x2 CLUT in XYZ u1Fixed15 (1.0 == 32768.0).
    cmsUInt16Number clut[8 * 3];
    int idx = 0;
    for (int r = 0; r < 2; ++r) {
        for (int g = 0; g < 2; ++g) {
            for (int b = 0; b < 2; ++b) {
                for (int row = 0; row < 3; ++row) {
                    double xyz = (m[row][0] * r + m[row][1] * g + m[row][2] * b) * scale;
                    long q = lround(xyz * 32768.0);
                    if (q < 0) q = 0;
                    if (q > 65535) q = 65535;
                    clut[idx++] = (cmsUInt16Number)q;
                }
            }
        }
    }
    cmsStage *clut_stage = cmsStageAllocCLut16bit(NULL, 2, 3, 3, clut);

    cmsUInt16Number id_vals[2] = {0, 65535};
    cmsToneCurve *id = cmsBuildTabulatedToneCurve16(NULL, 2, id_vals);
    cmsToneCurve *out_curves[3] = {id, id, id};
    cmsStage *out_stage = cmsStageAllocToneCurves(NULL, 3, out_curves);
    cmsFreeToneCurve(id);

    if (!cmsPipelineInsertStage(lut, cmsAT_END, in_stage) ||
        !cmsPipelineInsertStage(lut, cmsAT_END, clut_stage) ||
        !cmsPipelineInsertStage(lut, cmsAT_END, out_stage)) {
        fprintf(stderr, "failed to insert LUT16 stages\n");
        exit(1);
    }
    return lut;
}

static void generate_adobe_rgb_lut16(void) {
    cmsHPROFILE p = cmsCreateProfilePlaceholder(NULL);
    if (!p) exit(1);
    cmsSetProfileVersion(p, 2.4);
    cmsSetDeviceClass(p, cmsSigDisplayClass);
    cmsSetColorSpace(p, cmsSigRgbData);
    cmsSetPCS(p, cmsSigXYZData);
    cmsSetHeaderRenderingIntent(p, INTENT_PERCEPTUAL);

    cmsCIEXYZ d50 = {0.9642, 1.0, 0.8249};
    if (!cmsWriteTag(p, cmsSigMediaWhitePointTag, &d50)) exit(1);
    set_mluc(p, cmsSigProfileDescriptionTag, "Adobe RGB 1998 LUT16 (Ferrisma fixture)");
    set_mluc(p, cmsSigCopyrightTag, "CC0");

    cmsPipeline *a2b0 = build_adobe_lut16(0.7);
    cmsPipeline *a2b1 = build_adobe_lut16(1.0);
    if (!cmsWriteTag(p, cmsSigAToB0Tag, a2b0) || !cmsWriteTag(p, cmsSigAToB1Tag, a2b1)) {
        fprintf(stderr, "failed to write A2B0/A2B1\n");
        exit(1);
    }
    cmsPipelineFree(a2b0);
    cmsPipelineFree(a2b1);

    const char *path = "tests/fixtures/icc/adobe-rgb-lut16.icc";
    if (!cmsSaveProfileToFile(p, path)) exit(1);
    cmsCloseProfile(p);
    pin_header_date(path);
}

static void generate_cmyk_lut16(void) {
    cmsHPROFILE p = cmsCreateProfilePlaceholder(NULL);
    if (!p) exit(1);
    cmsSetProfileVersion(p, 2.4);
    cmsSetDeviceClass(p, cmsSigOutputClass);
    cmsSetColorSpace(p, cmsSigCmykData);
    cmsSetPCS(p, cmsSigXYZData);
    cmsSetHeaderRenderingIntent(p, INTENT_RELATIVE_COLORIMETRIC);

    cmsCIEXYZ d50 = {0.9642, 1.0, 0.8249};
    if (!cmsWriteTag(p, cmsSigMediaWhitePointTag, &d50)) exit(1);
    set_mluc(p, cmsSigProfileDescriptionTag, "CMYK LUT16 (Ferrisma refusal fixture)");
    set_mluc(p, cmsSigCopyrightTag, "CC0");

    cmsPipeline *lut = cmsPipelineAlloc(NULL, 4, 3);
    cmsUInt16Number id_vals[2] = {0, 65535};
    cmsToneCurve *id = cmsBuildTabulatedToneCurve16(NULL, 2, id_vals);
    cmsToneCurve *in_curves[4] = {id, id, id, id};
    cmsToneCurve *out_curves[3] = {id, id, id};
    cmsStage *in_stage = cmsStageAllocToneCurves(NULL, 4, in_curves);
    cmsUInt16Number clut[16 * 3];
    int idx = 0;
    for (int c = 0; c < 2; ++c) {
        for (int m = 0; m < 2; ++m) {
            for (int y = 0; y < 2; ++y) {
                for (int k = 0; k < 2; ++k) {
                    double r = (1.0 - c) * (1.0 - k);
                    double g = (1.0 - m) * (1.0 - k);
                    double b = (1.0 - y) * (1.0 - k);
                    double X = 0.4360747 * r + 0.3850649 * g + 0.1430804 * b;
                    double Y = 0.2225045 * r + 0.7168786 * g + 0.0606169 * b;
                    double Z = 0.0139322 * r + 0.0971045 * g + 0.7141733 * b;
                    clut[idx++] = (cmsUInt16Number)lround(X * 32768.0);
                    clut[idx++] = (cmsUInt16Number)lround(Y * 32768.0);
                    clut[idx++] = (cmsUInt16Number)lround(Z * 32768.0);
                }
            }
        }
    }
    cmsStage *clut_stage = cmsStageAllocCLut16bit(NULL, 2, 4, 3, clut);
    cmsStage *out_stage = cmsStageAllocToneCurves(NULL, 3, out_curves);
    cmsFreeToneCurve(id);
    if (!cmsPipelineInsertStage(lut, cmsAT_END, in_stage) ||
        !cmsPipelineInsertStage(lut, cmsAT_END, clut_stage) ||
        !cmsPipelineInsertStage(lut, cmsAT_END, out_stage) ||
        !cmsWriteTag(p, cmsSigAToB0Tag, lut) ||
        !cmsWriteTag(p, cmsSigAToB1Tag, lut)) {
        exit(1);
    }
    cmsPipelineFree(lut);

    const char *path = "tests/fixtures/icc/cmyk-lut16.icc";
    if (!cmsSaveProfileToFile(p, path)) exit(1);
    cmsCloseProfile(p);
    pin_header_date(path);
}

static void generate_devicelink_lut16(void) {
    cmsHPROFILE p = cmsCreateProfilePlaceholder(NULL);
    if (!p) exit(1);
    cmsSetProfileVersion(p, 2.4);
    cmsSetDeviceClass(p, cmsSigLinkClass);
    cmsSetColorSpace(p, cmsSigRgbData);
    cmsSetPCS(p, cmsSigRgbData);
    cmsSetHeaderRenderingIntent(p, INTENT_RELATIVE_COLORIMETRIC);
    set_mluc(p, cmsSigProfileDescriptionTag, "DeviceLink RGB LUT16 (Ferrisma refusal fixture)");
    set_mluc(p, cmsSigCopyrightTag, "CC0");

    cmsPipeline *lut = cmsPipelineAlloc(NULL, 3, 3);
    cmsUInt16Number id_vals[2] = {0, 65535};
    cmsToneCurve *id = cmsBuildTabulatedToneCurve16(NULL, 2, id_vals);
    cmsToneCurve *curves[3] = {id, id, id};
    cmsStage *in_stage = cmsStageAllocToneCurves(NULL, 3, curves);
    cmsUInt16Number clut[8 * 3];
    int idx = 0;
    for (int r = 0; r < 2; ++r) {
        for (int g = 0; g < 2; ++g) {
            for (int b = 0; b < 2; ++b) {
                clut[idx++] = r ? 65535 : 0;
                clut[idx++] = g ? 65535 : 0;
                clut[idx++] = b ? 65535 : 0;
            }
        }
    }
    cmsStage *clut_stage = cmsStageAllocCLut16bit(NULL, 2, 3, 3, clut);
    cmsStage *out_stage = cmsStageAllocToneCurves(NULL, 3, curves);
    cmsFreeToneCurve(id);
    if (!cmsPipelineInsertStage(lut, cmsAT_END, in_stage) ||
        !cmsPipelineInsertStage(lut, cmsAT_END, clut_stage) ||
        !cmsPipelineInsertStage(lut, cmsAT_END, out_stage) ||
        !cmsWriteTag(p, cmsSigAToB0Tag, lut)) {
        exit(1);
    }
    cmsPipelineFree(lut);

    const char *path = "tests/fixtures/icc/devicelink-lut16.icc";
    if (!cmsSaveProfileToFile(p, path)) exit(1);
    cmsCloseProfile(p);
    pin_header_date(path);
}

static void print_oracle(const char *path, cmsHPROFILE linear_srgb, cmsUInt32Number intent, const char *label) {
    cmsHPROFILE src = cmsOpenProfileFromFile(path, "r");
    if (!src) {
        fprintf(stderr, "failed to open %s\n", path);
        exit(1);
    }
    cmsHTRANSFORM xf = cmsCreateTransform(
        src, TYPE_RGB_FLT, linear_srgb, TYPE_RGB_FLT, intent, cmsFLAGS_NOCACHE);
    if (!xf) {
        fprintf(stderr, "failed to create transform for %s\n", path);
        exit(1);
    }
    float samples[sizeof(samples_u8) / sizeof(samples_u8[0])][3];
    for (size_t i = 0; i < sizeof(samples_u8) / sizeof(samples_u8[0]); ++i) {
        for (int c = 0; c < 3; ++c) {
            samples[i][c] = samples_u8[i][c] / 255.0f;
        }
    }
    float out[sizeof(samples_u8) / sizeof(samples_u8[0])][3];
    cmsDoTransform(xf, samples, out, sizeof(samples_u8) / sizeof(samples_u8[0]));
    printf("%s\n", label);
    for (size_t i = 0; i < sizeof(samples_u8) / sizeof(samples_u8[0]); ++i) {
        printf("  [%.9gf32, %.9gf32, %.9gf32],\n", out[i][0], out[i][1], out[i][2]);
    }
    cmsDeleteTransform(xf);
    cmsCloseProfile(src);
}

int main(void) {
    generate_adobe_rgb_lut16();
    generate_cmyk_lut16();
    generate_devicelink_lut16();

    cmsCIExyY white = {0.3127, 0.3290, 1.0};
    cmsCIExyYTRIPLE srgb = {{0.64, 0.33, 1.0}, {0.30, 0.60, 1.0}, {0.15, 0.06, 1.0}};
    cmsToneCurve *curve = cmsBuildGamma(NULL, 1.0);
    cmsToneCurve *curves[3] = {curve, curve, curve};
    cmsHPROFILE linear_srgb = cmsCreateRGBProfile(&white, &srgb, curves);
    cmsFreeToneCurve(curve);
    if (!linear_srgb) exit(1);

    print_oracle("tests/fixtures/icc/adobe-rgb-lut16.icc", linear_srgb,
                 INTENT_RELATIVE_COLORIMETRIC, "adobe-rgb-lut16 (relative)");
    print_oracle("tests/fixtures/icc/adobe-rgb-lut16.icc", linear_srgb,
                 INTENT_PERCEPTUAL, "adobe-rgb-lut16 (perceptual)");
    print_oracle("tests/fixtures/icc/sRGB_v4_ICC_preference_displayclass.icc", linear_srgb,
                 INTENT_RELATIVE_COLORIMETRIC, "sRGB_v4_ICC_preference (relative)");
    print_oracle("tests/fixtures/icc/sRGB_v4_ICC_preference_displayclass.icc", linear_srgb,
                 INTENT_PERCEPTUAL, "sRGB_v4_ICC_preference (perceptual)");

    cmsCloseProfile(linear_srgb);
    return 0;
}
