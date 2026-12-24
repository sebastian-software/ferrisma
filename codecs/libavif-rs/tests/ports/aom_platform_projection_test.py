"""Checks for reading the one libaom tree as one target compiles it."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'tools'))
from aom_platform_projection import MARKS, ProjectionError, project, split_unit

HEAD = '''/*
 * License header.
 */

'''
MERGED = HEAD + '''extern "C-unwind" {
    fn shared_decl(x: i32) -> i32;
    #[cfg(target_arch = "aarch64")]
    fn kernel_neon(x: i32) -> i32;
    #[cfg(target_arch = "aarch64")]
    fn changed(x: i32) -> i32;
    #[cfg(target_arch = "x86_64")]
    fn changed(
        x: i32,
        y: i32,
    ) -> i32;
    #[cfg(target_arch = "x86_64")]
    fn kernel_sse2(x: i32) -> i32;
}
#[cfg(target_arch = "aarch64")]
extern "C" {
    fn only_arm();
}
#[cfg(target_arch = "aarch64")]
pub type va_list = *mut core::ffi::c_char;
#[cfg(target_arch = "x86_64")]
pub type va_list = [__va_list_tag; 1];
#[cfg(target_arch = "x86_64")]
#[derive(Copy, Clone)]
#[repr(C)]
pub struct __va_list_tag {
    pub gp_offset: core::ffi::c_uint,
}
/// A record on both sides.
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Shared {
    pub a: i32,
}
pub static mut TABLE: [i32; 2] = [1, 2]; // trailing comment
#[cfg(target_arch = "aarch64")]
pub unsafe extern "C-unwind" fn caller() -> i32 {
    return kernel_neon(1);
}
#[cfg(target_arch = "x86_64")]
pub unsafe extern "C-unwind" fn caller() -> i32 {
    return kernel_sse2(1);
}
'''
SHARED = '''/// A record on both sides.
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Shared {
    pub a: i32,
}
pub static mut TABLE: [i32; 2] = [1, 2]; // trailing comment
'''
ARM = HEAD + '''extern "C-unwind" {
    fn shared_decl(x: i32) -> i32;
    fn kernel_neon(x: i32) -> i32;
    fn changed(x: i32) -> i32;
}
extern "C" {
    fn only_arm();
}
pub type va_list = *mut core::ffi::c_char;
''' + SHARED + '''pub unsafe extern "C-unwind" fn caller() -> i32 {
    return kernel_neon(1);
}
'''
X86 = HEAD + '''extern "C-unwind" {
    fn shared_decl(x: i32) -> i32;
    fn changed(
        x: i32,
        y: i32,
    ) -> i32;
    fn kernel_sse2(x: i32) -> i32;
}
pub type va_list = [__va_list_tag; 1];
#[derive(Copy, Clone)]
#[repr(C)]
pub struct __va_list_tag {
    pub gp_offset: core::ffi::c_uint,
}
''' + SHARED + '''pub unsafe extern "C-unwind" fn caller() -> i32 {
    return kernel_sse2(1);
}
'''


class SplitTest(unittest.TestCase):
    def test_items_keep_source_order_and_cover_the_text(self):
        items, tail = split_unit(ARM)
        self.assertEqual([i.kind for i in items],
                         ['head', 'extern', 'extern', 'type', 'struct', 'static', 'fn'])
        self.assertEqual(''.join(i.text for i in items) + tail, ARM)
        self.assertEqual([c.name for c in items[1].children], ['shared_decl', 'kernel_neon', 'changed'])
        self.assertTrue(items[4].text.startswith('/// A record'))
        self.assertTrue(items[5].text.endswith('// trailing comment\n'))

    def test_statics_with_braces_end_at_the_semicolon(self):
        text = 'static X: S = S { a: 1 };\nfn f() {}\nconst C: i32 = { 3 };\nmacro_rules! m { () => {}; }\n'
        items, tail = split_unit(text)
        self.assertEqual([i.key for i in items], [('static', 'X'), ('fn', 'f'), ('const', 'C'), ('macro', 'm')])
        self.assertEqual(tail, '')


class ProjectTest(unittest.TestCase):
    def test_each_target_sees_only_its_own_items(self):
        self.assertEqual(project(MERGED, 'aarch64'), ARM)
        self.assertEqual(project(MERGED, 'x86_64'), X86)

    def test_a_unit_without_target_items_passes_through(self):
        for arch in MARKS:
            self.assertEqual(project(ARM, arch), ARM)

    def test_unknown_and_double_attributes_are_rejected(self):
        for text in ['#[cfg(target_arch = "riscv64")]\nfn f() {}\n',
                     '#[cfg(target_arch = "aarch64")]\n#[cfg(target_arch = "x86_64")]\nfn f() {}\n']:
            with self.assertRaises(ProjectionError):
                project(text, 'aarch64')


if __name__ == '__main__':
    unittest.main()
