"""Blank out comments and literals of Rust and C sources for the text checks."""
from functools import lru_cache
import re

# The lookahead only makes the search faster.
TOKEN = re.compile(r'''(?=[/"'bcr])(?:
    (?P<line>//[^\n]*)
  | (?P<block>/\*)
  | \b[bc]?r(?P<hashes>\#*)".*?"(?P=hashes)
  | "(?:\\.|[^"\\])*"
  | '(?:\\.[^'\n]*|[^'\\\n])'
)''', re.S | re.X)
DELIMITER = re.compile(r'/\*|\*/')


def comment_end(source, start, nested):
    """The end of the block comment at `start`; Rust nests them, C does not."""
    if not nested:
        return source.index('*/', start + 2) + 2
    depth = 1
    for match in DELIMITER.finditer(source, start + 2):
        depth += -1 if match[0] == '*/' else 1
        if depth == 0:
            return match.end()
    raise ValueError('Unterminated block comment')


@lru_cache(maxsize=2)
def blank(source, literals=False, nested=True):
    """The source with comments, and optionally literals, replaced by spaces.

    Line breaks and all other positions stay.
    """
    parts, position = [], 0
    while match := TOKEN.search(source, position):
        end = comment_end(source, match.start(), nested) if match['block'] else match.end()
        text = source[match.start():end]
        if literals or match['block'] or match['line']:
            text = re.sub(r'[^\n]', ' ', text)
        parts += [source[position:match.start()], text]
        position = end
    return ''.join(parts) + source[position:]
