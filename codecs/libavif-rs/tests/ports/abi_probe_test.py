"""Regression tests for ABI layout probing of anonymous and bitfield records."""
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
import abi_probe  # noqa: E402
import check_aom_abi  # noqa: E402


class AbiProbeParsingTest(unittest.TestCase):
    def test_parse_multiline_and_ignored_alignment_fields(self):
        rust = """
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Dav1dPicAllocator {
    pub __dav1d_align_cookie: [crate::platform::Align16; 0],
    pub cookie: *mut core::ffi::c_void,
    pub alloc_picture_callback: Option<
        unsafe extern "C" fn(*mut Dav1dPicture, *mut core::ffi::c_void) -> core::ffi::c_int,
    >,
    pub release_picture_callback: Option<
        unsafe extern "C" fn(*mut Dav1dPicture, *mut core::ffi::c_void),
    >,
}
"""
        records = abi_probe.parse_rust_records(rust, ignore_field_prefixes=("__dav1d_align_",))
        self.assertEqual(len(records), 1)
        fields = records[0].regular_fields()
        self.assertEqual(
            [f.name for f in fields],
            ["cookie", "alloc_picture_callback", "release_picture_callback"],
        )

    def test_parse_bitfield_and_padding_attributes(self):
        rust = """
#[derive(Copy, Clone, BitfieldStruct)]
#[repr(C)]
pub struct MixedBitfields {
    pub before: core::ffi::c_int,
    #[bitfield(name = "flag", ty = "uint8_t", bits = "0..=0")]
    #[bitfield(name = "signed_val", ty = "int8_t", bits = "3..=7")]
    pub flag_signed_val: [u8; 1],
    #[bitfield(padding)]
    pub c2rust_padding: [u8; 3],
    pub after: core::ffi::c_int,
}
"""
        records = abi_probe.parse_rust_records(rust)
        self.assertEqual(len(records), 1)
        rec = records[0]
        self.assertTrue(rec.has_bitfields())
        self.assertEqual([f.name for f in rec.regular_fields()], ["before", "after"])
        bfs = rec.bitfield_entries()
        self.assertEqual(len(bfs), 2)
        self.assertEqual(bfs[0][0].name, "flag_signed_val")
        self.assertEqual((bfs[0][1].name, bfs[0][1].bit_start, bfs[0][1].bit_end, bfs[0][1].width), ("flag", 0, 0, 1))
        self.assertEqual((bfs[1][1].name, bfs[1][1].bit_start, bfs[1][1].bit_end, bfs[1][1].width), ("signed_val", 3, 7, 5))

    def test_unwrap_rust_type_and_wrapper_ops(self):
        self.assertEqual(abi_probe.unwrap_rust_type("C2RustUnnamed_2"), ("C2RustUnnamed_2", []))
        self.assertEqual(abi_probe.unwrap_rust_type("[C2RustUnnamed; 14]"), ("C2RustUnnamed", ["index"]))
        self.assertEqual(
            abi_probe.unwrap_rust_type("[[C2RustUnnamed_0; 2]; 3]"),
            ("C2RustUnnamed_0", ["index", "index"]),
        )
        self.assertEqual(abi_probe.unwrap_rust_type("*mut C2RustUnnamed_1"), ("C2RustUnnamed_1", ["deref"]))
        self.assertEqual(
            abi_probe.unwrap_rust_type("crate::platform::Aligned16<C2RustUnnamed>"),
            ("C2RustUnnamed", []),
        )
        self.assertEqual(
            abi_probe.apply_wrapper_ops("table", ["index"]),
            "(table)[0]",
        )
        self.assertEqual(
            abi_probe.member_access("(*((struct Outer *)0))", "delta"),
            "((struct Outer *)0)->delta",
        )
        self.assertEqual(
            abi_probe.member_access("((struct Outer *)0)->delta", "q"),
            "(((struct Outer *)0)->delta).q",
        )

    def test_parse_rust_statics_with_arrays_and_aligned_wrappers(self):
        rust = """
static mut av1_intra_prediction_edges: [C2RustUnnamed; 14] = [C2RustUnnamed { bits: [0; 1] }; 14];
static mut nodes: crate::platform::Aligned16<C2RustUnnamed_0> = crate::platform::Aligned16(C2RustUnnamed_0 { x: 0 });
"""
        statics = abi_probe.parse_rust_statics(rust)
        self.assertEqual(statics["C2RustUnnamed"], ("av1_intra_prediction_edges", ["index"]))
        self.assertEqual(statics["C2RustUnnamed_0"], ("nodes", []))

    def test_bitfield_test_values_signed_and_unsigned(self):
        self.assertEqual(abi_probe.bitfield_test_values(1, False), [1])
        self.assertEqual(abi_probe.bitfield_test_values(1, True), [-1])
        self.assertEqual(abi_probe.bitfield_test_values(3, False), [1, 7, 5])
        self.assertEqual(abi_probe.bitfield_test_values(5, True), [1, -1, -11])

    def test_compiled_units_and_recorded_units_match_one_to_one(self):
        recorded = [("a.c", "a.rs"), ("b.c", "b.rs")]
        self.assertEqual(abi_probe.pair_units([("b.c", 1), ("a.c", 2)], recorded), [(1, "b.rs"), (2, "a.rs")])
        for compiled in ([("a.c", 1)], [("a.c", 1), ("b.c", 2), ("c.c", 3)], [("a.c", 1), ("c.c", 2)],
                         [("a.c", 1), ("b.c", 2), ("b.c", 3)], []):
            with self.assertRaises(SystemExit):
                abi_probe.pair_units(compiled, recorded)
        with self.assertRaises(SystemExit):
            abi_probe.pair_units([("a.c", 1)], [("a.c", "a.rs"), ("a.c", "b.rs")])

    def test_parse_record_layouts_ignores_nested_subfields_and_parses_bitfields(self):
        dump = """
*** Dumping AST Record Layout
         0 | union yv12_buffer_config::(unnamed at /src/yv12.h:94:3)
         0 |   struct yv12_buffer_config::(anonymous at /src/yv12.h:95:5) 
         0 |     uint8_t * y_buffer
         8 |     uint8_t * u_buffer
        16 |     uint8_t * v_buffer
         0 |   uint8_t *[3] buffers
           | [sizeof=24, align=8]

*** Dumping AST Record Layout
         0 | struct Cross
     0:0-5 |   uint8_t a
    0:6-15 |   uint16_t cross
       7:- |   uint8_t 
     7:0-2 |   uint8_t tail
           | [sizeof=8, align=8]
"""
        by_loc, by_name = abi_probe.parse_record_layouts(dump)
        anon = by_loc[("/src/yv12.h", 94, 3)]
        self.assertEqual((anon.size, anon.align), (24, 8))
        self.assertEqual(len(anon.fields), 2)
        self.assertEqual([(f.offset, f.name) for f in anon.fields], [(0, None), (0, "buffers")])

        cross = by_name["struct Cross"]
        self.assertEqual((cross.size, cross.align), (8, 8))
        self.assertEqual(
            [(f.offset, f.bit_start, f.bit_end, f.name, f.is_zero_width) for f in cross.fields],
            [
                (0, 0, 5, "a", False),
                (0, 6, 15, "cross", False),
                (7, None, None, None, True),
                (7, 0, 2, "tail", False),
            ],
        )


@unittest.skipUnless(shutil.which("clang"), "clang is required for live AST/IR probe tests")
class AbiProbeClangTest(unittest.TestCase):
    def _run_unit(self, c_source, rust_source, module="m", extra_flags=(), std="-std=gnu11"):
        with tempfile.TemporaryDirectory() as td:
            td = Path(td)
            src = td / "unit.c"
            src.write_text(c_source)
            flags = ["clang", std, *extra_flags]
            ast = json.loads(
                subprocess.check_output(
                    flags + ["-Xclang", "-ast-dump=json", "-fsyntax-only", str(src)],
                    cwd=td,
                    stderr=subprocess.PIPE,
                )
            )
            recs = abi_probe.parse_rust_records(rust_source)
            statics = abi_probe.parse_rust_statics(rust_source)
            ast_index = abi_probe.index_ast(ast)
            resolved = abi_probe.resolve_records(recs, ast_index, rust_statics=statics)
            plan = abi_probe.build_unit_probes(
                module=module,
                unit_label="unit.rs",
                rust_records=recs,
                resolved_map=resolved,
                ast_index=ast_index,
                layout_dump_loader=lambda ft: abi_probe.dump_record_layouts(flags, src, td, ft),
                complete_layout_dump_loader=lambda: abi_probe.dump_record_layouts(flags, src, td, complete=True),
                bf_counter=[0],
            )
            scalar_vals, bf_results = ([], [])
            if plan["c_values"] or plan["bitfield_cases"]:
                scalar_vals, bf_results = abi_probe.evaluate_c_probes(
                    flags=flags,
                    source=src,
                    cwd=td,
                    probe_c_path=td / "probe.c",
                    probe_ir_path=td / "probe.ll",
                    symbol_name="test_abi_values",
                    c_values=plan["c_values"],
                    bitfield_cases=plan["bitfield_cases"],
                )
            expected, rust_lines, bf_checks = abi_probe.emit_rust_unit_checks(
                plan["c_scalar_checks"], scalar_vals, plan["direct_checks"], bf_results
            )
            return plan, resolved, dict(expected), "\n".join(rust_lines), bf_checks

    def test_nested_named_anonymous_records_match_clang(self):
        c_src = """
#include <stdint.h>
typedef struct Outer {
    int kind;
    struct {
        struct {
            uint8_t present;
            uint8_t res_log2;
        } q;
        struct {
            uint8_t present;
            uint8_t res_log2;
            uint8_t multi;
        } lf;
    } delta;
    union {
        struct {
            void *buf;
            uint64_t sz;
        } frame;
        char pad[32];
    } data;
    struct {
        uint16_t a;
        uint32_t b;
    } items[2];
} Outer;
"""
        rust_src = """
pub struct Outer {
    pub kind: core::ffi::c_int,
    pub delta: C2RustUnnamed_0,
    pub data: C2RustUnnamed_3,
    pub items: [C2RustUnnamed_5; 2],
}
pub struct C2RustUnnamed_0 {
    pub q: C2RustUnnamed_1,
    pub lf: C2RustUnnamed_2,
}
pub struct C2RustUnnamed_1 {
    pub present: uint8_t,
    pub res_log2: uint8_t,
}
pub struct C2RustUnnamed_2 {
    pub present: uint8_t,
    pub res_log2: uint8_t,
    pub multi: uint8_t,
}
pub union C2RustUnnamed_3 {
    pub frame: C2RustUnnamed_4,
    pub pad: [core::ffi::c_char; 32],
}
pub struct C2RustUnnamed_4 {
    pub buf: *mut core::ffi::c_void,
    pub sz: uint64_t,
}
pub struct C2RustUnnamed_5 {
    pub a: uint16_t,
    pub b: uint32_t,
}
"""
        plan, resolved, expected, _, _ = self._run_unit(c_src, rust_src)
        self.assertEqual(plan["skipped"], [])
        self.assertEqual(plan["checked_records"], 7)
        self.assertEqual(plan["anonymous_records"], 6)
        for name in [f"C2RustUnnamed_{i}" for i in range(6)]:
            self.assertIsNotNone(resolved[name].c_type)
            self.assertIn("__typeof__", resolved[name].c_type)
        self.assertEqual(expected["m::C2RustUnnamed_1.size"], 2)
        self.assertEqual(expected["m::C2RustUnnamed_2.multi"], 2)
        self.assertEqual(expected["m::C2RustUnnamed_3.size"], 32)
        self.assertEqual(expected["m::C2RustUnnamed_4.sz"], 8)
        self.assertEqual(expected["m::C2RustUnnamed_5.size"], 8)
        self.assertEqual(expected["m::C2RustUnnamed_5.b"], 4)

    def test_named_rust_record_of_an_unnamed_c_member_is_resolved_through_its_parent(self):
        c_src = "typedef struct Prop { int kind; union { int a; double b; } u; } Prop;\n"
        rust_src = """
pub struct Prop {
    pub kind: i32,
    pub u: PropValue,
}
pub union PropValue {
    pub a: i32,
    pub b: f64,
}
"""
        plan, resolved, expected, _, _ = self._run_unit(c_src, rust_src)
        self.assertEqual((plan["skipped"], plan["checked_records"], plan["anonymous_records"]), ([], 2, 1))
        self.assertIn("__typeof__", resolved["PropValue"].c_type)
        self.assertEqual((expected["m::PropValue.size"], expected["m::Prop.u"]), (8, 8))
        # A record that neither C nor a parent knows stays an error.
        with self.assertRaisesRegex(SystemExit, "Cannot resolve original C record: PropValue"):
            self._run_unit(c_src, rust_src.replace("pub u: PropValue", "pub u: [u64; 1]").replace("pub b:", "pub c:"))

    def test_named_rust_record_of_a_function_local_unnamed_c_record_is_resolved_by_its_fields(self):
        c_src = "int bits(float x);\nint bits(float x) { union { float f; int i; } v; v.f = x; return v.i; }\n"
        rust_src = """
pub union FloatBits {
    pub f: f32,
    pub i: i32,
}
"""
        plan, _, expected, _, _ = self._run_unit(c_src, rust_src)
        self.assertEqual((plan["skipped"], plan["checked_records"], plan["anonymous_records"]), ([], 1, 1))
        self.assertEqual((expected["m::FloatBits.size"], expected["m::FloatBits.i"]), (4, 0))

    def test_swapped_fields_of_the_same_size_are_not_checkable(self):
        c_src = "typedef struct Size { int width; int height; } Size;\n"
        rust_src = """
pub struct Size {
    pub height: i32,
    pub width: i32,
}
"""
        plan, _, _, _, _ = self._run_unit(c_src, rust_src)
        self.assertEqual(plan["checked_records"], 0)
        self.assertEqual(plan["skipped"], ["unit.rs::Size: height is not C's width, width is not C's height"])

    def test_fields_the_probe_cannot_read_are_reported(self):
        c_src = "typedef struct Size { int width; int height; } Size;\n"
        for visibility in ("pub(crate) ", "pub(in crate::types) ", ""):
            rust_src = f"""
pub struct Size {{
    pub width: i32,
    {visibility}height: i32,
}}
"""
            plan, _, _, _, _ = self._run_unit(c_src, rust_src)
            self.assertEqual(plan["checked_records"], 0)
            self.assertEqual(plan["skipped"], ["unit.rs::Size: the probe cannot read height"])

    def test_c11_unnamed_anonymous_members_flattened_and_probed(self):
        c_src = """
#include <stdint.h>
typedef struct Buffer {
    union {
        struct {
            int y_width;
            int uv_width;
        };
        int widths[2];
    };
    int tail;
} Buffer;
"""
        rust_src = """
pub struct Buffer {
    pub c2rust_unnamed: C2RustUnnamed,
    pub tail: core::ffi::c_int,
}
pub union C2RustUnnamed {
    pub c2rust_unnamed: C2RustUnnamed_0,
    pub widths: [core::ffi::c_int; 2],
}
pub struct C2RustUnnamed_0 {
    pub y_width: core::ffi::c_int,
    pub uv_width: core::ffi::c_int,
}
"""
        plan, _, expected, rust_code, _ = self._run_unit(c_src, rust_src)
        self.assertEqual(plan["skipped"], [])
        self.assertEqual(plan["checked_records"], 3)
        self.assertEqual(plan["anonymous_records"], 2)
        self.assertEqual(expected["m::Buffer.size"], 12)
        self.assertEqual(expected["m::Buffer.y_width"], 0)
        self.assertEqual(expected["m::Buffer.uv_width"], 4)
        self.assertEqual(expected["m::Buffer.widths"], 0)
        self.assertEqual(expected["m::Buffer.tail"], 8)
        self.assertEqual(expected["m::C2RustUnnamed.size"], 8)
        self.assertEqual(expected["m::C2RustUnnamed_0.uv_width"], 4)
        self.assertIn(
            "core::mem::offset_of!(m::Buffer, c2rust_unnamed) + core::mem::offset_of!(m::C2RustUnnamed, c2rust_unnamed) + core::mem::offset_of!(m::C2RustUnnamed_0, uv_width)",
            rust_code,
        )

    def test_bitfield_records_verify_size_align_offsets_and_byte_roundtrip(self):
        c_src = """
#include <stdint.h>
struct Mixed {
    int before;
    uint8_t a : 1;
    uint8_t : 2;
    uint8_t b : 3;
    uint16_t cross : 10;
    int16_t s : 5;
    int after;
};
static const struct {
    uint8_t needs_left : 1;
    uint8_t needs_top : 1;
    uint8_t needs_bottomleft : 1;
} edges[2] = {{1, 0, 1}, {0, 1, 0}};
"""
        rust_src = """
#[derive(Copy, Clone, BitfieldStruct)]
#[repr(C)]
pub struct Mixed {
    pub before: core::ffi::c_int,
    #[bitfield(name = "a", ty = "uint8_t", bits = "0..=0")]
    #[bitfield(name = "b", ty = "uint8_t", bits = "3..=5")]
    #[bitfield(name = "cross", ty = "uint16_t", bits = "6..=15")]
    #[bitfield(name = "s", ty = "int16_t", bits = "16..=20")]
    pub a_b_cross_s: [u8; 3],
    #[bitfield(padding)]
    pub c2rust_padding: [u8; 1],
    pub after: core::ffi::c_int,
}
#[derive(Copy, Clone, BitfieldStruct)]
#[repr(C)]
pub struct C2RustUnnamed {
    #[bitfield(name = "needs_left", ty = "uint8_t", bits = "0..=0")]
    #[bitfield(name = "needs_top", ty = "uint8_t", bits = "1..=1")]
    #[bitfield(name = "needs_bottomleft", ty = "uint8_t", bits = "2..=2")]
    pub bits: [u8; 1],
}
static mut edges: [C2RustUnnamed; 2] = [C2RustUnnamed { bits: [0; 1] }; 2];
"""
        plan, _, expected, rust_code, bf_checks = self._run_unit(c_src, rust_src, extra_flags=("-O0", "-g"))
        self.assertEqual(plan["skipped"], [])
        self.assertEqual(plan["checked_records"], 2)
        self.assertEqual(plan["anonymous_records"], 1)
        self.assertEqual(plan["bitfield_records"], 2)
        self.assertGreater(bf_checks, 0)

        # Non-bitfield fields and total layout of Mixed.
        self.assertEqual(expected["m::Mixed.size"], 12)
        self.assertEqual(expected["m::Mixed.alignment"], 4)
        self.assertEqual(expected["m::Mixed.before"], 0)
        self.assertEqual(expected["m::Mixed.after"], 8)

        # Bit offsets and exact packed bytes for cross-byte unsigned and signed bitfields.
        self.assertEqual(expected["m::Mixed.cross.bit_start"], 4 * 8 + 6)
        self.assertEqual(expected["m::Mixed.cross.bit_end"], 4 * 8 + 15)
        self.assertEqual(expected["m::Mixed.cross=1.bytes[4..6]"], 1 << 6)
        self.assertEqual(expected["m::Mixed.cross=341.bytes[4..6]"], 341 << 6)
        self.assertEqual(expected["m::Mixed.cross=341.read_back"], 341)
        self.assertEqual(expected["m::Mixed.s=-11.bytes[6..7]"], (-11) & 0x1F)
        self.assertEqual(expected["m::Mixed.s=-11.read_back"], (-11) & 0xFFFFFFFFFFFFFFFF)
        self.assertEqual(expected["m::Mixed.s=-11.c_bytes_to_rust_read"], (-11) & 0xFFFFFFFFFFFFFFFF)

        # File-scope static anonymous bitfield struct.
        self.assertEqual(expected["m::C2RustUnnamed.size"], 1)
        self.assertEqual(expected["m::C2RustUnnamed.needs_left=1.bytes[0..1]"], 1)
        self.assertEqual(expected["m::C2RustUnnamed.needs_top=1.bytes[0..1]"], 2)
        self.assertEqual(expected["m::C2RustUnnamed.needs_bottomleft=1.bytes[0..1]"], 4)

        # Generated Rust code includes both directions of roundtrip.
        self.assertIn("v.set_cross(341 as _)", rust_code)
        self.assertIn("from_c.s() as i64 as u64", rust_code)

    def test_packed_typedef_struct_and_function_local_anonymous_union(self):
        c_src = """
#include <stdint.h>
typedef struct packed_item {
    uint32_t mv;
    uint8_t ref;
} __attribute__((__packed__)) packed_item;
struct check_size { int x[(sizeof(packed_item) == 5) ? 1 : -1]; };

int helper(float f) {
    union {
        float as_float;
        int32_t as_int32;
    } u;
    u.as_float = f;
    return u.as_int32;
}
"""
        rust_src = """
#[repr(C, packed)]
pub struct packed_item {
    pub mv: uint32_t,
    pub ref_0: uint8_t,
}
#[repr(C)]
pub union C2RustUnnamed {
    pub as_float: core::ffi::c_float,
    pub as_int32: int32_t,
}
"""
        plan, _, expected, _, _ = self._run_unit(c_src, rust_src)
        self.assertEqual(plan["skipped"], [])
        self.assertEqual(plan["checked_records"], 2)
        self.assertEqual(plan["anonymous_records"], 1)
        self.assertEqual(expected["m::packed_item.size"], 5)
        self.assertEqual(expected["m::packed_item.alignment"], 1)
        self.assertEqual(expected["m::packed_item.ref"], 4)
        self.assertEqual(expected["m::C2RustUnnamed.size"], 4)
        self.assertEqual(expected["m::C2RustUnnamed.alignment"], 4)
        self.assertEqual(expected["m::C2RustUnnamed.as_float"], 0)
        self.assertEqual(expected["m::C2RustUnnamed.as_int32"], 0)

    def test_lowered_impl_bitfield_struct_is_probed(self):
        c_src = """
#include <stdint.h>
typedef struct TokenExtra {
    uint8_t token : 3;
    uint8_t reserved : 1;
    int8_t color_ctx : 4;
} TokenExtra;
"""
        rust_src = """
#[derive(Copy, Clone)]
#[repr(C)]
pub struct TokenExtra {
    pub token_reserved_color_ctx: [u8; 1],
}
impl TokenExtra {
    #[inline(always)]
    pub fn token(&self) -> uint8_t {
        self.token_reserved_color_ctx[0] & 0x07
    }
    #[inline(always)]
    pub fn set_token(&mut self, val: uint8_t) {
        self.token_reserved_color_ctx[0] = (self.token_reserved_color_ctx[0] & !0x07) | (val & 0x07);
    }
    #[inline(always)]
    pub fn reserved(&self) -> uint8_t {
        (self.token_reserved_color_ctx[0] >> 3) & 0x01
    }
    #[inline(always)]
    pub fn set_reserved(&mut self, val: uint8_t) {
        self.token_reserved_color_ctx[0] = (self.token_reserved_color_ctx[0] & !(0x01 << 3)) | ((val & 0x01) << 3);
    }
    #[inline(always)]
    pub fn color_ctx(&self) -> int8_t {
        (self.token_reserved_color_ctx[0] as int8_t) >> 4
    }
    #[inline(always)]
    pub fn set_color_ctx(&mut self, val: int8_t) {
        self.token_reserved_color_ctx[0] = (self.token_reserved_color_ctx[0] & !(0x0f << 4)) | (((val as u8) & 0x0f) << 4);
    }
}
"""
        plan, _, expected, rust_code, bf_checks = self._run_unit(c_src, rust_src)
        self.assertEqual(plan["skipped"], [])
        self.assertEqual(plan["checked_records"], 1)
        self.assertEqual(plan["bitfield_records"], 1)
        self.assertGreater(bf_checks, 0)
        self.assertEqual(expected["m::TokenExtra.size"], 1)
        self.assertEqual(expected["m::TokenExtra.alignment"], 1)
        self.assertEqual(expected["m::TokenExtra.token=5.bytes[0..1]"], 5)
        self.assertEqual(expected["m::TokenExtra.reserved=1.bytes[0..1]"], 8)
        self.assertEqual(expected["m::TokenExtra.color_ctx=-1.bytes[0..1]"], 0xF0)
        self.assertEqual(expected["m::TokenExtra.color_ctx=-1.read_back"], (-1) & 0xFFFFFFFFFFFFFFFF)
        self.assertIn("v.set_color_ctx(-1 as _)", rust_code)

    def test_macro_aligned_anonymous_union_member_is_probed(self):
        c_src = """
#include <stdint.h>
#define ALIGN(line, a) line __attribute__((aligned(a)))
typedef struct TaskCtx {
    int bx;
    ALIGN(union {
        int16_t cf_8bpc[16];
        int32_t cf_16bpc[16];
    }, 64);
    int tail;
} TaskCtx;
"""
        rust_src = """
#[repr(C)]
pub struct TaskCtx {
    pub bx: core::ffi::c_int,
    pub c2rust_unnamed: C2RustUnnamed,
    pub tail: core::ffi::c_int,
}
#[repr(C, align(64))]
pub union C2RustUnnamed {
    pub cf_8bpc: [int16_t; 16],
    pub cf_16bpc: [int32_t; 16],
}
"""
        plan, _, expected, _, _ = self._run_unit(c_src, rust_src)
        self.assertEqual(plan["skipped"], [])
        self.assertEqual(plan["checked_records"], 2)
        self.assertEqual(plan["anonymous_records"], 1)
        self.assertEqual(expected["m::TaskCtx.cf_8bpc"], 64)
        self.assertEqual(expected["m::TaskCtx.tail"], 128)
        self.assertEqual(expected["m::C2RustUnnamed.size"], 64)
        self.assertEqual(expected["m::C2RustUnnamed.alignment"], 64)

    def test_static_inline_function_local_anonymous_union_uses_complete_fallback(self):
        c_src = """
#include <stdint.h>
static inline int32_t bitcast_f32(float f) {
    union {
        float as_float;
        int32_t as_int32;
    } u;
    u.as_float = f;
    return u.as_int32;
}
"""
        rust_src = """
#[repr(C)]
pub union C2RustUnnamed {
    pub as_float: core::ffi::c_float,
    pub as_int32: int32_t,
}
"""
        plan, _, expected, _, _ = self._run_unit(c_src, rust_src, extra_flags=("-O2",))
        self.assertEqual(plan["skipped"], [])
        self.assertEqual(plan["checked_records"], 1)
        self.assertEqual(plan["anonymous_records"], 1)
        self.assertEqual(expected["m::C2RustUnnamed.size"], 4)
        self.assertEqual(expected["m::C2RustUnnamed.alignment"], 4)
        self.assertEqual(expected["m::C2RustUnnamed.as_float"], 0)
        self.assertEqual(expected["m::C2RustUnnamed.as_int32"], 0)

    def test_bitfield_probes_compile_under_strict_c99_and_missing_prototypes_errors(self):
        # Mirrors dav1d's ipred_prepare_tmpl.c (probe-4.c) compiled with meson's
        # strict warning-as-error flags (-std=c99 -Wstrict-prototypes
        # -Werror=missing-prototypes -Werror=missing-variable-declarations).
        c_src = """
#include <stdint.h>
static const struct {
    uint8_t needs_left : 1;
    uint8_t needs_top : 1;
    uint8_t needs_topleft : 1;
    uint8_t needs_topright : 1;
    uint8_t needs_bottomleft : 1;
} av1_intra_prediction_edges[2] = {
    { .needs_top = 1, .needs_left = 1 },
    { .needs_bottomleft = 1 },
};
"""
        rust_src = """
#[derive(Copy, Clone, BitfieldStruct)]
#[repr(C)]
pub struct C2RustUnnamed {
    #[bitfield(name = "needs_left", ty = "uint8_t", bits = "0..=0")]
    #[bitfield(name = "needs_top", ty = "uint8_t", bits = "1..=1")]
    #[bitfield(name = "needs_topleft", ty = "uint8_t", bits = "2..=2")]
    #[bitfield(name = "needs_topright", ty = "uint8_t", bits = "3..=3")]
    #[bitfield(name = "needs_bottomleft", ty = "uint8_t", bits = "4..=4")]
    pub needs_left_needs_top_needs_topleft_needs_topright_needs_bottomleft: [u8; 1],
}
static mut av1_intra_prediction_edges: [C2RustUnnamed; 2] = [C2RustUnnamed {
    needs_left_needs_top_needs_topleft_needs_topright_needs_bottomleft: [0; 1],
}; 2];
"""
        strict_flags = (
            "-Wall",
            "-Wextra",
            "-Wundef",
            "-Werror=vla",
            "-Wstrict-prototypes",
            "-Werror=missing-prototypes",
            "-Werror=missing-variable-declarations",
            "-Wshorten-64-to-32",
            "-fvisibility=hidden",
            "-ffp-contract=off",
            "-O0",
            "-g",
        )
        plan, _, expected, _, bf_checks = self._run_unit(
            c_src, rust_src, extra_flags=strict_flags, std="-std=c99"
        )
        self.assertEqual(plan["skipped"], [])
        self.assertEqual(plan["checked_records"], 1)
        self.assertEqual(plan["anonymous_records"], 1)
        self.assertEqual(plan["bitfield_records"], 1)
        self.assertGreater(bf_checks, 0)
        self.assertEqual(expected["m::C2RustUnnamed.size"], 1)
        self.assertEqual(expected["m::C2RustUnnamed.alignment"], 1)
        self.assertEqual(expected["m::C2RustUnnamed.needs_left=1.bytes[0..1]"], 1)
        self.assertEqual(expected["m::C2RustUnnamed.needs_top=1.bytes[0..1]"], 2)
        self.assertEqual(expected["m::C2RustUnnamed.needs_topleft=1.bytes[0..1]"], 4)
        self.assertEqual(expected["m::C2RustUnnamed.needs_topright=1.bytes[0..1]"], 8)
        self.assertEqual(expected["m::C2RustUnnamed.needs_bottomleft=1.bytes[0..1]"], 16)

    def test_emit_c_bitfield_probes_declares_prototypes_for_external_functions(self):
        case = abi_probe.BitfieldCase(
            label="m::S.flag=1",
            c_type="struct S",
            c_field="flag",
            rust_module="m",
            rust_type="S",
            rust_field_path=[],
            rust_bf_name="flag",
            is_signed=False,
            is_bool=False,
            value=1,
            span_start=0,
            span_len=1,
            chunks=[(0, 1, "abi_bf_bytes_0_0")],
            read_fn="abi_bf_read_0",
        )
        emitted = abi_probe.emit_c_bitfield_probes([case])
        self.assertIn("unsigned long long abi_bf_bytes_0_0(void);\nunsigned long long abi_bf_bytes_0_0(void) {", emitted)
        self.assertIn("unsigned long long abi_bf_read_0(void);\nunsigned long long abi_bf_read_0(void) {", emitted)

    def test_owned_avif_sources_contain_no_darwin_libc_records(self):
        # Single-tree owned AVIF crates must not retain Darwin-only libc record
        # definitions (__sFILE, _RuneLocale, _opaque_pthread_*, etc.) that fail
        # cross-OS ABI probing on Linux (issues #643-#649).
        root = Path(__file__).resolve().parents[2]
        src_dirs = [
            root / "src",
            root / "crates/dav1d/src",
            root / "crates/aom/src",
            root / "crates/sharpyuv/src",
        ]
        forbidden_prefixes = (
            "__darwin_",
            "_opaque_pthread_",
            "_Rune",
            "__sFILE",
        )
        forbidden_exact = {"__sbuf"}
        offenders = []
        for src_dir in src_dirs:
            for path in sorted(src_dir.rglob("*.rs")):
                text = path.read_text(encoding="utf-8")
                seen = set()
                for rec in abi_probe.parse_rust_records(text):
                    if rec.name in forbidden_exact or rec.name.startswith(forbidden_prefixes):
                        key = (rec.kind, rec.name)
                        seen.add(key)
                        offenders.append(f"{path.relative_to(root)}: {rec.kind} {rec.name}")
                for match in re.finditer(r"^\s*pub (struct|union) (\w+)\b", text, re.M):
                    kind, name = match.groups()
                    if (kind, name) not in seen and (name in forbidden_exact or name.startswith(forbidden_prefixes)):
                        offenders.append(f"{path.relative_to(root)}: {kind} {name}")
        self.assertEqual(offenders, [], "Found Darwin-only libc records in owned AVIF crates:\n" + "\n".join(offenders))

    def test_statics_name_the_type_of_an_unnamed_record_at_any_visibility(self):
        for visibility in ('', 'pub ', 'pub(crate) ', 'pub(super) '):
            source = f'{visibility}static lookup: [PartitionContextLookup; 22] = [];\n'
            self.assertEqual(abi_probe.parse_rust_statics(source)['PartitionContextLookup'][0], 'lookup')

    def test_records_in_a_module_without_a_c_unit_are_reported(self):
        unit = {'aom::av1::common::blockd'}
        for text in ('pub(crate) static table: [i16; 2] = [0, 1];\n// struct Not {}\n',
                     'static text: &str = r#"\nstruct Comment {}\n"#;\n', 'fn f(union: i32) -> i32 {\n    union + 1\n}\n'):
            self.assertEqual(check_aom_abi.unprobed_records({Path('av1/common/filter.rs'): text}, set()), [])
        lost = ['aom::av1::common::blockd::Lost']
        for text in ('#[repr(C)] pub(crate) struct Lost { pub a: i32 }\n', 'pub struct Lost { pub a: i32 }\nfn f() {\n}\n',
                     '/*\npub struct Lost {\n    pub a: i32,\n}\n*/\nstruct Lost {\n    a: i32,\n}\n', 'pub struct\nLost(i32);\n'):
            self.assertEqual(check_aom_abi.unprobed_records({Path('av1/common/blockd.rs'): text}, unit), lost, text)
        for visibility in ('pub ', 'pub(crate) ', 'pub(super) ', ''):
            for kind in ('struct', 'union'):
                record = f'#[repr(C)]\n{visibility}{kind} Lost {{\n    pub above: i8,\n}}\n'
                sources = {Path('av1/common/mv.rs'): record, Path('av1/common/blockd.rs'): record}
                # The probe of a C unit reads only `pub` records, so the others are lost there too.
                self.assertEqual(check_aom_abi.unprobed_records(sources, unit),
                                 [*(lost if visibility != 'pub ' else []),
                                  'aom::av1::common::mv::Lost'])

    def test_macro_expanded_nested_anonymous_union_and_struct(self):
        # Mirrors libaom's `aom_codec_pkt_list_decl(256)` macro in av1_cx_iface.c,
        # where an outer anonymous union and inner anonymous struct share the
        # same macro expansion location.
        c_src = """
struct pkt_head { unsigned int cnt; unsigned int max; };
struct pkt_item { int kind; long value; };
#define PKT_LIST_DECL(n)           \\
  union {                          \\
    struct pkt_head head;          \\
    struct {                       \\
      struct pkt_head head;        \\
      struct pkt_item pkts[n];     \\
    } alloc;                       \\
  }
struct alg_priv {
  int tag;
  PKT_LIST_DECL(4) pkt_list;
  int tail;
};
"""
        rust_src = """
#[repr(C)]
pub struct pkt_head {
    pub cnt: core::ffi::c_uint,
    pub max: core::ffi::c_uint,
}
#[repr(C)]
pub struct pkt_item {
    pub kind: core::ffi::c_int,
    pub value: core::ffi::c_long,
}
#[repr(C)]
pub union C2RustUnnamed_11 {
    pub head: pkt_head,
    pub alloc: C2RustUnnamed_12,
}
#[repr(C)]
pub struct C2RustUnnamed_12 {
    pub head: pkt_head,
    pub pkts: [pkt_item; 4],
}
#[repr(C)]
pub struct alg_priv {
    pub tag: core::ffi::c_int,
    pub pkt_list: C2RustUnnamed_11,
    pub tail: core::ffi::c_int,
}
"""
        plan, _, expected, _, _ = self._run_unit(c_src, rust_src)
        self.assertEqual(plan["skipped"], [])
        self.assertEqual(plan["checked_records"], 5)
        self.assertEqual(plan["anonymous_records"], 2)
        self.assertIn("m::C2RustUnnamed_11.alloc", expected)
        self.assertIn("m::C2RustUnnamed_12.pkts", expected)
        self.assertEqual(expected["m::C2RustUnnamed_11.alloc"], 0)
        self.assertGreater(expected["m::C2RustUnnamed_12.pkts"], 0)

    def test_macro_expanded_multiple_declarators_preserve_record_association(self):
        c_src = """
#define DECL_GROUP                                     \\
  static struct { int a; } first;                      \\
  static union { char b; int c; } second, third;
DECL_GROUP
"""
        rust_src = """
#[repr(C)]
pub struct C2RustUnnamed {
    pub a: core::ffi::c_int,
}
#[repr(C)]
pub union C2RustUnnamed_0 {
    pub b: core::ffi::c_char,
    pub c: core::ffi::c_int,
}
static mut first: C2RustUnnamed = C2RustUnnamed { a: 0 };
static mut second: C2RustUnnamed_0 = C2RustUnnamed_0 { c: 0 };
static mut third: C2RustUnnamed_0 = C2RustUnnamed_0 { c: 0 };
"""
        plan, _, expected, _, _ = self._run_unit(c_src, rust_src)
        self.assertEqual(plan["skipped"], [])
        self.assertEqual(plan["checked_records"], 2)
        self.assertEqual(plan["anonymous_records"], 2)
        self.assertEqual(expected["m::C2RustUnnamed.a"], 0)
        self.assertEqual(expected["m::C2RustUnnamed_0.b"], 0)
        self.assertEqual(expected["m::C2RustUnnamed_0.c"], 0)

        # Verify Clang's actual `union (unnamed union at ...)` spelling and
        # comma-separated top-level VarDecls both resolve to the union record.
        self.assertEqual(
            abi_probe._qualtype_tag("union (unnamed union at test.c:3:1)"),
            "union",
        )
        self.assertEqual(
            abi_probe._qualtype_tag("struct (anonymous struct at test.c:2:1)"),
            "struct",
        )
        with tempfile.TemporaryDirectory() as tmp:
            unit = Path(tmp) / "m.c"
            unit.write_text(c_src)
            ast = json.loads(
                subprocess.check_output(
                    ["clang", "-std=gnu11", "-Xclang", "-ast-dump=json", "-fsyntax-only", str(unit)],
                    cwd=tmp,
                    stderr=subprocess.PIPE,
                )
            )
            index = abi_probe.index_ast(ast)
            self.assertEqual(index["top_level_vars"]["first"][1]["tagUsed"], "struct")
            self.assertEqual(index["top_level_vars"]["second"][1]["tagUsed"], "union")
            self.assertEqual(index["top_level_vars"]["third"][1]["tagUsed"], "union")
            self.assertIs(
                index["top_level_vars"]["second"][1],
                index["top_level_vars"]["third"][1],
            )


if __name__ == "__main__":
    unittest.main()
