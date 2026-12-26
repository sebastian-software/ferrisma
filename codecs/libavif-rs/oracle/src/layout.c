// The sizes of the structures that the Rust declarations must have as well.
#include "avif/avif.h"

const size_t oracle_sizes[] = {
    sizeof(avifImage),     sizeof(avifEncoder),      sizeof(avifDecoder),
    sizeof(avifRGBImage),  sizeof(avifGainMap),      sizeof(avifRWData),
    sizeof(avifIO),        sizeof(avifImageTiming),  sizeof(avifExtent),
    sizeof(avifDiagnostics),
};
