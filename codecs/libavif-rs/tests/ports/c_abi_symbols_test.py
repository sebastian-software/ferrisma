"""The C symbol attributes of the AVIF crates (issues #497, #742, #743).

None of `ferrisma-libavif`, `ferrisma-libaom`, or `ferrisma-dav1d` exports C
symbols in default builds (`ferrisma-dav1d` still exports its DSP kernels behind
its test-only `port-test-bridges` feature for checkasm).
`tools/check_symbol_isolation.py` checks the compiled objects; this is the fast
source check.
"""
from pathlib import Path
import re
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
from source_text import blank  # noqa: E402

ATTRIBUTE = re.compile(r'(#\[[^\]]*\b(?:no_mangle|export_name|link_name)\b[^\]]*\])')
ITEM = re.compile(r'(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:unsafe\s+)?(?:extern\s+"[^"]+"\s+)?'
                  r'(?:fn|static(?:\s+mut)?)\s+(\$?\w+)')
EXTERN_BLOCK = re.compile(r'\bextern(?:\s+"[^"]+")?\s*\{')
# Names that the C library or the operating system defines.
EXTERNAL = set("""
    AcquireSRWLockExclusive CloseHandle CreateThread GetCurrentProcess GetSystemInfo InitializeConditionVariable
    InitializeSRWLock K32GetProcessMemoryInfo ReleaseSRWLockExclusive SleepConditionVariableSRW VirtualAlloc
    VirtualFree VirtualProtect WaitForSingleObject WakeAllConditionVariable WakeConditionVariable __acrt_iob_func
    __assert_fail __assert_rtn __stderrp __stdoutp _aligned_free _aligned_malloc _errno _fseeki64 _ftelli64 _time64
    abort abs atoi calloc ceil ceilf cos exp exp2f expf fabs fclose fedisableexcept feenableexcept feof ferror fgetc
    floor floorf fmax fmaxf fminf fopen fprintf fread free fscanf fseek fwrite getenv isprint llabs log log10 log10f
    log1p log1pf log2 log2f logf lrint lround malloc memcmp memcpy memmove memset pow powf printf qsort rand realloc
    rint round roundf snprintf sqrt sqrtf stderr stdout strchr strcmp strlen strncmp strncpy strtol strtoll strtoul
    strtoull sysctlbyname tanh ungetc vfprintf vsnprintf
""".split())
EXTERNAL_PREFIX = re.compile(r'pthread_')


def is_external(name):
    return bool(name in EXTERNAL or EXTERNAL_PREFIX.match(name))


def block_end(code, start):
    """The position of the brace that closes the block whose content starts at `start`."""
    depth = 1
    for match in re.finditer(r'[{}]', code[start:]):
        depth += 1 if match[0] == '{' else -1
        if depth == 0:
            return start + match.start()
    raise ValueError('Unterminated extern block')


def unlinked_declarations(source):
    """Declarations in `extern` blocks that no external C/OS library defines."""
    code = blank(source, literals=True)
    source = blank(source)
    return [item[1] for block in EXTERN_BLOCK.finditer(source)
            for item in ITEM.finditer(code, block.end(), block_end(code, block.end()))
            if not is_external(item[1])]


class CAbiSymbolsTest(unittest.TestCase):
    def test_owned_sources_have_no_c_symbol_attributes_or_internal_externs(self):
        paths = [path for path in sorted(ROOT.rglob('*.rs'))
                 # `oracle` declares the functions of the original C libraries on purpose.
                 if path.relative_to(ROOT).parts[0] not in ('build', 'oracle', 'target', 'tools', 'upstream')
                 # It defines colliding unprefixed C symbols on purpose to test isolation.
                 and path != ROOT / 'tests/symbol_isolation.rs'
                 and not path.is_relative_to(ROOT / 'crates/dav1d/src')]
        for path in paths:
            source, name = path.read_text(), path.relative_to(ROOT).as_posix()
            self.assertEqual(ATTRIBUTE.findall(blank(source)), [], name)
            self.assertEqual(unlinked_declarations(source), [], name)

    def test_dav1d_only_exports_functions_for_checkasm(self):
        attributes = []
        for path in sorted((ROOT / 'crates/dav1d/src').rglob('*.rs')):
            source = blank(path.read_text())
            # Its modules `bridges` only exist with the feature.
            bridges = '#[cfg(feature = "port-test-bridges")]' in source and path.name == 'msac.rs'
            attributes += [(path.relative_to(ROOT).as_posix(), attribute) for attribute in ATTRIBUTE.findall(source)
                           if attribute != '#[cfg_attr(feature = "port-test-bridges", no_mangle)]'
                           and not (bridges and attribute == '#[no_mangle]')]
        self.assertEqual(attributes, [])

    def test_symbol_attributes_and_unlinked_declarations_are_found(self):
        for stray in ('#[no_mangle]', '#[unsafe(no_mangle)]', '#[export_name = "f"]', '#[link_name = "g"]',
                      '#[cfg_attr(target_arch = "aarch64", no_mangle)]',
                      '#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_f")]'):
            self.assertEqual(ATTRIBUTE.findall(blank(f'    {stray}\n    fn f() {{}}')), [stray])
        for declaration in ('#[cfg(test)] extern "C" { fn f() -> i32; }', 'mod tests { unsafe extern "C" { fn f(); } }',
                            'extern "C" {\n    // A comment with }.\n    fn f();\n}', 'extern\n"C"\n{ /* } */ static f: i32; }',
                            'extern "C" {\n    #[doc = "Context { }"]\n    fn f();\n}'):
            self.assertEqual(unlinked_declarations(declaration), ['f'], declaration)
        self.assertEqual(unlinked_declarations('extern "C" { static free: [u8; { 4 * 4 }]; fn f(); }'), ['f'])
        self.assertEqual(unlinked_declarations('extern "C" {\n    #[doc = "The static table"]\n    fn free();\n}'), [])
        self.assertEqual(unlinked_declarations('extern "C" {\n    $(fn $name();)*\n}\n'), ['$name'])


if __name__ == '__main__':
    unittest.main()
