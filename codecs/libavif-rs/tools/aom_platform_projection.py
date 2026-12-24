"""Read the one libaom source tree as one target compiles it.

Items that exist on one supported architecture only, or differ between them,
carry a `#[cfg(target_arch = "...")]` attribute (codec ADR 0063). `project`
drops the items of the other architecture and removes the attribute, so the
layout checks see one definition per name.
"""
import re

ARCHES = {'macos': 'aarch64', 'linux': 'x86_64'}
MARK = '#[cfg(target_arch = "{}")]'
MARK_PREFIX = '#[cfg(target_arch = '
MARKS = {arch: MARK.format(arch) for arch in ARCHES.values()}

TOKEN = re.compile(r'''
    (?P<nl>\n)
  | (?P<ws>[ \t\r\f\v]+)
  | (?P<lc>//[^\n]*)
  | (?P<bc>/\*)
  | (?P<raw>[bc]?r\#*")
  | (?P<str>[bc]?"(?:[^"\\]|\\.)*")
  | (?P<chr>b?'(?:[^'\\\n]|\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.))')
  | (?P<life>'[A-Za-z_]\w*)
  | (?P<id>r\#[A-Za-z_]\w*|[A-Za-z_]\w*)
  | (?P<num>\d[\w.]*)
  | (?P<p>.)
''', re.X | re.S)
TRIVIA = {'nl', 'ws', 'lc', 'bc'}
OPEN = {'(': ')', '[': ']', '{': '}'}
CLOSE = {')', ']', '}'}
NAMED = {'fn', 'struct', 'union', 'enum', 'type', 'mod', 'trait', 'static'}


class ProjectionError(Exception):
    pass


def tokenize(text):
    """(kinds, values, starts) with a sentinel start at len(text)."""
    kinds, values, starts = [], [], []
    position, end = 0, len(text)
    match = TOKEN.match
    while position < end:
        found = match(text, position)
        kind = found.lastgroup
        stop = found.end()
        if kind == 'bc':
            depth, stop = 1, position + 2
            while depth:
                opening = text.find('/*', stop)
                closing = text.find('*/', stop)
                if closing < 0:
                    raise ProjectionError(f'unterminated block comment at {position}')
                if 0 <= opening < closing:
                    depth, stop = depth + 1, opening + 2
                else:
                    depth, stop = depth - 1, closing + 2
        elif kind == 'raw':
            hashes = stop - position - (3 if text[position] == 'b' else 2)
            closing = text.find('"' + '#' * hashes, stop)
            if closing < 0:
                raise ProjectionError(f'unterminated raw string at {position}')
            kind, stop = 'str', closing + 1 + hashes
        kinds.append(kind)
        values.append(text[position:stop])
        starts.append(position)
        position = stop
    starts.append(end)
    return kinds, values, starts


class Item:
    """One item: text, (kind, name) key, offset of its first attribute or
    keyword (`sig`), whether it starts a line (`bol`), and for an extern block
    the header, the foreign items and the footer."""

    __slots__ = ('kind', 'name', 'text', 'sig', 'body', 'bol', 'header', 'children', 'footer')

    def __init__(self, kind, name, text, sig, body, bol, header=None, children=None, footer=None):
        self.kind, self.name, self.text = kind, name, text
        self.sig, self.body, self.bol = sig, body, bol
        self.header, self.children, self.footer = header, children, footer

    @property
    def key(self):
        return (self.kind, self.name)


class Splitter:
    def __init__(self, text):
        self.text = text
        self.kinds, self.values, self.starts = tokenize(text)
        self.count = len(self.kinds)

    def significant(self, index, stop):
        while index < stop and self.kinds[index] in TRIVIA:
            index += 1
        return index

    def matching(self, index, stop):
        depth = 0
        values, kinds = self.values, self.kinds
        while index < stop:
            if kinds[index] == 'p':
                value = values[index]
                if value in OPEN:
                    depth += 1
                elif value in CLOSE:
                    depth -= 1
                    if depth == 0:
                        return index
            index += 1
        raise ProjectionError(f'unbalanced brackets near offset {self.starts[min(index, self.count)]}')

    def line_rest(self, index, stop):
        """Index after the rest of the line (spaces, a line comment, newline)."""
        probe = index
        while probe < stop and self.kinds[probe] == 'ws':
            probe += 1
        if probe < stop and self.kinds[probe] == 'lc':
            probe += 1
        if probe < stop and self.kinds[probe] == 'nl':
            return probe + 1
        return probe if probe >= stop else index

    def split(self, index=0, stop=None, head=False):
        """Items of [index, stop) and the text of the trailing trivia."""
        stop = self.count if stop is None else stop
        values, kinds, starts = self.values, self.kinds, self.starts
        items = []
        while True:
            begin = index
            cursor = self.significant(index, stop)
            sig = cursor
            while cursor < stop and values[cursor] == '#':
                bracket = self.significant(cursor + 1, stop)
                if bracket < stop and values[bracket] == '[':
                    cursor = self.significant(self.matching(bracket, stop) + 1, stop)
                else:
                    break
            if cursor >= stop:
                if cursor != sig:
                    raise ProjectionError(f'attribute without item near offset {starts[sig]}')
                return items, self.text[starts[begin]:starts[stop]]
            body = cursor
            if values[body] == '#':
                inner = self.significant(body + 1, stop)
                if values[inner] != '!':
                    raise ProjectionError(f'unexpected # near offset {starts[body]}')
                end = self.matching(self.significant(inner + 1, stop), stop) + 1
                kind, name, block = 'inner', None, None
            else:
                end, kind, name, block = self.item_end(body, stop)
            end = self.line_rest(end, stop)
            if head and not items:
                split_at = self.blank_line(begin, sig)
                if split_at is not None:
                    items.append(self.make('head', '', begin, split_at, split_at, split_at))
                    begin = split_at
            if kind == 'inner':
                name = ''.join(v for k, v in zip(kinds[body:end], values[body:end]) if k not in TRIVIA)
            item = self.make(kind, name, begin, end, sig, body)
            if block is not None:
                header_end = self.line_rest(block[0] + 1, block[1])
                children, footer_trivia = self.split(header_end, block[1])
                item.header = self.text[starts[begin]:starts[header_end]]
                item.children = children
                item.footer = footer_trivia + self.text[starts[block[1]]:starts[end]]
            items.append(item)
            index = end

    def blank_line(self, begin, sig):
        """Index after the last blank line of a prefix that holds a comment."""
        kinds = self.kinds
        last, previous_nl, comment = None, None, False
        for index in range(begin, sig):
            kind = kinds[index]
            if kind == 'nl':
                if previous_nl is not None and comment:
                    last = index + 1
                previous_nl = index
            elif kind != 'ws':
                previous_nl = None
                comment = True
        return last

    def make(self, kind, name, begin, end, sig, body):
        offset = self.starts[begin]
        bol = offset == 0 or self.text[offset - 1] == '\n'
        return Item(kind, name, self.text[offset:self.starts[end]],
                    self.starts[sig] - offset, self.starts[body] - offset, bol)

    def item_end(self, body, stop):
        values, kinds = self.values, self.kinds
        kind, name, block = None, None, None
        cursor = body
        words = []
        while cursor < stop and kind is None:
            value = values[cursor]
            if kinds[cursor] in TRIVIA:
                cursor += 1
                continue
            words.append(value)
            if value == 'pub':
                after = self.significant(cursor + 1, stop)
                cursor = self.matching(after, stop) + 1 if values[after] == '(' else after
                continue
            if value in ('unsafe', 'async', 'default'):
                cursor += 1
                continue
            if value == 'extern':
                after = self.significant(cursor + 1, stop)
                abi = ''
                if kinds[after] == 'str':
                    abi = values[after]
                    after = self.significant(after + 1, stop)
                if values[after] == '{':
                    kind, name = 'extern', ' '.join(words + [abi])
                    block = (after, self.matching(after, stop))
                    break
                cursor = after
                continue
            if value == 'const':
                after = self.significant(cursor + 1, stop)
                if values[after] in ('fn', 'unsafe', 'extern', 'async'):
                    cursor = after
                    continue
                kind = 'const'
                name = values[after]
                break
            if value in NAMED:
                after = self.significant(cursor + 1, stop)
                if value == 'static' and values[after] == 'mut':
                    after = self.significant(after + 1, stop)
                kind, name = value, values[after]
                break
            if value == 'macro_rules':
                after = self.significant(self.significant(cursor + 1, stop) + 1, stop)
                kind, name = 'macro', values[after]
                break
            if value in ('impl', 'use'):
                kind = value
                break
            kind = 'other'
            break
        # Scan the body to its end: `;` at depth 0, or a closing `}` back at
        # depth 0 that no `;` follows.
        depth = 0
        index = body
        while index < stop:
            if kinds[index] == 'p':
                value = values[index]
                if value in OPEN:
                    depth += 1
                elif value in CLOSE:
                    depth -= 1
                    if depth < 0:
                        raise ProjectionError(f'unbalanced close near offset {self.starts[index]}')
                    if depth == 0 and value == '}':
                        after = self.significant(index + 1, stop)
                        if after >= stop or values[after] != ';':
                            break
                elif value == ';' and depth == 0:
                    break
            index += 1
        else:
            raise ProjectionError(f'item without end near offset {self.starts[body]}')
        end = index + 1
        if kind in ('impl', 'use', 'other'):
            header_stop = end
            if kind == 'impl':
                for probe in range(body, end):
                    if values[probe] == '{':
                        header_stop = probe
                        break
            limit = body + 40 if kind == 'other' else header_stop
            name = ' '.join(v for k, v in zip(kinds[body:limit], values[body:limit]) if k not in TRIVIA)
        if kind == 'extern' and block is not None:
            end = block[1] + 1
        return end, kind, name, block


def split_unit(text, head=True):
    items, tail = Splitter(text).split(head=head)
    return items, tail


def unattributed(item):
    """(arch or None, text without its architecture attribute)."""
    text = item.text
    position = text.find(MARK_PREFIX, 0, item.body)
    if position < 0:
        return None, text
    for arch, mark in MARKS.items():
        if text.startswith(mark, position):
            break
    else:
        raise ProjectionError(f'unknown cfg attribute in {item.key}')
    if text.find(MARK_PREFIX, position + 1, item.body) >= 0:
        raise ProjectionError(f'two cfg attributes in {item.key}')
    after = position + len(mark)
    line_start = text.rfind('\n', 0, position) + 1
    if text[after:after + 1] == '\n' and (line_start or item.bol) and not text[line_start:position].strip(' \t'):
        return arch, text[:line_start] + text[after + 1:]
    if text[after:after + 1] == ' ':
        return arch, text[:position] + text[after + 1:]
    raise ProjectionError(f'malformed cfg attribute in {item.key}')


def project(text, arch):
    items, tail = split_unit(text)
    return ''.join(project_items(items, arch)) + tail


def project_items(items, arch):
    for item in items:
        target, stripped = unattributed(item)
        if target is not None and target != arch:
            continue
        if item.children is not None and target is None:
            yield item.header + ''.join(project_items(item.children, arch)) + item.footer
        else:
            yield stripped
