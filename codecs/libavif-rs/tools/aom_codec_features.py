#!/usr/bin/env python3
"""Guard libavif's AOM codec registration and adapter with Cargo encode/decode features.

Usage: python3 -I tools/aom_codec_features.py            apply rewrites and refresh manifests
       python3 -I tools/aom_codec_features.py --check    fail if any unit or manifest differs

Upstream libavif supports independent `AVIF_CODEC_AOM_ENCODE` and
`AVIF_CODEC_AOM_DECODE` build options (`upstream/libavif/src/avif.c`,
`upstream/libavif/src/codec_aom.c`). Because the translated libavif sources are
owned code (libavif-rs ADR 0059, amendment of 2026-11-15), this committed,
re-runnable tool applies the corresponding `codec-aom-encode` and
`codec-aom-decode` Cargo feature guards deterministically across every tracked
`avif.rs` and `codec_aom.rs` unit (all macOS, Linux, Debug, Release, and
experimental variants) plus `translations/codec-registry.json`, and updates the
recorded `rust_sha256` digests in the root translation manifests.

The tool is idempotent: running it on its own output makes no changes.
"""
import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = ROOT / 'translations/codec-registry.json'

AVIF_AOM_OLD = """\
        {
            let mut init = AvailableCodec {
                choice: AVIF_CODEC_CHOICE_AOM,
                type_0: AVIF_CODEC_TYPE_AV1,
                name: b"aom\\0" as *const u8 as *const core::ffi::c_char,
                version: Some(
                    avifCodecVersionAOM
                        as unsafe extern "C" fn() -> *const core::ffi::c_char,
                ),
                create: Some(
                    avifCodecCreateAOM as unsafe extern "C" fn() -> *mut avifCodec,
                ),
                flags: (AVIF_CODEC_FLAG_CAN_DECODE as core::ffi::c_int
                    | AVIF_CODEC_FLAG_CAN_ENCODE as core::ffi::c_int) as uint32_t,
            };
            init
        },"""

AVIF_AOM_NEW = """\
        {
            let mut init = AvailableCodec {
                choice: AVIF_CODEC_CHOICE_AOM,
                type_0: AVIF_CODEC_TYPE_AV1,
                name: b"aom\\0" as *const u8 as *const core::ffi::c_char,
                version: Some(
                    avifCodecVersionAOM
                        as unsafe extern "C" fn() -> *const core::ffi::c_char,
                ),
                create: Some(
                    avifCodecCreateAOM as unsafe extern "C" fn() -> *mut avifCodec,
                ),
                flags: ((if cfg!(feature = "codec-aom-decode") {
                    AVIF_CODEC_FLAG_CAN_DECODE as core::ffi::c_int
                } else {
                    0
                }) | (if cfg!(feature = "codec-aom-encode") {
                    AVIF_CODEC_FLAG_CAN_ENCODE as core::ffi::c_int
                } else {
                    0
                })) as uint32_t,
            };
            init
        },"""

DESTROY_OLD = """\
unsafe extern "C" fn aomCodecDestroyInternal(mut codec: *mut avifCodec) {
    if (*(*codec).internal).decoderInitialized != 0 {
        aom_codec_destroy(&mut (*(*codec).internal).decoder);
    }
    if (*(*codec).internal).encoderInitialized != 0 {
        aom_codec_destroy(&mut (*(*codec).internal).encoder);
    }
    avifFree((*codec).internal as *mut core::ffi::c_void);
}"""

DESTROY_NEW = """\
unsafe extern "C" fn aomCodecDestroyInternal(mut codec: *mut avifCodec) {
    #[cfg(feature = "codec-aom-decode")]
    if (*(*codec).internal).decoderInitialized != 0 {
        aom_codec_destroy(&mut (*(*codec).internal).decoder);
    }
    #[cfg(feature = "codec-aom-encode")]
    if (*(*codec).internal).encoderInitialized != 0 {
        aom_codec_destroy(&mut (*(*codec).internal).encoder);
    }
    avifFree((*codec).internal as *mut core::ffi::c_void);
}"""

GET_NEXT_IMAGE_OLD = '\nunsafe extern "C" fn aomCodecGetNextImage(\n'
GET_NEXT_IMAGE_NEW = '\n#[cfg(feature = "codec-aom-decode")]\nunsafe extern "C" fn aomCodecGetNextImage(\n'

ENCODE_IMAGE_OLD = '\nunsafe extern "C" fn aomCodecEncodeImage(\n'
ENCODE_IMAGE_NEW = '\n#[cfg(feature = "codec-aom-encode")]\nunsafe extern "C" fn aomCodecEncodeImage(\n'

ENCODE_FINISH_OLD = '\nunsafe extern "C" fn aomCodecEncodeFinish(\n'
ENCODE_FINISH_NEW = '\n#[cfg(feature = "codec-aom-encode")]\nunsafe extern "C" fn aomCodecEncodeFinish(\n'

CREATE_AOM_OLD = """\
    (*codec).getNextImage = Some(
        aomCodecGetNextImage
            as unsafe extern "C" fn(
                *mut avifCodec,
                *const avifDecodeSample,
                avifBool,
                *mut avifBool,
                *mut avifImage,
            ) -> avifBool,
    ) as avifCodecGetNextImageFunc;
    (*codec).encodeImage = Some(
        aomCodecEncodeImage
            as unsafe extern "C" fn(
                *mut avifCodec,
                *mut avifEncoder,
                *const avifImage,
                avifBool,
                core::ffi::c_int,
                core::ffi::c_int,
                core::ffi::c_int,
                avifEncoderChanges,
                avifBool,
                avifAddImageFlags,
                *mut avifCodecEncodeOutput,
            ) -> avifResult,
    ) as avifCodecEncodeImageFunc;
    (*codec).encodeFinish = Some(
        aomCodecEncodeFinish
            as unsafe extern "C" fn(
                *mut avifCodec,
                *mut avifCodecEncodeOutput,
            ) -> avifBool,
    ) as avifCodecEncodeFinishFunc;"""

CREATE_AOM_NEW = """\
    #[cfg(feature = "codec-aom-decode")]
    {
        (*codec).getNextImage = Some(
            aomCodecGetNextImage
                as unsafe extern "C" fn(
                    *mut avifCodec,
                    *const avifDecodeSample,
                    avifBool,
                    *mut avifBool,
                    *mut avifImage,
                ) -> avifBool,
        ) as avifCodecGetNextImageFunc;
    }
    #[cfg(feature = "codec-aom-encode")]
    {
        (*codec).encodeImage = Some(
            aomCodecEncodeImage
                as unsafe extern "C" fn(
                    *mut avifCodec,
                    *mut avifEncoder,
                    *const avifImage,
                    avifBool,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    core::ffi::c_int,
                    avifEncoderChanges,
                    avifBool,
                    avifAddImageFlags,
                    *mut avifCodecEncodeOutput,
                ) -> avifResult,
        ) as avifCodecEncodeImageFunc;
        (*codec).encodeFinish = Some(
            aomCodecEncodeFinish
                as unsafe extern "C" fn(
                    *mut avifCodec,
                    *mut avifCodecEncodeOutput,
                ) -> avifBool,
        ) as avifCodecEncodeFinishFunc;
    }"""

CODEC_AOM_REPLACEMENTS = [
    ('aomCodecDestroyInternal', DESTROY_OLD, DESTROY_NEW),
    ('aomCodecGetNextImage', GET_NEXT_IMAGE_OLD, GET_NEXT_IMAGE_NEW),
    ('aomCodecEncodeImage', ENCODE_IMAGE_OLD, ENCODE_IMAGE_NEW),
    ('aomCodecEncodeFinish', ENCODE_FINISH_OLD, ENCODE_FINISH_NEW),
    ('avifCodecCreateAOM', CREATE_AOM_OLD, CREATE_AOM_NEW),
]


def root_manifests():
    return [ROOT / 'TRANSLATION.json', *sorted((ROOT / 'translations').glob('*.json'))]


def replace_once_idempotent(text: str, old: str, new: str, label: str) -> str:
    if new in text:
        if text.count(new) != 1 or old in text.replace(new, '', 1):
            raise SystemExit(f'Unexpected duplicate or unrewritten block for {label}')
        return text
    count = text.count(old)
    if count != 1:
        raise SystemExit(f'Expected 1 occurrence for {label}, found {count}')
    return text.replace(old, new, 1)


def rewrite_avif(text: str, label: str = 'avif.rs') -> str:
    return replace_once_idempotent(text, AVIF_AOM_OLD, AVIF_AOM_NEW, f'{label}: AVIF_CODEC_CHOICE_AOM flags')


def rewrite_codec_aom(text: str, label: str = 'codec_aom.rs') -> str:
    for name, old, new in CODEC_AOM_REPLACEMENTS:
        text = replace_once_idempotent(text, old, new, f'{label}: {name}')
    return text


def rewrite_unit(rel: str, text: str) -> str:
    """Apply AOM encode/decode feature guards to a generated libavif unit if applicable."""
    name = Path(rel).name
    if name == 'avif.rs':
        return rewrite_avif(text, rel)
    if name == 'codec_aom.rs':
        return rewrite_codec_aom(text, rel)
    return text


def digest_text(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()


def main():
    check = sys.argv[1:] == ['--check']
    if sys.argv[1:] not in ([], ['--check']):
        raise SystemExit(__doc__)

    records = {path: json.loads(path.read_text()) for path in root_manifests()}
    targets = sorted({
        unit['rust']
        for record in records.values()
        for unit in record.get('units', [])
        if Path(unit['rust']).name in ('avif.rs', 'codec_aom.rs')
    })

    changed, outputs = [], {}
    for rel in targets:
        path = ROOT / rel
        text = path.read_text()
        new = rewrite_unit(rel, text)
        if new != text:
            changed.append(rel)
            outputs[path] = new

    registry_text = REGISTRY.read_text()
    registry_data = json.loads(registry_text)
    new_table = rewrite_avif(registry_data['table'], 'translations/codec-registry.json')
    registry_changed = new_table != registry_data['table']
    if registry_changed:
        registry_data['table'] = new_table
        changed.append('translations/codec-registry.json')

    if not check:
        for path, new in outputs.items():
            path.write_text(new)
        if registry_changed:
            REGISTRY.write_text(json.dumps(registry_data, indent=2) + '\n')

    stale = []
    for path, record in records.items():
        dirty = False
        for unit in record.get('units', []):
            if Path(unit['rust']).name not in ('avif.rs', 'codec_aom.rs'):
                continue
            current = digest_text((ROOT / unit['rust']).read_text())
            if unit['rust_sha256'] != current:
                stale.append((path, unit['rust']))
                if not check:
                    unit['rust_sha256'] = current
                    dirty = True
        if dirty:
            path.write_text(json.dumps(record, indent=2) + '\n')

    if check:
        if changed or stale:
            for rel in changed:
                print(f'not rewritten: {rel}')
            for path, rel in stale:
                print(f'stale digest: {path.relative_to(ROOT)}: {rel}')
            raise SystemExit('the tree differs from the output of tools/aom_codec_features.py')
        print(f'AOM encode/decode feature guards up to date in {len(targets)} libavif units')
        return

    print(f'Updated {len(changed)} files and refreshed {len(stale)} manifest entries across {len(targets)} libavif units')


if __name__ == '__main__':
    main()
