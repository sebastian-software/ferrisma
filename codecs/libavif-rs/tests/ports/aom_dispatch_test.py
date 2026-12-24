"""Checks for the owned libaom kernel selection and its error transfer."""
from pathlib import Path
import re
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
import check_aom_dispatch as dispatch  # noqa: E402

FTYPE = 'unsafe extern "C-unwind" fn(*const uint8_t, core::ffi::c_int) -> int64_t'
HEADER = '''static void setup_rtcd_internal(void)
{
    int flags = x86_simd_caps();

    (void)flags;

    foo = foo_c;
    if (flags & HAS_SSE2) foo = foo_sse2;
    if (flags & HAS_AVX2) foo = foo_avx2;
}
'''


def assignment(kernel):
    return f'foo = Some({kernel} as {FTYPE}) as Option<{FTYPE}>;'


SSE2 = f'    if flags & HAS_SSE2 != 0 {{\n        {assignment("foo_sse2")}\n    }}\n'
AVX2 = f'    if flags & HAS_AVX2 != 0 {{\n        {assignment("foo_avx2")}\n    }}\n'
DECLARATIONS = ''.join(f'    fn foo_{kind}(a: *const uint8_t, n: core::ffi::c_int) -> int64_t;\n' for kind in ('c', 'sse2', 'avx2'))
UNIT = f'''extern "C-unwind" {{
{DECLARATIONS}}}
pub static mut foo: Option<
    {FTYPE},
> = None;
unsafe extern "C-unwind" fn setup_rtcd_internal() {{
    let mut flags: core::ffi::c_int = x86_simd_caps();
    {assignment("foo_c")}
{SSE2}{AVX2}}}
'''
SCALAR = '''pub unsafe extern "C-unwind" fn foo_c(
    mut a: *const uint8_t,
    n: core::ffi::c_int,
) -> int64_t {
}
'''
# The setjmp family by any name; the owned sources unwind instead (ADR 0036).
NONLOCAL_CALL = re.compile(r'\b(?:_?setjmp|_?longjmp|__sigsetjmp|sigsetjmp|siglongjmp|__longjmp_chk)\s*\(')


class AomDispatchTest(unittest.TestCase):
    def problems(self, unit):
        try:
            return dispatch.setup_problems(unit, HEADER, 'unit.rs', dispatch.scalar_types(SCALAR))
        except SystemExit as error:
            return [str(error)]

    def test_owned_tree_matches_the_generated_headers(self):
        self.assertEqual(dispatch.check(), {'aarch64': (631, 1262), 'x86_64': (420, 962)})

    def test_matching_setup_passes(self):
        self.assertEqual(self.problems(UNIT), [])
        self.assertEqual(self.problems(UNIT.replace('Some(foo_c as', 'Some(\n        foo_c\n            as')), [])

    def test_changed_setup_is_rejected(self):
        for changed in (
            UNIT.replace('HAS_AVX2', 'HAS_SSE2'),
            UNIT.replace('foo_avx2', 'foo_sse2'),
            UNIT.replace(AVX2, ''),
            UNIT.replace(SSE2 + AVX2, AVX2 + SSE2),
            UNIT.replace(AVX2, AVX2 + f'    {assignment("foo_c")}\n'),
            UNIT.replace('= x86_simd_caps', '= other_caps'),
            UNIT.replace(SSE2, '    flags = 0;\n' + SSE2),
            UNIT.replace(SSE2, '    // ' + SSE2.lstrip()),
            UNIT.replace('HAS_SSE2 != 0', 'HAS_SSE2 == 0'),
            UNIT.replace(assignment('foo_avx2'), assignment('foo_avx2').replace(
                ';', '.filter(|_| cfg!(debug_assertions)).or(foo);')),
            UNIT.replace(assignment('foo_c'), f'foo = Some(foo_c as {FTYPE}).or(foo) as Option<{FTYPE}>;'),
            UNIT.replace(f'as Option<{FTYPE}>;', 'as Option<unsafe extern "C-unwind" fn()>;', 1),
            UNIT.replace('fn setup_rtcd_internal', 'fn other'),
            UNIT + UNIT,
            # Each kernel needs its declaration, and each pointer starts empty.
            UNIT.replace('    fn foo_avx2(', '    fn other('),
            UNIT.replace('    fn foo_avx2(', '    fn foo_sse2('),
            UNIT.replace('extern "C-unwind" {\n    fn foo_c', 'use scalar::foo_c as foo_avx2;\nextern "C-unwind" {\n    fn foo_c')
                .replace('    fn foo_avx2(', '    // fn foo_avx2('),
            UNIT.replace('    fn foo_avx2(', '/*\n    fn foo_avx2(').replace('-> int64_t;\n}', '-> int64_t;\n*/\n}'),
            UNIT.replace('> = None;', '> = Some(foo_sse2);'),
            UNIT.replace('pub static mut foo:', 'static mut foo:'),
            UNIT.replace('unsafe extern "C-unwind" fn setup', '/*\nunsafe extern "C-unwind" fn setup')
            + '*/\nunsafe extern "C-unwind" fn setup_rtcd_internal() {}\n',
            UNIT.replace('*const uint8_t', '*mut uint8_t'),
            UNIT + 'pub static mut bar: Option<fn()> = None;\n',
        ):
            self.assertNotEqual(changed, UNIT)
            self.assertNotEqual(self.problems(changed), [], changed)

    def test_a_kernel_of_another_function_or_extension_is_rejected(self):
        for changed in (HEADER.replace('foo = foo_avx2', 'foo = bar_avx2'), HEADER.replace('foo = foo_c', 'foo = bar_c'),
                        HEADER.replace('foo = foo_avx2', 'foo = foo_sse2')):
            with self.assertRaisesRegex(SystemExit, 'kernel of foo'):
                dispatch.header_setup(changed)

    def test_cpu_flags_are_read_from_both_languages(self):
        original = dispatch.cpu_flags(dispatch.C_FLAG.findall('#define HAS_NEON (1 << 0)\n#define HAS_AVX2 0x80\n'))
        rust = 'pub const HAS_NEON: core::ffi::c_int = (1 as core::ffi::c_int) << 0 as core::ffi::c_int;\n' \
               'pub const HAS_AVX2: core::ffi::c_int = 0x80 as core::ffi::c_int;\n'
        self.assertEqual(original, {'HAS_NEON': 1, 'HAS_AVX2': 0x80})
        self.assertEqual(dispatch.cpu_flags(dispatch.RUST_FLAG.findall(rust)), original)

    def test_direct_scalar_use_needs_a_counterpart_in_the_original(self):
        declaration = 'extern "C-unwind" {\n    fn foo_c(n: i32) -> i32;\n}\n'
        dispatched = {'foo', 'foo8x16'}
        original = 'int g(void) { return foo(0); }'
        for source, c_source, expected in (
            (declaration + 'fn g() { foo.expect("foo_c")(0) } // foo_c', original, []),
            (declaration + 'fn g() { foo_c(0) }', original, ['foo']),
            (declaration + 'fn g() { table = Some(foo_c as F); }', original, ['foo']),
            (declaration + 'fn g() { foo_c(0) }', 'int g(void) { return foo_c(0); }', []),
            ('fn g() { foo8x16_c(0) }', '#define V(W, H) foo##W##x##H##_c(0)', []),
            ('fn g() { bar_c(0) }', original, []),
            # A definition, prototype or comment in the original is no use.
            ('fn foo_c() {}\nfn g() { foo_c(0) }', 'int foo_c(int n) { return n; }\n' + original, ['foo']),
            ('fn g() { foo_c(0) }', 'static INLINE const int *foo_c(int n);\n// foo_c(0)\n/* foo_c(0) */\n', ['foo']),
            ('fn g() { foo_c(0) }', 'int\nfoo_c(int n) {}', ['foo']),
            ('fn g() { foo8x16_c(0) }', '#define V(W, H) \\\n  int foo##W##x##H##_c(int n) {}', ['foo8x16']),
            *((f'fn g() {{ q = {kind}#"a " b"#; foo_c(0); q = {kind}#"a " b"#; }}', original, ['foo'])
              for kind in ('r', 'br', 'cr')),
            ('fn g() { /* /* /* */ */ foo_c(0) */ }', original, []),
            ('fn g() { foo_c(0) }', '/* foo: /*/ int g(void) { return foo_c(0); }', []),
            ('fn g() { foo_c(0) }', '/* /* */ int g(void) { return foo_c(0); }', []),
            ("fn g() { q = b'\"'; foo_c(0); q = b'\"'; }", original, ['foo']),
        ):
            self.assertEqual(dispatch.bypassed(source, c_source, dispatched), expected, source)

    def test_owned_sources_have_no_libc_nonlocal_jumps(self):
        for spelling in ('setjmp(b)', '_setjmp(b)', '__sigsetjmp(b, 1)', 'longjmp (b, 1)', '_longjmp(b, 1)'):
            self.assertRegex(spelling, NONLOCAL_CALL)
        tree = ROOT / 'crates/aom/src/libaom'
        sources = sorted(tree.rglob('*.rs'))
        self.assertEqual(len(sources), 166)
        self.assertEqual([path.relative_to(tree).as_posix() for path in sources
                          if NONLOCAL_CALL.search(path.read_text())], [])


if __name__ == '__main__':
    unittest.main()
