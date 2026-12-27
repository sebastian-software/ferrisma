"""The C symbol attributes of the AVIF crates (issue #497). Only libaom still has any.

By default every exported symbol is `ferrisma_<item name>`, and every
declaration links the symbol of its own name, unless an external library
defines it. `tools/check_symbol_isolation.py`
checks the compiled objects; this is the fast source check.
"""
from functools import lru_cache
from pathlib import Path
import re
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
import check_aom_dispatch as dispatch  # noqa: E402
from source_text import blank  # noqa: E402

UNPREFIXED = re.compile(r'#\[cfg_attr\((?:feature = "c-abi"|all\(debug_assertions, feature = "c-abi"\)), no_mangle\)\]')
PREFIXED = re.compile(
    r'#\[cfg_attr\(\s*(?:not\(feature = "c-abi"\)|all\(debug_assertions, not\(feature = "c-abi"\)\)),'
    r'\s*(?:export|link)_name = (?:"ferrisma_(\w+)"|concat!\("ferrisma_", stringify!\((\$\w+)\)\))\s*\)\]')
ATTRIBUTE = re.compile(r'(#\[[^\]]*\b(?:no_mangle|export_name|link_name)\b[^\]]*\])')
OTHER_ATTRIBUTES = re.compile(r'(?:\s*#\[(?:[^\[\]]|\[[^\]]*\])*\])*\s*')
ITEM = re.compile(r'(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:unsafe\s+)?(?:extern\s+"[^"]+"\s+)?'
                  r'(?:fn|static(?:\s+mut)?)\s+(\$?\w+)')
EXTERN_BLOCK = re.compile(r'\bextern(?:\s+"[^"]+")?\s*\{')
# Functions that exist only in builds with debug assertions.
DEBUG_ONLY = {'aom_is_pyramid_valid', 'aom_is_corner_list_valid'}
# Names that the C library or the operating system defines.
EXTERNAL = set("""
    AcquireSRWLockExclusive GetCurrentProcess GetSystemInfo InitializeConditionVariable InitializeSRWLock
    K32GetProcessMemoryInfo ReleaseSRWLockExclusive SleepConditionVariableSRW VirtualAlloc VirtualFree VirtualProtect
    WakeAllConditionVariable WakeConditionVariable __acrt_iob_func __assert_fail __assert_rtn __stderrp __stdoutp
    _aligned_free _aligned_malloc _errno _fseeki64 _ftelli64 _time64 abort abs atoi calloc ceil ceilf cos exp exp2f
    expf fabs fclose fedisableexcept feenableexcept feof ferror fgetc floor floorf fmax fmaxf fminf fopen fprintf
    fread free fscanf fseek fwrite getenv isprint llabs log log10 log10f log1p log1pf log2 log2f logf lrint lround
    malloc memcmp memcpy memmove memset pow powf printf qsort rand realloc rint round roundf snprintf sqrt sqrtf
    stderr stdout strchr strcmp strlen strncmp strncpy strtol strtoll strtoul strtoull sysctlbyname tanh ungetc
    vfprintf vsnprintf
""".split())
EXTERNAL_PREFIX = re.compile(r'pthread_')


@lru_cache(maxsize=1)
def symbol_items(source):
    """{position of an item: (item name, {kind: attribute}, attributes of another form or name)}."""
    items = {}
    source = blank(source)
    for match in ATTRIBUTE.finditer(source):
        attribute = match[1]
        position = OTHER_ATTRIBUTES.match(source, match.end()).end()
        item = ITEM.match(source, position)
        name, kinds, problems = items.setdefault(position, (item and item[1], {}, []))
        prefixed = PREFIXED.fullmatch(attribute)
        symbol = (prefixed[1] or prefixed[2]) if prefixed else None
        if UNPREFIXED.fullmatch(attribute):
            kinds['no_mangle'] = attribute
        elif symbol is None or symbol != name:
            problems.append(attribute)
        else:
            kinds['link' if 'link_name' in attribute else 'export'] = attribute
    return items


def attribute_problems(source):
    """Items with a symbol attribute of another form or name, or with only one of the two export attributes."""
    problems = []
    for name, kinds, wrong in symbol_items(source).values():
        conditions = {'debug_assertions' in kinds[kind] for kind in ('no_mangle', 'export') if kind in kinds}
        debug = any('debug_assertions' in attribute for attribute in kinds.values())
        if (wrong or set(kinds) not in ({'no_mangle', 'export'}, {'link'}) or len(conditions) > 1
                or debug != (name in DEBUG_ONLY)):
            problems.append(name)
    return problems


def exported_names(source):
    """Items with both export attributes, and the names given to macros that write such items."""
    code = blank(source, literals=True)
    names, macros = set(), set()
    for position, (name, kinds, _) in symbol_items(source).items():
        if {'no_mangle', 'export'} <= kinds.keys():
            if name.startswith('$'):
                macros.add(re.findall(r'\bmacro_rules!\s*(\w+)', code[:position])[-1])
            else:
                names.add(name)
    for start, end in dispatch.spans(code)[1]:
        if re.match(r'\w+', code[start:end])[0] in macros:
            names.update(re.findall(r'\w+', code[start:end]))
    return names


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
    """Declarations in `extern` blocks without `link_name` that no external library defines."""
    code = blank(source, literals=True)
    source = blank(source)
    linked = {position for position, (_, kinds, _) in symbol_items(source).items() if 'link' in kinds}
    return [item[1] for block in EXTERN_BLOCK.finditer(source)
            for item in ITEM.finditer(code, block.end(), block_end(code, block.end()))
            if item.start() not in linked and not is_external(item[1])]


class CAbiSymbolsTest(unittest.TestCase):
    def test_owned_sources_name_every_symbol_after_its_item(self):
        paths = [path for path in sorted(ROOT.rglob('*.rs'))
                 # `oracle` declares the functions of the original C library on purpose.
                 # The package of `examples` has no `c-abi` feature, so they link one name.
                 if path.relative_to(ROOT).parts[0] not in ('build', 'examples', 'oracle', 'target', 'tools', 'upstream')
                 # It defines and links the unprefixed names on purpose.
                 and path != ROOT / 'tests/symbol_isolation.rs'
                 and not path.is_relative_to(ROOT / 'crates/dav1d/src')]
        exports, linked = set(), 0
        for path in paths:
            source, name = path.read_text(), path.relative_to(ROOT).as_posix()
            self.assertEqual(attribute_problems(source), [], name)
            self.assertEqual(unlinked_declarations(source), [], name)
            for item, kinds, _ in symbol_items(source).values():
                linked += 'link' in kinds
                exports |= {item} if 'export' in kinds else set()
        self.assertGreater(len(exports), 4100)
        # Not the count itself: it falls when modules call each other directly.
        self.assertGreater(linked, 700)
        self.assertEqual([name for name in exports if is_external(name)], [])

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

    def test_shared_items_and_dispatched_kernels_have_their_c_symbols(self):
        exported, public = set(), re.compile(r'(?m)^pub (?:(?:unsafe )?(?:extern "C-unwind" )?fn|static(?: mut)?) (\w+)')
        for path in sorted((ROOT / 'crates/aom/src').rglob('*.rs')):
            source = path.read_text()
            names = exported_names(source)
            exported |= names
            # What the units share is what C shares between its files.
            if path.is_relative_to(ROOT / 'crates/aom/src/libaom'):
                self.assertEqual([name for name in public.findall(blank(source)) if name not in names], [], path.name)
        for platform in dispatch.TARGETS:
            symbols = dispatch.dispatch_symbols(platform)
            self.assertGreater(len(symbols), 900)
            self.assertEqual('aom_arm_cpu_caps' in symbols, platform == 'macos')
            self.assertEqual(sorted(symbols - exported), [], platform)

    def test_exports_of_functions_and_macros_are_found(self):
        plain = '#[cfg_attr(feature = "c-abi", no_mangle)]\n'
        function = plain + '#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_f")]\npub fn f() {}\n'
        export = plain + '#[cfg_attr(not(feature = "c-abi"), export_name = concat!("ferrisma_", stringify!($name)))]\n'
        macro = f'macro_rules! kernel {{ ($name:ident, $n:expr) => {{ {export}pub fn $name() {{}} }}; }}\nkernel!(g, 8);\n'
        self.assertEqual(exported_names(function), {'f'})
        self.assertIn('g', exported_names(macro))
        self.assertNotIn('f', exported_names('pub fn f() {}\n' + macro))
        self.assertNotIn('g', exported_names(macro.replace(export, '')))

    def test_other_symbol_attributes_are_found(self):
        plain = '#[cfg_attr(feature = "c-abi", no_mangle)]'
        export = '#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_f")]'
        link = export.replace('export_name', 'link_name')
        for source in (f'{plain}\n{export}\npub unsafe extern "C" fn f() {{}}',
                       f'{plain}\n{export}\n#[inline(never)] // Comment.\nfn f() {{}}',
                       f'{plain}\n{export}\npub static mut f: i32 = 0;',
                       f'extern "C" {{\n    {link}\n    fn f();\n}}'):
            self.assertEqual(attribute_problems(source), [], source)
            for changed in (source.replace('ferrisma_f', 'ferrisma_g'), source.replace('ferrisma_f', 'f'),
                            source.replace(f'{plain}\n', ''), source.replace(f'{export}\n', ''),
                            source.replace('(feature = "c-abi", no_mangle)',
                                           '(all(debug_assertions, feature = "c-abi"), no_mangle)')):
                self.assertEqual(attribute_problems(changed), ['f'] if changed != source else [], changed)
            debug = source.replace('not(feature = "c-abi")', 'all(debug_assertions, not(feature = "c-abi"))')
            debug = debug.replace('cfg_attr(feature = "c-abi"', 'cfg_attr(all(debug_assertions, feature = "c-abi")')
            self.assertIn('debug_assertions', debug)
            self.assertEqual(attribute_problems(debug), ['f'], debug)
        for stray in ('#[no_mangle]', '#[unsafe(no_mangle)]', '#[export_name = "f"]', '#[link_name = "g"]',
                      '#[cfg_attr(target_arch = "aarch64", no_mangle)]'):
            self.assertEqual(attribute_problems(f'    {stray}\n    fn f() {{}}'), ['f'])

    def test_unlinked_declarations_are_found(self):
        link = '    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_f")]\n'
        source = f'extern "C" {{\n    fn malloc(n: usize) -> *mut c_void;\n{link}    fn f(x: i32);\n}}\nfn g() {{}}\n'
        self.assertEqual(unlinked_declarations(source), [])
        self.assertEqual(unlinked_declarations(source.replace(link, '')), ['f'])
        self.assertEqual(unlinked_declarations(source.replace(link + '    fn f(x: i32)', '    static mut f: i32')), ['f'])
        for declaration in ('#[cfg(test)] extern "C" { fn f() -> i32; }', 'mod tests { unsafe extern "C" { fn f(); } }',
                            'extern "C" {\n    // A comment with }.\n    fn f();\n}', 'extern\n"C"\n{ /* } */ static f: i32; }',
                            'extern "C" {\n    #[doc = "Context { }"]\n    fn f();\n}'):
            self.assertEqual(unlinked_declarations(declaration), ['f'], declaration)
        self.assertEqual(unlinked_declarations('extern "C" { static free: [u8; { 4 * 4 }]; fn f(); }'), ['f'])
        self.assertEqual(unlinked_declarations('extern "C" {\n    #[doc = "The static table"]\n    fn free();\n}'), [])
        self.assertEqual(attribute_problems('#[inline] #[no_mangle] fn f() {}'), ['f'])
        macro = 'extern "C" {\n    $(#[cfg_attr(not(feature = "c-abi"), link_name = concat!("ferrisma_", stringify!($name)))] fn $name();)*\n}\n'
        self.assertEqual(attribute_problems(macro) + unlinked_declarations(macro), [])
        self.assertEqual(unlinked_declarations('extern "C" {\n    $(fn $name();)*\n}\n'), ['$name'])


if __name__ == '__main__':
    unittest.main()
