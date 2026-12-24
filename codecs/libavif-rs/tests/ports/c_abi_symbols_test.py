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
EXTERN_BLOCK = re.compile(r'(?m)^[ \t]*(?:unsafe )?extern(?: "[^"]+")? \{')
# The allocation tests of the SharpYUV adapter replace these two libc functions.
SUBSTITUTED = {'sharp_test_malloc': 'malloc', 'sharp_test_free': 'free'}


def symbol_items(source):
    """{position of an item: (item name, {kind: attribute}, attributes of another form or name)}."""
    items = {}
    for match in ATTRIBUTE.finditer(source):
        attribute = match[1]
        position = OTHER_ATTRIBUTES.match(source, match.end()).end()
        item = ITEM.match(source, position)
        name, kinds, problems = items.setdefault(position, (item and item[1], {}, []))
        prefixed = PREFIXED.fullmatch(attribute)
        substituted = re.search(r'link_name = "(\w+)"', attribute)
        symbol = (prefixed[1] or prefixed[2]) if prefixed else SUBSTITUTED.get(substituted and substituted[1])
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
        if wrong or set(kinds) not in ({'no_mangle', 'export'}, {'link'}) or len(conditions) > 1:
            problems.append(name)
    return problems


def port_symbols(source):
    """The symbols that a source exports or links under the prefix."""
    return {name for name, kinds, _ in symbol_items(source).values() if kinds and name not in SUBSTITUTED.values()}


def unlinked_declarations(source, symbols):
    """Declarations of the port's own symbols in `extern` blocks without the `link_name` attribute."""
    linked = {position for position, (_, kinds, _) in symbol_items(source).items() if 'link' in kinds}
    return [item[1] for block in EXTERN_BLOCK.finditer(source)
            for item in ITEM.finditer(source, block.end(), source.index('}', block.end()))
            if item[1] in symbols and item.start() not in linked]


class CAbiSymbolsTest(unittest.TestCase):
    def test_owned_sources_name_every_symbol_after_its_item(self):
        sources = [path for tree in [ROOT / 'src', *sorted((ROOT / 'crates').glob('*/src'))]
                   for path in sorted(tree.rglob('*.rs'))]
        self.assertGreater(len(sources), 300)
        texts = {path.relative_to(ROOT): path.read_text() for path in sources}
        symbols = set().union(*map(port_symbols, texts.values()))
        self.assertGreater(len(symbols), 5000)
        for path, source in texts.items():
            self.assertEqual(attribute_problems(source), [], path)
            self.assertEqual(unlinked_declarations(source, symbols), [], path)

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
        for stray in ('#[no_mangle]', '#[unsafe(no_mangle)]', '#[export_name = "f"]', '#[link_name = "g"]',
                      '#[cfg_attr(target_arch = "aarch64", no_mangle)]'):
            self.assertEqual(attribute_problems(f'    {stray}\n    fn f() {{}}'), ['f'])

    def test_unlinked_declarations_are_found(self):
        link = '    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_f")]\n'
        source = f'extern "C" {{\n    fn malloc(n: usize) -> *mut c_void;\n{link}    fn f(x: i32);\n}}\nfn g() {{}}\n'
        self.assertEqual(unlinked_declarations(source, {'f', 'g'}), [])
        self.assertEqual(unlinked_declarations(source.replace(link, ''), {'f', 'g'}), ['f'])
        self.assertEqual(unlinked_declarations(source.replace(link + '    fn f(x: i32)', '    static mut f: i32'), {'f'}), ['f'])


if __name__ == '__main__':
    unittest.main()
