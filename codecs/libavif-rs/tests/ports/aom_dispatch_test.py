"""Checks for the owned libaom kernel selection and its error transfer."""
from contextlib import contextmanager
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
    return f'rtcd.foo = Some({kernel});'


SSE2 = f'    if flags & HAS_SSE2 != 0 {{\n        {assignment("foo_sse2")}\n    }}\n'
AVX2 = f'    if flags & HAS_AVX2 != 0 {{\n        {assignment("foo_avx2")}\n    }}\n'
UNIT = f'''use std::sync::{{LazyLock, OnceLock}};
use crate::scalar::{{bar_c, foo_c}};
use crate::simd::foo_avx2;
use crate::simd::foo_sse2;
#[derive(Default)]
struct TestRtcd {{
    foo: Option<{FTYPE}>,
}}
static TEST_RTCD: OnceLock<TestRtcd> = OnceLock::new();
fn test_rtcd_table() -> &'static TestRtcd {{
    TEST_RTCD.get_or_init(setup_rtcd_internal)
}}
pub static foo: LazyLock<Option<
    {FTYPE}
>> = LazyLock::new(|| test_rtcd_table().foo);
fn setup_rtcd_internal() -> TestRtcd {{
    let flags: i32 = x86_simd_caps();
    let mut rtcd = TestRtcd::default();
    {assignment("foo_c")}
{SSE2}{AVX2}    rtcd
}}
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

    @contextmanager
    def changed_tree(self, changes):
        """Files of the tree read as if they were changed: `{file: function of its text}`."""
        read_text = Path.read_text
        changes = {ROOT / name: change for name, change in changes.items()}

        def changed(path, *args, **kwargs):
            text = read_text(path, *args, **kwargs)
            return changes[path](text) if path in changes else text

        with mock.patch.object(Path, 'read_text', changed):
            yield

    def check_with(self, changes):
        """The message of the complete check in a changed tree."""
        with self.changed_tree(changes), self.assertRaises(SystemExit) as failure:
            dispatch.check()
        return str(failure.exception)

    def test_owned_tree_matches_the_generated_headers(self):
        self.assertEqual(dispatch.check(), {'aarch64': (632, 1264), 'x86_64': (421, 964)})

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
                ';', '.filter(|_| cfg!(debug_assertions)).or(rtcd.foo);')),
            UNIT.replace(assignment('foo_c'), 'rtcd.foo = Some(foo_c).or(rtcd.foo);'),
            UNIT.replace('fn setup_rtcd_internal', 'fn other'),
            UNIT + UNIT,
            # Each kernel is imported by its own name, and each dispatch slot reads its own OnceLock field.
            UNIT.replace('simd::foo_avx2', 'simd::other'),
            UNIT.replace('simd::foo_avx2', 'simd::foo_sse2'),
            UNIT.replace('simd::foo_avx2', 'scalar::foo_c as foo_avx2'),
            UNIT.replace('{bar_c, foo_c}', '{bar_c, foo_c as foo_avx2}'),
            UNIT.replace('{bar_c, foo_c}', '{bar_c as foo_c}'),
            UNIT.replace('use crate::simd::foo_avx2;', '// use crate::simd::foo_avx2;'),
            UNIT.replace('use crate::simd::foo_avx2;', '/*\nuse crate::simd::foo_avx2;\n*/'),
            UNIT.replace('LazyLock::new(|| test_rtcd_table().foo)', 'LazyLock::new(|| Some(foo_sse2))'),
            UNIT.replace('LazyLock::new(|| test_rtcd_table().foo)', 'LazyLock::new(|| test_rtcd_table().bar)'),
            UNIT.replace('pub static foo:', 'static foo:'),
            UNIT + 'pub static mut bar: Option<fn()> = None;\n',
            UNIT + 'fn sneaky() {\n    static mut S: i32 = 0;\n}\n',
            UNIT.replace('fn setup_rtcd_internal', '/*\nfn setup_rtcd_internal')
            + '*/\nfn setup_rtcd_internal() -> TestRtcd {}\n',
            UNIT.replace('*const u8', '*mut u8'),
            UNIT + 'pub static bar: LazyLock<Option<fn()>> = LazyLock::new(|| test_rtcd_table().bar);\n',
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
                      'use crate::other::{A as HAS_AVX2};', 'use crate::types::HAS_SSE2 as HAS_AVX2;',
                      'const r#HAS_AVX2: i32 = 0;', 'flag![HAS_AVX2, 4];', 'flag!{HAS_AVX2 = 4}', 'macro_rules! m { () => { const HAS_AVX2: i32 = 4; } }',
                      'fn f() { g(|HAS_AVX2| 0) }', 'fn f() { if let Some(HAS_AVX2) = g() {} }'):
            self.assertFalse(dispatch.flags_are_shared(unit + local + '\n'), local)

    def test_a_local_cpu_flag_fails_in_any_unit(self):
        # The first has no guarded assignment on x86-64, only the CPU detection; the second dispatches nothing.
        # The others have no C unit: the tables of headers and the modules outside the tree.
        names = ('libaom/aom_scale/aom_scale_rtcd.rs', 'libaom/av1/encoder/encoder.rs', 'libaom/aom_dsp/mathutils.rs',
                 'libaom/av1/common/filter.rs', 'libaom/av1/common/mv.rs', 'libaom/av1/encoder/rdopt_utils.rs',
                 'platform.rs')
        message = self.check_with({f'crates/aom/src/{name}': lambda text: text + 'pub(crate) const HAS_AVX2: i32 = 0x4;\n'
                                   for name in names})
        for name in names:
            self.assertIn(f'{name} (x86_64): the CPU flags do not all come from types.rs', message)

    def test_a_module_of_one_target_may_read_its_shared_flag(self):
        def reads(flag):
            return lambda text: f'{text}use crate::types::*;\nfn cpu_flag() -> i32 {{\n    let flag = {flag};\n    flag\n}}\n'

        with self.changed_tree({'crates/aom/src/simd/aom_dsp/arm/blk_sse_sum_neon.rs': reads('HAS_NEON'),
                                'crates/aom/src/simd/aom_dsp/x86/highbd_subtract_sse2.rs': reads('HAS_AVX2')}):
            dispatch.check()

    def test_flags_may_be_combined_but_not_bound(self):
        for use in ('let mask = HAS_SSE2 | HAS_AVX2;', 'if flags & (HAS_SSE2 | HAS_AVX2 | HAS_AVX) != 0 {}'):
            self.assertTrue(dispatch.uses_flags_only(use), use)
        for binding in ('let f = |HAS_SSE2| HAS_SSE2 + 1;', 'let f = |a, HAS_SSE2| 1;', 'let f = |(HAS_SSE2)| 1;',
                        'fn f(&(HAS_SSE2): &i32) {}', 'let (HAS_SSE2) = 4;'):
            self.assertFalse(dispatch.uses_flags_only(binding), binding)

    def test_a_wrong_flag_of_the_fast_paths_fails(self):
        for old, new in (('AOM_HAS_AVX2: u64 = 0x80;', 'AOM_HAS_AVX2: u64 = 0x40;'),
                         ('AOM_HAS_NEON: u64 = 1 << 0;', 'AOM_HAS_NEON: u64 = 1 << 1;'),
                         ('AOM_HAS_AVX2: u64 = 0x80;', 'AOM_HAS_AVX2: u64 = 128;')):
            message = self.check_with({'crates/aom/src/fast_paths.rs': lambda text: text.replace(old, new)})
            self.assertEqual(message, 'crates/aom/src/fast_paths.rs: the AOM_HAS_ flags differ from the C headers')

    def test_a_wrong_shared_cpu_flag_fails(self):
        # Only the CPU detection uses HAS_AVX, no guard does.
        types, detection = 'crates/aom/src/libaom/types.rs', dispatch.ARM_DETECTION
        old, new = 'HAS_AVX: i32 = 0x40;', 'HAS_SVE: c_int = 1 << 4;'
        for spelling in ('HAS_AVX: core::ffi::c_int = 0x80;', 'HAS_AVX: u8 = 0x80;'):
            message = self.check_with({types: lambda text: text.replace(old, spelling),
                                       detection: lambda text: text.replace(new, 'HAS_SVE: c_int = 1 << 3;')})
            self.assertIn(f'{types} (x86_64): the CPU flags differ', message)
            self.assertIn(f'{detection} (aarch64): the CPU flags differ', message)

    def test_a_kernel_name_stands_for_one_function(self):
        kernels = {'foo_c', 'foo_neon'}
        crate = {'scalar.rs': 'pub unsafe extern "C-unwind" fn foo_c(a: [u8; 4]) -> i32 {\n}\n', 'neon.rs': 'sized!(foo_neon, helper, 8);\n',
                 'user.rs': 'use crate::neon::{bar_neon, foo_neon};\nextern "C-unwind" {\n    fn foo_c(a: [u8; 4]) -> i32;\n}\n'
                            'fn f() { foo_neon(); g(Some(foo_c)); }\n// foo_neon\nfn g() { h("foo_neon") }\n'}
        crate = {module: dispatch.code(text) for module, text in crate.items()}
        self.assertEqual(dispatch.kernel_problems(crate, kernels), [])
        for name, renames in (('foo_neon', ('foo_neon', 'r#foo_neon')), ('foo_c', ('foo_c', 'r#foo_c'))):
            for new in renames:
                for other in (
                    f'pub use crate::neon::bar_neon as {new};', f'use crate::neon::{{a, bar_neon as {new}}};', f'pub use other::{new};',
                    f'extern crate other as {new};', f'use bar as /* {"x" * 500} */ {new};', f'use bar as // {"x" * 500}\n\n{new};', f'pub fn {new}() {{}}', f'fn {new}() {{}}', f'pub const {new}: F = bar;',
                    f'pub static mut {new}: F = bar;', f'mod {new} {{}}', f'pub type {new} = F;', f'pub struct {new};',
                    f'fn f() {{ let {new} = bar; {new}() }}', f'fn f({new}: F) {{ {new}() }}', f'fn f() {{ g(|{new}| {new}()) }}',
                    f'extern "C-unwind" {{\n    pub fn {new}(a: [u8; 4]) -> i32;\n}}',
                    f'alias!({new}, bar_neon);', f'alias! {{ {new}, bar_neon }}', f'alias![{new}, bar_neon];', f'alias![{new}()];',
                    f'm::alias![Some({new})];', f'kernels![bar_neon as {new}];', f'mod a {{ alias![x, [{new}]]; }}',
                    f'macro_rules! alias {{ () => [ pub use crate::neon::bar_neon as {new}; ] }}',
                    f'macro_rules! alias {{ () => {{ pub fn {new}() {{}} }} }}',
                ):
                    self.assertEqual(dispatch.kernel_problems({**crate, 'other.rs': dispatch.code(other + '\n')}, kernels), [name], other)
        self.assertEqual(dispatch.kernel_problems({'scalar.rs': crate['scalar.rs']}, kernels), ['foo_neon'])
        # Another item is no replacement when the function itself is gone.
        for other in ('pub use self::bar_neon as foo_neon;', 'use crate::neon::{a, bar_neon as foo_neon};', 'pub const foo_neon: F = bar_neon;',
                      'kernels![bar_neon as foo_neon];', 'pub use other::foo_neon;', 'extern "C-unwind" {\n    pub fn foo_neon();\n}',
                      'macro_rules! alias { () => { pub use self::bar_neon as foo_neon; } }'):
            sources = {'scalar.rs': crate['scalar.rs'], 'neon.rs': dispatch.code(other + '\n')}
            self.assertEqual(dispatch.kernel_problems(sources, kernels), ['foo_neon'], other)

    def test_kernels_and_scalar_versions_cannot_pass_through_other_modules(self):
        simd, problem = 'crates/aom/src/simd/mod.rs', r"not exactly one function of the crate: \[.*'aom_hadamard_8x8_neon'\]"
        for alias in ('pub use self::aom_dsp__arm__hadamard_neon::aom_hadamard_4x4_neon as r#aom_hadamard_8x8_neon;\n',
                      'alias![aom_hadamard_8x8_neon, self::aom_dsp__arm__hadamard_neon::aom_hadamard_4x4_neon];\n'):
            self.assertRegex(self.check_with({simd: lambda text: text + alias}), problem)
        # Also when the alias replaces the function itself.
        function = 'fn aom_hadamard_8x8_neon('
        self.assertRegex(self.check_with({'crates/aom/src/simd/aom_dsp/arm/hadamard_neon.rs': lambda text: text.replace(
            function, 'fn removed(') + 'pub use self::aom_hadamard_4x4_neon as aom_hadamard_8x8_neon;\n'}), problem)
        holder = 'pub const H: Option<unsafe fn()> = Some(crate::aom_dsp::avg::aom_hadamard_8x8_c);\n'
        modules = [f'crates/aom/src/{name}.rs' for name in
                   ('libaom/types', 'libaom/av1/encoder/types', 'libaom/av1/decoder/types', 'fast_paths', 'simd/mod')]
        message = self.check_with({module: lambda text: text + holder for module in modules})
        for module in modules:
            for arch in ('aarch64', 'x86_64'):
                self.assertIn(f'{module} ({arch}): uses aom_hadamard_8x8_c directly', message)

    def test_a_simd_module_may_only_call_the_scalar_version(self):
        for allowed in ('use crate::avg::{foo_c, bar_c};', 'extern "C-unwind" {\n    fn foo_c(a: [u8; 4]);\n}', 'fn f() { return foo_c(1); }'):
            self.assertEqual(dispatch.scalar_aliases(allowed + '\n'), set(), allowed)
        for other in ('pub use crate::avg::foo_c;', 'use crate::avg::foo_c as x;', 'const H: F = foo_c;', 'static H: [F; 1] = [foo_c];',
                      'fn f() -> F { foo_c }', 'fn f() { g(Some(foo_c)) }', 'alias![x, foo_c];', 'use crate::avg::r#foo_c as x;'):
            self.assertEqual(dispatch.scalar_aliases(dispatch.code(other + '\n')), {'foo'}, other)

    def test_files_outside_the_scan_are_reported(self):
        modules = {Path('/crate/src/api.rs'), Path('/crate/src/libaom/av1/a.rs')}
        for source in ('include!("api.rs");', '#[path = "libaom/av1"]\npub mod av1 {}', '#[path = "libaom/av1/a.rs"]\nmod a;',
                       'fn f() { let path = "sample.ivf"; }'):
            self.assertEqual(dispatch.unseen_files(source, Path('/crate/src'), modules), [], source)
        for source in ('include!("alias.txt");', 'include![concat!("a", "pi.rs")];', '#[path = "alias.txt"]\nmod a;',
                       '#[path = "../alias.rs"]\nmod a;', '#[cfg_attr(unix, path = "alias.txt")]\nmod a;',
                       '#[path = r#"alias.txt"#]\nmod a;', 'include!(r"alias.txt");'):
            self.assertEqual(len(dispatch.unseen_files(source, Path('/crate/src'), modules)), 1, source)

    def test_flag_definitions_are_read_completely(self):
        module = 'pub const HAS_AVX: i32 = 0x40;\npub const HAS_NEON: c_int = 1 << 0;\nfn f() { flags |= HAS_AVX as u32; }\n'
        self.assertEqual(dispatch.defined_flags(module, {'HAS_NEON'}), {'HAS_AVX': 0x40, 'HAS_NEON': 1})
        self.assertIsNone(dispatch.defined_flags(module, {'HAS_AVX2'}))
        for other in ('pub(crate) const HAS_AVX2: i32 = 0x80;', 'pub static HAS_AVX2: i32 = 0x80;', 'pub const HAS_AVX2: u8 = 0x80;',
                      'pub const HAS_AVX2: i32 = 0x40 | 0x80;', 'pub const HAS_AVX2: i32 = 0x80 as i32;',
                      'pub const HAS_AVX: i32 = 0x40;', 'pub use other::HAS_AVX2;', 'fn f() { flags |= HAS_AVX2; }',
                      '// pub const HAS_AVX2: i32 = 0x80;\nfn f() { flags |= HAS_AVX2; }', 'flag![HAS_AVX, 0x80];',
                      'pub const r#HAS_AVX: i32 = 0x80;'):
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
        # Remaining C units (after Tier 1 dead-module removals) and the three shared type modules.
        self.assertEqual(len(sources), 186)
        self.assertEqual([path.relative_to(tree).as_posix() for path in sources
                          if NONLOCAL_CALL.search(path.read_text())], [])

    def test_unexpected_missing_unit_is_rejected(self):
        missing = ROOT / 'crates/aom/src/libaom/av1/av1_cx_iface.rs'
        real_exists = Path.exists

        def patched_exists(path):
            if path == missing:
                return False
            return real_exists(path)

        with mock.patch.object(Path, 'exists', patched_exists), self.assertRaises(SystemExit) as failure:
            dispatch.check()
        self.assertIn('crates/aom/src/libaom/av1/av1_cx_iface.rs: missing from tree', str(failure.exception))

    def test_stale_retired_unit_not_in_manifest_is_rejected(self):
        stale = 'crates/aom/src/libaom/av1/encoder/not_in_manifest.rs'
        with mock.patch.object(dispatch, 'RETIRED_UNITS', dispatch.RETIRED_UNITS | {stale}), \
                self.assertRaises(SystemExit) as failure:
            dispatch.check()
        self.assertIn(f'{stale}: listed in RETIRED_UNITS but not in TRANSLATION.json', str(failure.exception))


if __name__ == '__main__':
    unittest.main()
