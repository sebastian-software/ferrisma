"""Blank out comments and literals of Rust and C sources for the text checks."""
from functools import lru_cache
import re

TOKEN = re.compile(r'''
    (?P<comment>//[^\n]*|/\*(?:(?!/\*|\*/).|/\*(?:(?!/\*|\*/).)*\*/)*\*/)
  | \bb?r(?P<hashes>\#*)".*?"(?P=hashes)
  | "(?:\\.|[^"\\])*"
  | '(?:\\.[^'\n]*|[^'\\\n])'
''', re.S | re.X)


@lru_cache(maxsize=2)
def blank(source, literals=False):
    """The source with comments, and optionally literals, replaced by spaces.

    Line breaks and all other positions stay.
    """
    def replace(match):
        if match['comment'] is None and not literals:
            return match[0]
        return re.sub(r'[^\n]', ' ', match[0])
    return TOKEN.sub(replace, source)
