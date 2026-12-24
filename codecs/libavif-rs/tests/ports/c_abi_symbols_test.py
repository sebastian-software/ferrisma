"""The C symbol attributes of the AVIF crates (issue #497).

By default every exported symbol is `ferrisma_<item name>`, and every
declaration links the symbol of its own name. `tools/check_symbol_isolation.py`
checks the compiled objects; this is the fast source check.
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]
UNPREFIXED = re.compile(r'#\[cfg_attr\((?:feature = "c-abi"|all\(debug_assertions, feature = "c-abi"\)), no_mangle\)\]')
PREFIXED = re.compile(
    r'#\[cfg_attr\(\s*(?:not\(feature = "c-abi"\)|all\(debug_assertions, not\(feature = "c-abi"\)\)),'
    r'\s*(?:export|link)_name = (?:"ferrisma_(\w+)"|concat!\("ferrisma_", stringify!\((\$\w+)\)\))\s*\)\]')
ATTRIBUTE = re.compile(r'(?m)^[ \t]*(#\[[^\]]*\b(?:no_mangle|export_name|link_name)\b[^\]]*\])')
OTHER_ATTRIBUTES = re.compile(r'(?:\s*(?:#\[(?:[^\[\]]|\[[^\]]*\])*\]|//[^\n]*))*\s*')
ITEM = re.compile(r'(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:unsafe\s+)?(?:extern\s+"[^"]+"\s+)?'
                  r'(?:fn|static(?:\s+mut)?)\s+(\$?\w+)')
# The allocation tests of the SharpYUV adapter replace these two libc functions.
SUBSTITUTED = {'sharp_test_malloc': 'malloc', 'sharp_test_free': 'free'}


def attribute_problems(source):
    """Symbol attributes of another form, or for another name than their item's."""
    problems = []
    for match in ATTRIBUTE.finditer(source):
        attribute = match[1]
        if UNPREFIXED.fullmatch(attribute):
            continue
        item = ITEM.match(source, OTHER_ATTRIBUTES.match(source, match.end()).end())
        prefixed = PREFIXED.fullmatch(attribute)
        substituted = re.search(r'link_name = "(\w+)"', attribute)
        symbol = (prefixed[1] or prefixed[2]) if prefixed else SUBSTITUTED.get(substituted and substituted[1])
        if symbol is None or not item or item[1] != symbol:
            problems.append(attribute)
    return problems


class CAbiSymbolsTest(unittest.TestCase):
    def test_owned_sources_name_every_symbol_after_its_item(self):
        sources = [path for tree in [ROOT / 'src', *sorted((ROOT / 'crates').glob('*/src'))]
                   for path in sorted(tree.rglob('*.rs'))]
        self.assertGreater(len(sources), 300)
        exports = 0
        for path in sources:
            source = path.read_text()
            exports += len(UNPREFIXED.findall(source))
            self.assertEqual(attribute_problems(source), [], path.relative_to(ROOT))
        self.assertGreater(exports, 5000)

    def test_other_symbol_names_are_found(self):
        export = '#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_f")]'
        link = export.replace('export_name', 'link_name')
        for source in (f'#[cfg_attr(feature = "c-abi", no_mangle)]\n{export}\npub unsafe extern "C" fn f() {{}}',
                       f'{export}\n#[inline(never)] // Comment.\nfn f() {{}}', f'{export}\npub static mut f: i32 = 0;',
                       f'extern "C" {{\n    {link}\n    fn f();\n}}'):
            self.assertEqual(attribute_problems(source), [], source)
            for changed in (source.replace('ferrisma_f', 'ferrisma_g'), source.replace('ferrisma_f', 'f')):
                self.assertEqual(len(attribute_problems(changed)), 1, changed)
        for stray in ('#[no_mangle]', '#[unsafe(no_mangle)]', '#[export_name = "f"]', '#[link_name = "g"]',
                      '#[cfg_attr(target_arch = "aarch64", no_mangle)]'):
            self.assertEqual(attribute_problems(f'    {stray}\n    fn f() {{}}'), [stray])


if __name__ == '__main__':
    unittest.main()
