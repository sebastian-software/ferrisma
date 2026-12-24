"""Every C symbol the AVIF crates export carries the `ferrisma_` prefix by default (issue #497).

`tools/check_symbol_isolation.py` checks the compiled objects; this is the fast source check.
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]
UNPREFIXED = re.compile(r'#\[cfg_attr\((?:feature = "c-abi"|all\(debug_assertions, feature = "c-abi"\)), no_mangle\)\]')
PREFIXED = re.compile(
    r'#\[cfg_attr\(\s*(?:not\(feature = "c-abi"\)|all\(debug_assertions, not\(feature = "c-abi"\)\)),'
    r'\s*export_name = (?:"ferrisma_\w+"|concat!\("ferrisma_", [^\]]*\))\s*\)\]')
EXPORT = re.compile(r'(?m)^\s*#\[[^\]]*\b(?:no_mangle|export_name)\b[^\]]*\]')


def stray_exports(source):
    """Export attributes other than the two feature-dependent forms."""
    attributes = [match[0].strip() for match in EXPORT.finditer(source)]
    return [attribute for attribute in attributes
            if not UNPREFIXED.fullmatch(attribute) and not PREFIXED.fullmatch(attribute)]


class CAbiSymbolsTest(unittest.TestCase):
    def test_owned_sources_export_only_prefixed_symbols(self):
        sources = [path for tree in [ROOT / 'src', *sorted((ROOT / 'crates').glob('*/src'))]
                   for path in sorted(tree.rglob('*.rs'))]
        self.assertGreater(len(sources), 300)
        exports = 0
        for path in sources:
            source = path.read_text()
            exports += len(UNPREFIXED.findall(source))
            self.assertEqual(stray_exports(source), [], path.relative_to(ROOT))
        self.assertGreater(exports, 5000)

    def test_stray_exports_are_found(self):
        self.assertEqual(stray_exports('#[cfg_attr(feature = "c-abi", no_mangle)]\n'
                                       '#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_f")]'), [])
        for stray in ('#[no_mangle]', '#[unsafe(no_mangle)]', '#[export_name = "f"]',
                      '#[cfg_attr(not(feature = "c-abi"), export_name = "f")]',
                      '#[cfg_attr(target_arch = "aarch64", no_mangle)]'):
            self.assertEqual(stray_exports(f'    {stray}\nfn f() {{}}'), [stray])


if __name__ == '__main__':
    unittest.main()
