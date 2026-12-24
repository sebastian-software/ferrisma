"""Checks for the owned libaom kernel selection and its error transfer."""
from pathlib import Path
import re
import sys
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
import check_aom_dispatch as dispatch  # noqa: E402

FTYPE = 'unsafe extern "C-unwind" fn(*const u8, i32) -> i64'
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
    return f'foo = Some({kernel});'


SSE2 = f'    if flags & HAS_SSE2 != 0 {{\n        {assignment("foo_sse2")}\n    }}\n'
AVX2 = f'    if flags & HAS_AVX2 != 0 {{\n        {assignment("foo_avx2")}\n    }}\n'
UNIT = f'''use crate::scalar::{{bar_c, foo_c}};
use crate::simd::foo_avx2;
use crate::simd::foo_sse2;
pub static mut foo: Option<
    {FTYPE},
> = None;
unsafe extern "C-unwind" fn setup_rtcd_internal() {{
    let flags: i32 = x86_simd_caps();
    {assignment("foo_c")}
{SSE2}{AVX2}}}
'''
SCALAR = '''pub unsafe extern "C-unwind" fn foo_c(
    mut a: *const u8,
    n: i32,
) -> i64 {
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

    def check_with(self, changed_file, change):
        """The message of the complete check when one file of the tree is changed."""
        read_text = Path.read_text

        def changed(path, *args, **kwargs):
            text = read_text(path, *args, **kwargs)
            return change(text) if path == ROOT / changed_file else text

        with mock.patch.object(Path, 'read_text', changed), self.assertRaises(SystemExit) as failure:
            dispatch.check()
        return str(failure.exception)

    def test_owned_tree_matches_the_generated_headers(self):
        self.assertEqual(dispatch.check(), {'aarch64': (631, 1262), 'x86_64': (420, 962)})

    def test_matching_setup_passes(self):
        self.assertEqual(self.problems(UNIT), [])
        self.assertEqual(self.problems(UNIT.replace('Some(foo_c)', 'Some(\n        foo_c\n    )')), [])
        self.assertEqual(dispatch.scalar_types(SCALAR), dispatch.scalar_types(SCALAR.replace('unsafe ', '')))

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
            UNIT.replace(assignment('foo_c'), 'foo = Some(foo_c).or(foo);'),
            UNIT.replace('fn setup_rtcd_internal', 'fn other'),
            UNIT + UNIT,
            # Each kernel is imported by its own name, and each pointer starts empty.
            UNIT.replace('simd::foo_avx2', 'simd::other'),
            UNIT.replace('simd::foo_avx2', 'simd::foo_sse2'),
            UNIT.replace('simd::foo_avx2', 'scalar::foo_c as foo_avx2'),
            UNIT.replace('{bar_c, foo_c}', '{bar_c, foo_c as foo_avx2}'),
            UNIT.replace('{bar_c, foo_c}', '{bar_c as foo_c}'),
            UNIT.replace('use crate::simd::foo_avx2;', '// use crate::simd::foo_avx2;'),
            UNIT.replace('use crate::simd::foo_avx2;', '/*\nuse crate::simd::foo_avx2;\n*/'),
            UNIT.replace('> = None;', '> = Some(foo_sse2);'),
            UNIT.replace('pub static mut foo:', 'static mut foo:'),
            UNIT.replace('unsafe extern "C-unwind" fn setup', '/*\nunsafe extern "C-unwind" fn setup')
            + '*/\nunsafe extern "C-unwind" fn setup_rtcd_internal() {}\n',
            UNIT.replace('*const u8', '*mut u8'),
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
        rust = 'pub const HAS_NEON: i32 = 1 << 0;\npub const HAS_AVX2: i32 = 0x80;\n'
        self.assertEqual(original, {'HAS_NEON': 1, 'HAS_AVX2': 0x80})
        self.assertEqual(dispatch.cpu_flags(dispatch.RUST_FLAG.findall(rust)), original)

    def test_a_unit_takes_its_cpu_flags_from_the_shared_module(self):
        unit = 'use crate::types::*;\n' + UNIT
        self.assertTrue(dispatch.flags_are_shared(unit + 'fn f() { flags |= HAS_AVX as u32; }\n// const HAS_AVX2: i32 = 1;\n'))
        self.assertFalse(dispatch.flags_are_shared(UNIT))
        self.assertTrue(dispatch.flags_are_shared('fn f() {}\n'))
        for local in ('pub const HAS_AVX2: i32 = 0x80;', 'const HAS_AVX2: i32 = 0x80;', 'pub(crate) const HAS_AVX2: i32 = 0;',
                      'pub static HAS_AVX2: i32 = 0;', 'static mut HAS_AVX2: i32 = 0;', 'fn f() { let HAS_AVX2 = 0; }',
                      'fn f(HAS_AVX2: i32) {}', 'use crate::other::HAS_AVX2;', 'use crate::other::{A, HAS_AVX2};',
                      'use crate::other::{A as HAS_AVX2};', 'use crate::types::HAS_SSE2 as HAS_AVX2;'):
            self.assertFalse(dispatch.flags_are_shared(unit + local + '\n'), local)

    def test_a_local_cpu_flag_fails_in_any_unit(self):
        # The first has no guarded assignment on x86-64, only the CPU detection; the second dispatches nothing.
        for name in ('aom_scale/aom_scale_rtcd.rs', 'av1/encoder/encoder.rs'):
            message = self.check_with(f'crates/aom/src/libaom/{name}', lambda text: text + 'pub const HAS_AVX2: i32 = 0x4;\n')
            self.assertIn(f'{name} (x86_64): the CPU flags do not all come from types.rs', message)

    def test_a_wrong_shared_cpu_flag_fails(self):
        # Only the CPU detection uses HAS_AVX, no guard does.
        types, detection = 'crates/aom/src/libaom/types.rs', dispatch.ARM_DETECTION
        for module, arch, old, new in (
            (types, 'x86_64', 'HAS_AVX: i32 = 0x40;', 'HAS_AVX: core::ffi::c_int = 0x80;'),
            (types, 'x86_64', 'HAS_AVX: i32 = 0x40;', 'HAS_AVX: u8 = 0x80;'),
            (detection, 'aarch64', 'HAS_SVE: c_int = 1 << 4;', 'HAS_SVE: c_int = 1 << 3;'),
        ):
            def change(text):
                self.assertEqual(text.count(old), 1)
                return text.replace(old, new)

            self.assertIn(f'{module} ({arch}): the CPU flags differ', self.check_with(module, change))

    def test_a_kernel_name_stands_for_one_function(self):
        kernels = {'foo_c', 'foo_neon'}
        crate = {'scalar.rs': 'pub unsafe extern "C-unwind" fn foo_c(a: [u8; 4]) -> i32 {\n}\n', 'neon.rs': 'sized!(foo_neon, helper, 8);\n',
                 'user.rs': 'extern "C-unwind" {\n    fn foo_c(a: [u8; 4]) -> i32;\n}\nfn f() { check!(foo_neon); foo_neon() }\n'}
        self.assertEqual(dispatch.kernel_problems(crate, kernels), [])
        for other, expected in (
            ('pub use crate::neon::bar_neon as foo_neon;', ['foo_neon']),
            ('pub use crate::neon::{a, bar_neon as foo_neon};', ['foo_neon']),
            ('pub fn foo_neon() {}', ['foo_neon']), ('other!(bar, foo_neon);', ['foo_neon']),
            ('pub const foo_c: F = bar_c;', ['foo_c']), ('pub static mut foo_c: F = bar_c;', ['foo_c']),
            ('extern "C-unwind" {\n    pub fn foo_c(a: [u8; 4]) -> i32;\n}', ['foo_c']),
            ('macro_rules! m { ($a:ident, $b:ident) => { pub use crate::neon::$a as $b; } }', ['foo_c', 'foo_neon']),
        ):
            self.assertEqual(dispatch.kernel_problems({**crate, 'other.rs': other + '\n'}, kernels), expected, other)
        self.assertEqual(dispatch.kernel_problems({'scalar.rs': crate['scalar.rs']}, kernels), ['foo_neon'])

    def test_kernels_and_scalar_versions_cannot_pass_through_other_modules(self):
        alias = 'pub use self::aom_dsp__arm__hadamard_neon::aom_hadamard_4x4_neon as aom_hadamard_8x8_neon;\n'
        message = self.check_with('crates/aom/src/simd/mod.rs', lambda text: text + alias)
        self.assertIn("aarch64: these kernels are not exactly one function of the crate: ['aom_hadamard_8x8_neon']", message)
        holder = 'pub const H: Option<unsafe fn()> = Some(crate::aom_dsp::avg::aom_hadamard_8x8_c);\n'
        modules = [f'crates/aom/src/{name}.rs' for name in
                   ('libaom/types', 'libaom/av1/encoder/types', 'libaom/av1/decoder/types', 'fast_paths', 'simd/mod')]
        for module in modules:
            message = self.check_with(module, lambda text: text + holder)
            for arch in ('aarch64', 'x86_64'):
                self.assertIn(f'{module} ({arch}): uses aom_hadamard_8x8_c directly', message)
        message = self.check_with(modules[-1], lambda text: text + 'pub use crate::aom_dsp::avg::aom_hadamard_8x8_c;\n')
        self.assertIn('uses aom_hadamard_8x8_c directly', message)

    def test_flag_definitions_are_read_completely(self):
        module = 'pub const HAS_AVX: i32 = 0x40;\npub const HAS_NEON: c_int = 1 << 0;\nfn f() { flags |= HAS_AVX as u32; }\n'
        self.assertEqual(dispatch.defined_flags(module, {'HAS_NEON'}), {'HAS_AVX': 0x40, 'HAS_NEON': 1})
        self.assertIsNone(dispatch.defined_flags(module, {'HAS_AVX2'}))
        for other in ('pub(crate) const HAS_AVX2: i32 = 0x80;', 'pub static HAS_AVX2: i32 = 0x80;', 'pub const HAS_AVX2: u8 = 0x80;',
                      'pub const HAS_AVX2: i32 = 0x40 | 0x80;', 'pub const HAS_AVX2: i32 = 0x80 as i32;',
                      'pub const HAS_AVX: i32 = 0x40;', 'pub use other::HAS_AVX2;', 'fn f() { flags |= HAS_AVX2; }',
                      '// pub const HAS_AVX2: i32 = 0x80;\nfn f() { flags |= HAS_AVX2; }'):
            self.assertIsNone(dispatch.defined_flags(module + other + '\n'), other)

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
        # 166 C units and the three modules with their shared types.
        self.assertEqual(len(sources), 169)
        self.assertEqual([path.relative_to(tree).as_posix() for path in sources
                          if NONLOCAL_CALL.search(path.read_text())], [])


if __name__ == '__main__':
    unittest.main()
