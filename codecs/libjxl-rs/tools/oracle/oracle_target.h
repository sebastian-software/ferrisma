// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// Adapter code that calls the selected target's HWY_NAMESPACE functions
// directly (port ADR 0004). A SIMD variant is a dynamic-dispatch build
// (ORACLE_HWY_DISPATCH) whenever the compiler's baseline target is below the
// required target: x86-64 AVX2 (baseline SSE2) and Linux AArch64 NEON without
// baseline +aes (baseline HWY_NEON_WITHOUT_AES). Its TUs keep the baseline
// ISA flags, so code that inlines target-namespace operations must itself
// carry Highway's target attributes, exactly as HWY_BEFORE_NAMESPACE gives
// them to HWY_NAMESPACE code. ORACLE_TARGET_BEGIN/END push and pop those
// attributes; in single-target static builds (SCALAR and macOS AArch64 NEON,
// where Apple Clang enables +aes in the baseline) they expand to nothing.
// An adapter that names target-namespace code of an -inl.h header without
// including a pristine .cc first includes this header, defines
// HWY_TARGET_INCLUDE, and runs foreach_target in dispatch builds, as
// upstream's .cc files do. foreach_target runs at most once per TU (its
// include guard): a TU that includes a pristine .cc with HWY code gets its
// targets from that .cc, and a second such .cc in the same TU would silently
// compile only the static target, so none may follow.
#ifndef ORACLE_TARGET_H_
#define ORACLE_TARGET_H_
#include <hwy/detect_targets.h>
#if !defined(ORACLE_HWY_DISPATCH) && defined(ORACLE_HWY_REQUIRED) && \
    (HWY_STATIC_TARGET != ORACLE_HWY_REQUIRED)
#define ORACLE_HWY_DISPATCH 1
#endif
#if defined(ORACLE_HWY_DISPATCH)
#if defined(ORACLE_HWY_TARGET_AVX2)
#define ORACLE_TARGET_BEGIN HWY_PUSH_ATTRIBUTES(HWY_TARGET_STR_AVX2)
#define ORACLE_TARGET_END HWY_POP_ATTRIBUTES
#elif defined(ORACLE_HWY_TARGET_NEON)
#define ORACLE_TARGET_BEGIN HWY_PUSH_ATTRIBUTES(HWY_TARGET_STR_NEON)
#define ORACLE_TARGET_END HWY_POP_ATTRIBUTES
#else
#error "Unsupported ORACLE_HWY_TARGET for dynamic dispatch"
#endif
#else
#define ORACLE_TARGET_BEGIN
#define ORACLE_TARGET_END
#endif
#endif  // ORACLE_TARGET_H_
