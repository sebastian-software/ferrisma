"""Shared Clang/Rust ABI layout probing for named, anonymous, and bitfield records.

Resolves every translated C2Rust `pub struct` / `pub union` definition—including
anonymous nested records (`C2RustUnnamed*`), C11 unnamed anonymous members
(`c2rust_unnamed*`), file-scope static anonymous records, function-local
anonymous records, and `c2rust-bitfields` bitfield structs—against Clang's
original C layout for the same translation unit.
"""
from dataclasses import dataclass, field
import os
import re
import shlex
import subprocess
import sys


@dataclass
class RustField:
    name: str
    ty: str


@dataclass
class RustBitfield:
    name: str
    ty: str
    bit_start: int
    bit_end: int

    @property
    def width(self):
        return self.bit_end - self.bit_start + 1


@dataclass
class RustBitfieldStorage:
    name: str
    ty: str
    bitfields: list


@dataclass
class RustPaddingField:
    name: str
    ty: str


@dataclass
class RustRecord:
    kind: str
    name: str
    body: str
    items: list
    impl_bitfield_methods: dict = field(default_factory=dict)
    # Fields the probe crate cannot read (`pub(crate)`, private).
    restricted_fields: list = field(default_factory=list)

    def regular_fields(self):
        return [item for item in self.items if isinstance(item, RustField)]

    def bitfield_entries(self):
        return [(item, bf) for item in self.items if isinstance(item, RustBitfieldStorage)
                for bf in item.bitfields]

    def has_bitfields(self):
        return any(isinstance(item, RustBitfieldStorage) for item in self.items) or bool(self.impl_bitfield_methods)


@dataclass
class ResolvedRecord:
    rust: RustRecord
    ast_node: dict
    c_type: str = None
    c_expr: str = None
    access_root_expr: str = None
    c_loc: tuple = None
    is_anonymous: bool = False


@dataclass
class LayoutField:
    offset: int
    bit_start: int = None
    bit_end: int = None
    name: str = None
    is_zero_width: bool = False


@dataclass
class RecordLayout:
    size: int
    align: int
    fields: list = field(default_factory=list)


@dataclass
class BitfieldCase:
    label: str
    c_type: str
    c_field: str
    rust_module: str
    rust_type: str
    rust_field_path: list
    rust_bf_name: str
    is_signed: bool
    is_bool: bool
    value: int
    span_start: int
    span_len: int
    chunks: list = field(default_factory=list)  # list of (chunk_start, chunk_len, fn_name)
    read_fn: str = None


def walk(node):
    yield node
    for child in node.get("inner", []):
        yield from walk(child)


def compiler_flags(entry):
    flags = shlex.split(entry["command"])
    result = [flags[0]]
    index = 1
    while index < len(flags):
        flag = flags[index]
        if flag in ("-o", "-c"):
            index += 2 if flag == "-o" else 1
            continue
        if flag != entry["file"]:
            result.append(flag)
        index += 1
    return result


def parse_bitfield_attr(line):
    if re.search(r"#\[bitfield\(\s*padding\s*\)\]", line):
        return "padding"
    match = re.search(r"#\[bitfield\(([^]]+)\)\]", line)
    if not match:
        return None
    attrs = dict(re.findall(r'(\w+)\s*=\s*"([^"]*)"', match.group(1)))
    if "name" not in attrs or "bits" not in attrs:
        return None
    bits = re.fullmatch(r"(\d+)\.\.=(\d+)", attrs["bits"].strip())
    if not bits:
        raise SystemExit(f"Unsupported #[bitfield] range: {line.strip()}")
    return RustBitfield(
        name=attrs["name"],
        ty=attrs.get("ty", ""),
        bit_start=int(bits.group(1)),
        bit_end=int(bits.group(2)),
    )


def parse_impl_bitfield_methods(text):
    """Find `impl Type { pub fn x(&self) -> T ... pub fn set_x(&mut self, ...) }` pairs."""
    by_type = {}
    for match in re.finditer(r"^impl (\w+) \{(.*?)^\}", text, re.M | re.S):
        ty_name, body = match.groups()
        getters = dict(re.findall(r"pub fn (\w+)\(&self\)\s*->\s*([^\s{]+)", body))
        setters = set(re.findall(r"pub fn set_(\w+)\(&mut self,", body))
        paired = {name: ret_ty for name, ret_ty in getters.items() if name in setters}
        if paired:
            by_type.setdefault(ty_name, {}).update(paired)
    return by_type


FIELD = re.compile(r"^\s*(?:(pub(?:\([^)]*\))?)\s+)?(\w+):(?!:)\s*(.*)$")


def parse_rust_records(text, ignore_field_prefixes=()):
    impl_methods = parse_impl_bitfield_methods(text)
    records = []
    for kind, name, body in re.findall(r"pub (struct|union) (\w+) \{(.*?)\n\}", text, re.S):
        items = []
        restricted = []
        pending_bitfields = []
        pending_padding = False
        lines = body.splitlines()
        idx = 0
        while idx < len(lines):
            line = lines[idx]
            bf = parse_bitfield_attr(line)
            if bf == "padding":
                pending_padding = True
                idx += 1
                continue
            if isinstance(bf, RustBitfield):
                pending_bitfields.append(bf)
                idx += 1
                continue
            field_match = FIELD.match(line)
            if not field_match:
                idx += 1
                continue
            visibility, field_name, rest = field_match.groups()
            type_parts = [rest.strip()]
            idx += 1
            while idx < len(lines):
                next_line = lines[idx]
                if re.match(r"^\s*#\[", next_line) or FIELD.match(next_line):
                    break
                type_parts.append(next_line.strip())
                idx += 1
            field_type = " ".join(type_parts).strip().rstrip(",").strip()
            if any(field_name.startswith(prefix) for prefix in ignore_field_prefixes):
                pending_bitfields = []
                pending_padding = False
                continue
            if visibility != "pub":
                restricted.append(field_name)
            if pending_padding:
                items.append(RustPaddingField(field_name, field_type))
                pending_padding = False
            elif pending_bitfields:
                items.append(RustBitfieldStorage(field_name, field_type, pending_bitfields))
                pending_bitfields = []
            else:
                items.append(RustField(field_name, field_type))
        records.append(RustRecord(
            kind=kind,
            name=name,
            body=body,
            items=items,
            impl_bitfield_methods=impl_methods.get(name, {}),
            restricted_fields=restricted,
        ))
    return records


def parse_rust_statics(text):
    """Map the type names of file-scope statics to (var_name, wrapper_ops).

    `resolve_records` uses these only for records whose name C does not know.
    """
    refs = {}
    for match in re.finditer(r"^(?:pub(?:\([^)]*\))?\s+)?static(?:\s+mut)?\s+(\w+):\s*([^=\n]+?)\s*=", text, re.M):
        var_name, rust_ty = match.group(1), match.group(2).strip()
        target, ops = unwrap_rust_type(rust_ty)
        if target and target not in refs:
            refs[target] = (var_name, ops)
    return refs


def unwrap_rust_type(rust_ty):
    """Unwrap Rust array, pointer, and alignment wrappers around a record identifier.

    Returns (record_name, ops) where ops is a list of 'index' / 'deref' steps to
    apply in order to a C expression of the outer type to reach the inner record.
    """
    ty = rust_ty.strip()
    ops = []
    while True:
        aligned = re.fullmatch(r"(?:[\w:]+::)?Aligned\d+<(.+)>", ty)
        if aligned:
            ty = aligned.group(1).strip()
            continue
        if ty.startswith("[") and ty.endswith("]"):
            depth = 0
            split_at = None
            for idx, ch in enumerate(ty):
                if ch == "[":
                    depth += 1
                elif ch == "]":
                    depth -= 1
                elif ch == ";" and depth == 1:
                    split_at = idx
            if split_at is not None:
                ty = ty[1:split_at].strip()
                ops.append("index")
                continue
        ptr = re.match(r"^\*(?:const|mut)\s+(.+)$", ty)
        if ptr:
            ty = ptr.group(1).strip()
            ops.append("deref")
            continue
        break
    if re.fullmatch(r"\w+", ty):
        return ty, ops
    return None, []


def apply_wrapper_ops(expr, ops):
    result = expr
    for op in ops:
        if op == "index":
            result = f"({result})[0]"
        elif op == "deref":
            result = f"(*({result}))"
    return result


def member_access(base_expr, field_name):
    if base_expr.startswith("(*(") and base_expr.endswith("))"):
        inner = base_expr[3:-2]
        return f"({inner})->{field_name}"
    return f"({base_expr}).{field_name}"


def _advance_loc_state(loc_obj, state):
    if not isinstance(loc_obj, dict):
        return
    for key in ("spellingLoc", "expansionLoc"):
        sub = loc_obj.get(key)
        if isinstance(sub, dict):
            if "file" in sub:
                state["file"] = sub["file"]
            if "line" in sub:
                state["line"] = sub["line"]
    if "file" in loc_obj:
        state["file"] = loc_obj["file"]
    if "line" in loc_obj:
        state["line"] = loc_obj["line"]


def _extract_locs(node, state):
    loc = node.get("loc") or {}
    locs = []
    for key in ("spellingLoc", "expansionLoc"):
        sub = loc.get(key)
        if isinstance(sub, dict):
            if "file" in sub:
                state["file"] = sub["file"]
            if "line" in sub:
                state["line"] = sub["line"]
            file_name = sub.get("file", state["file"])
            line = sub.get("line", state["line"])
            col = sub.get("col")
            if file_name is not None and line is not None and col is not None:
                entry = (file_name, int(line), int(col))
                if entry not in locs:
                    locs.append(entry)
    if "file" in loc:
        state["file"] = loc["file"]
    if "line" in loc:
        state["line"] = loc["line"]
    file_name = loc.get("file", state["file"])
    line = loc.get("line", state["line"])
    col = loc.get("col")
    if file_name is not None and line is not None and col is not None:
        entry = (file_name, int(line), int(col))
        if entry not in locs:
            locs.append(entry)
    # When expansionLoc omits line while spellingLoc supplies it (macro arg expansion),
    # pair spellingLoc's file/line with expansionLoc's col.
    exp = loc.get("expansionLoc")
    spl = loc.get("spellingLoc")
    if isinstance(exp, dict) and isinstance(spl, dict) and "col" in exp:
        f = exp.get("file") or spl.get("file") or state["file"]
        ln = exp.get("line") or spl.get("line") or state["line"]
        if f is not None and ln is not None:
            entry = (f, int(ln), int(exp["col"]))
            if entry not in locs:
                locs.insert(0, entry)
    # Clang emits `range` after `loc`, updating its implicit file/line state for
    # subsequent sibling/child nodes.
    rng = node.get("range")
    if isinstance(rng, dict):
        _advance_loc_state(rng.get("begin"), state)
        _advance_loc_state(rng.get("end"), state)
    return tuple(locs)


def _qualtype_loc(qual_type):
    match = re.search(r"at (.+):(\d+):(\d+)\)", qual_type or "")
    if match:
        return (match.group(1), int(match.group(2)), int(match.group(3)))
    return None


def _qualtype_tag(qual_type):
    match = re.search(
        r"\b(struct|union)\s+\((?:unnamed|anonymous)(?:\s+\1)?\s+at\s+",
        qual_type or "",
    )
    if match:
        return match.group(1)
    return None


def _lookup_anon_record(anon_by_loc, loc, tag=None, pending=None, loc_by_id=None):
    """Resolve an inline anonymous RecordDecl for a VarDecl or FieldDecl.

    Macro expansions with nested anonymous records (such as
    `aom_codec_pkt_list_decl(256)` expanding a `union` containing an inner
    `struct`) give both records the same expansion location. Prefer a direct
    preceding sibling `pending` RecordDecl when its tag and location match,
    and otherwise match by `(tag, loc)` preserving outer-first order.
    """
    if pending is not None and (tag is None or pending.get("tagUsed") == tag):
        if loc is None:
            return pending
        if loc_by_id is not None and loc in loc_by_id.get(pending.get("id"), ()):
            return pending
    if loc is not None:
        candidates = anon_by_loc.get(loc) or ()
        if tag is not None:
            for node in candidates:
                if node.get("tagUsed") == tag:
                    return node
        if candidates:
            return candidates[0]
    return None


def index_ast(ast):
    tags = {}
    aliases = {}
    by_id = {}
    loc_by_id = {}
    anon_by_loc = {}
    all_anon_records = []
    state = {"file": None, "line": None}

    def visit(node):
        locs = _extract_locs(node, state)
        kind = node.get("kind")
        if kind == "RecordDecl" and node.get("completeDefinition"):
            if "id" in node:
                by_id[node["id"]] = node
                if locs:
                    loc_by_id[node["id"]] = locs
            if node.get("name"):
                tags[node["name"]] = node
            else:
                all_anon_records.append((node, locs))
                for loc in locs:
                    anon_by_loc.setdefault(loc, []).append(node)
        elif kind == "TypedefDecl" and node.get("name"):
            aliases[node["name"]] = node
        for child in node.get("inner", []):
            visit(child)

    visit(ast)

    top_level_vars = {}
    pending = None
    for child in ast.get("inner", []):
        kind = child.get("kind")
        if kind == "RecordDecl" and child.get("completeDefinition") and not child.get("name"):
            pending = child
        elif kind == "VarDecl" and child.get("name"):
            qual = child.get("type", {}).get("qualType", "")
            loc = _qualtype_loc(qual)
            tag = _qualtype_tag(qual)
            is_anon_qual = "unnamed" in qual or "anonymous" in qual
            inline_rec = _lookup_anon_record(
                anon_by_loc,
                loc,
                tag=tag,
                pending=pending if is_anon_qual else None,
                loc_by_id=loc_by_id,
            )
            if inline_rec is None and pending is not None and is_anon_qual and (
                tag is None or pending.get("tagUsed") == tag
            ) and (loc is None or not loc_by_id.get(pending.get("id"))):
                inline_rec = pending
            top_level_vars[child["name"]] = (child, inline_rec)
            if not is_anon_qual or inline_rec is not pending:
                pending = None
        else:
            pending = None

    return {
        "tags": tags,
        "aliases": aliases,
        "by_id": by_id,
        "loc_by_id": loc_by_id,
        "anon_by_loc": anon_by_loc,
        "all_anon_records": all_anon_records,
        "top_level_vars": top_level_vars,
    }


def record_fields_with_inline(record_node, anon_by_loc, loc_by_id=None):
    """Return [(field_decl, inline_anon_record_or_None), ...] for direct FieldDecls."""
    fields = []
    pending = None
    for child in record_node.get("inner", []):
        kind = child.get("kind")
        if kind == "RecordDecl" and child.get("completeDefinition") and not child.get("name"):
            pending = child
        elif kind == "FieldDecl":
            qual = child.get("type", {}).get("qualType", "")
            loc = _qualtype_loc(qual)
            tag = _qualtype_tag(qual)
            is_anon_qual = bool(child.get("isImplicit") or "unnamed" in qual or "anonymous" in qual)
            inline_rec = _lookup_anon_record(
                anon_by_loc,
                loc,
                tag=tag,
                pending=pending if is_anon_qual else None,
                loc_by_id=loc_by_id,
            )
            if inline_rec is None and pending is not None and is_anon_qual and (
                tag is None or pending.get("tagUsed") == tag
            ) and (loc is None or not loc_by_id.get(pending.get("id"))):
                inline_rec = pending
            fields.append((child, inline_rec))
            if not child.get("isImplicit") and (not is_anon_qual or inline_rec is not pending):
                pending = None
        elif kind != "IndirectFieldDecl":
            pending = None
    return fields


def c_non_bitfield_fields(record_node, anon_by_loc, loc_by_id=None):
    return [(f, rec) for f, rec in record_fields_with_inline(record_node, anon_by_loc, loc_by_id)
            if not f.get("isBitfield")]


def c_named_bitfield_fields(record_node):
    return [n for n in record_node.get("inner", [])
            if n.get("kind") == "FieldDecl" and n.get("isBitfield") and n.get("name")]


def _normalize_rust_field_name(name):
    if name.startswith("c2rust_unnamed"):
        return None
    if re.search(r"_\d+$", name):
        return re.sub(r"_\d+$", "", name)
    return name


def _same_field_name(rust_name, c_name):
    """Whether the Rust field is the C field, renamed at most by C2Rust (`type_0`)."""
    if c_name is None:
        return True
    return rust_name == c_name or _normalize_rust_field_name(rust_name) == c_name


def _name_mismatches(pairs):
    return [f"{rust_name} is not C's {c_name}" for c_name, rust_name in pairs if not _same_field_name(rust_name, c_name)]


def _matches_record_signature(c_node, rust_record, anon_by_loc, loc_by_id=None):
    if c_node.get("tagUsed") and c_node["tagUsed"] != rust_record.kind:
        return False
    c_reg = c_non_bitfield_fields(c_node, anon_by_loc, loc_by_id)
    r_reg = rust_record.regular_fields()
    if len(c_reg) != len(r_reg):
        return False
    for (c_field, _), r_field in zip(c_reg, r_reg):
        c_name = c_field.get("name")
        if c_name is None:
            if not r_field.name.startswith("c2rust_unnamed"):
                return False
        elif r_field.name != c_name and _normalize_rust_field_name(r_field.name) != c_name:
            return False
    c_bf = c_named_bitfield_fields(c_node)
    r_bf = rust_record.bitfield_entries()
    if len(c_bf) != len(r_bf):
        return False
    for c_field, (_, rust_bf) in zip(c_bf, r_bf):
        c_name = c_field.get("name")
        if rust_bf.name != c_name and _normalize_rust_field_name(rust_bf.name) != c_name:
            return False
    return True


def resolve_records(rust_records, ast_index, rust_statics=None, c_names=None):
    """Resolve every Rust record (named and C2RustUnnamed*) to its C RecordDecl and C type.

    A Rust record whose name C does not know must be the type of an unnamed
    record member of a resolved parent, or have the fields of a record that is
    unnamed in C; otherwise this exits. `c_names` gives the C name of a record
    that has another one in Rust.
    """
    tags = ast_index["tags"]
    aliases = ast_index["aliases"]
    by_id = ast_index["by_id"]
    loc_by_id = ast_index["loc_by_id"]
    anon_by_loc = ast_index["anon_by_loc"]
    top_level_vars = ast_index["top_level_vars"]
    rust_statics = rust_statics or {}

    by_name = {rec.name: rec for rec in rust_records}
    resolved = {}
    # Records that are unnamed in C and have a name of their own in Rust.
    named_in_rust = set()

    # Pass 1: Named records.
    for rec in rust_records:
        if rec.name.startswith("C2RustUnnamed"):
            continue
        c_name = (c_names or {}).get(rec.name, rec.name)
        node = tags.get(c_name)
        c_type = f"{rec.kind} {c_name}"
        alias = aliases.get(c_name)
        if alias and alias.get("type", {}).get("qualType", "").startswith(("struct ", "union ")):
            c_type = c_name
            if node is None:
                for sub in walk(alias):
                    ref = sub.get("decl", {}).get("id") or sub.get("ownedTagDecl", {}).get("id")
                    if ref in by_id:
                        node = by_id[ref]
                        break
        if node is None and rec.name == "__va_list_tag":
            c_type = "__typeof__(((__builtin_va_list){0})[0])"
            node = {"inner": [{"kind": "FieldDecl", "name": f.name} for f in rec.regular_fields()]}
        if node is None:
            named_in_rust.add(rec.name)
            continue
        c_expr = f"(*(({c_type} *)0))"
        resolved[rec.name] = ResolvedRecord(
            rust=rec,
            ast_node=node,
            c_type=c_type,
            c_expr=c_expr,
            access_root_expr=c_expr,
            c_loc=loc_by_id.get(node.get("id")),
            is_anonymous=False,
        )

    def propagate_children():
        changed = True
        while changed:
            changed = False
            for parent in list(resolved.values()):
                c_reg = c_non_bitfield_fields(parent.ast_node, anon_by_loc, loc_by_id)
                r_reg = parent.rust.regular_fields()
                if len(c_reg) != len(r_reg):
                    continue
                for (c_field, inline_rec), r_field in zip(c_reg, r_reg):
                    target, ops = unwrap_rust_type(r_field.ty)
                    if target not in by_name or not (target.startswith("C2RustUnnamed") or target in named_in_rust):
                        continue
                    if inline_rec is None:
                        continue
                    c_field_name = c_field.get("name")
                    if c_field_name and parent.access_root_expr is not None:
                        child_expr = apply_wrapper_ops(
                            member_access(parent.access_root_expr, c_field_name), ops
                        )
                        child_c_type = f"__typeof__({child_expr})"
                        child_access_root = child_expr
                    else:
                        child_expr = None
                        child_c_type = None
                        child_access_root = parent.access_root_expr
                    existing = resolved.get(target)
                    if existing is None or (existing.c_type is None and child_c_type is not None):
                        resolved[target] = ResolvedRecord(
                            rust=by_name[target],
                            ast_node=inline_rec,
                            c_type=child_c_type,
                            c_expr=child_expr,
                            access_root_expr=child_access_root,
                            c_loc=loc_by_id.get(inline_rec.get("id")),
                            is_anonymous=True,
                        )
                        changed = True

    # Pass 2: Propagate from named records to nested anonymous records.
    propagate_children()

    # Pass 3: File-scope static variables with anonymous record types.
    for target, (var_name, ops) in rust_statics.items():
        if target not in by_name or (target in resolved and resolved[target].c_type is not None):
            continue
        c_var_name = var_name
        var_entry = top_level_vars.get(c_var_name)
        if var_entry is None and re.search(r"_\d+$", c_var_name):
            c_var_name = re.sub(r"_\d+$", "", c_var_name)
            var_entry = top_level_vars.get(c_var_name)
        if var_entry is None:
            continue
        _, inline_rec = var_entry
        if inline_rec is None:
            continue
        child_expr = apply_wrapper_ops(c_var_name, ops)
        resolved[target] = ResolvedRecord(
            rust=by_name[target],
            ast_node=inline_rec,
            c_type=f"__typeof__({child_expr})",
            c_expr=child_expr,
            access_root_expr=child_expr,
            c_loc=loc_by_id.get(inline_rec.get("id")),
            is_anonymous=True,
        )

    # Propagate again in case a file-scope anonymous record contains nested anonymous records.
    propagate_children()

    # Pass 4: Remaining anonymous records (e.g., function-local anonymous structs/unions).
    for rec in rust_records:
        if rec.name in resolved:
            continue
        candidates = [
            (node, loc)
            for node, loc in ast_index["all_anon_records"]
            if _matches_record_signature(node, rec, anon_by_loc, loc_by_id)
        ]
        if len(candidates) >= 1:
            # Prefer a unique candidate; if multiple share identical signatures (e.g.,
            # identical header macro expansions), verify they have matching locations or
            # resolve by signature and verify layout equality in Clang's layout dump.
            node, loc = candidates[0]
            resolved[rec.name] = ResolvedRecord(
                rust=rec,
                ast_node=node,
                c_type=None,
                c_expr=None,
                access_root_expr=None,
                c_loc=loc,
                is_anonymous=True,
            )

    unresolved = sorted(name for name in named_in_rust if name not in resolved)
    if unresolved:
        raise SystemExit(f"Cannot resolve original C record: {', '.join(unresolved)}")
    propagate_children()
    return resolved


def pair_units(compiled, recorded):
    """The recorded unit of each compiled C file, in the order of the compile commands.

    Both are lists of `(key, value)`. They must match one to one: a C file without
    a unit would go unchecked, and so would the records of a unit without a C file.
    """
    for keys, what in (([key for key, _ in compiled], "The C build compiles"), ([key for key, _ in recorded], "TRANSLATION.json records")):
        if repeated := sorted({key for key in keys if keys.count(key) > 1}):
            raise SystemExit(f"{what} units twice: {repeated}")
    units = dict(recorded)
    if different := sorted(units.keys() ^ {key for key, _ in compiled}):
        raise SystemExit(f"The C build and TRANSLATION.json have different units: {different}")
    return [(value, units[key]) for key, value in compiled]


def shared_records_in_unit(shared, ast, ast_index, c_names=None):
    """Return the shared records the C unit defines completely, with their nested records.

    A nested record that has a name in Rust alone follows its enclosing record;
    one that C only declares in this unit does not.
    """
    in_c = set(ast_index['tags']) | {
        name for name, alias in ast_index['aliases'].items()
        if any((sub.get('decl', {}).get('id') or sub.get('ownedTagDecl', {}).get('id')) in ast_index['by_id']
               for sub in walk(alias))}
    by_name = {record.name: record for record in shared}
    declared = {node.get('name') for node in walk(ast) if node.get('kind') in ('RecordDecl', 'TypedefDecl')}
    known = {name for name in by_name if (c_names or {}).get(name, name) in in_c}
    pending = list(known)
    while pending:
        for field in by_name[pending.pop()].regular_fields():
            target, _ = unwrap_rust_type(field.ty)
            if target in by_name and target not in known | declared:
                known.add(target)
                pending.append(target)
    return [record for record in shared if record.name in known]


def parse_record_layouts(dump_text):
    """Parse `clang -Xclang -fdump-record-layouts-complete` output.

    Returns dict keyed by (file, line, col) -> RecordLayout for anonymous/unnamed
    records, plus by_name keyed by f"{tag} {name}" -> RecordLayout for named records.
    """
    by_loc = {}
    by_name = {}
    for block in dump_text.split("*** Dumping AST Record Layout\n")[1:]:
        block = block.split("*** Dumping IRgen Record Layout", 1)[0]
        lines = [line for line in block.splitlines() if line.strip()]
        if not lines:
            continue
        header = lines[0]
        footer_match = re.search(r"\[sizeof=(\d+).*?\balign=(\d+)\]", lines[-1])
        if not footer_match:
            continue
        layout = RecordLayout(size=int(footer_match.group(1)), align=int(footer_match.group(2)))
        for line in lines[1:-1]:
            if "|" not in line:
                continue
            left, right = line.split("|", 1)
            # Direct fields are indented by exactly 3 spaces after '|' ("|   ...").
            if not (right.startswith("   ") and not right.startswith("    ")):
                continue
            left = left.strip()
            spec = right[3:].strip()
            if ":-" in left:
                byte_off = int(left.split(":", 1)[0])
                layout.fields.append(LayoutField(offset=byte_off, is_zero_width=True))
                continue
            bf_match = re.fullmatch(r"(\d+):(\d+)-(\d+)", left)
            if bf_match:
                name_match = re.search(r"(\w+)\s*$", spec)
                layout.fields.append(LayoutField(
                    offset=int(bf_match.group(1)),
                    bit_start=int(bf_match.group(2)),
                    bit_end=int(bf_match.group(3)),
                    name=name_match.group(1) if name_match else None,
                ))
                continue
            if left.isdigit():
                name = None
                if "(anonymous at " not in spec and "(unnamed at " not in spec:
                    name_match = re.search(r"(\w+)\s*$", spec)
                    name = name_match.group(1) if name_match else None
                layout.fields.append(LayoutField(offset=int(left), name=name))
        loc = _qualtype_loc(header)
        if loc is not None:
            by_loc[loc] = layout
        else:
            named_match = re.search(r"\|\s*(struct|union)\s+(\w+)\s*$", header)
            if named_match:
                by_name[f"{named_match.group(1)} {named_match.group(2)}"] = layout
    return by_loc, by_name


def is_c_bitfield_signed(c_field, rust_bf):
    ty_info = c_field.get("type", {})
    desugared = ty_info.get("desugaredQualType") or ty_info.get("qualType") or ""
    if any(token in desugared for token in ("unsigned", "_Bool", "bool")):
        return False
    if any(token in desugared for token in ("signed", "int", "short", "long", "char")):
        return True
    return not rust_bf.ty.startswith(("u", "c_u", "bool"))


def bitfield_test_values(width, is_signed):
    if width <= 0 or width > 64:
        raise SystemExit(f"Unsupported bitfield width: {width}")
    if is_signed:
        if width == 1:
            return [-1]
        if width == 2:
            return [1, -1, -2]
        neg_alt = (-(1 << (width - 1))) | (0x5555555555555555 & ((1 << (width - 1)) - 1))
        values = [1, -1, neg_alt]
    else:
        mask = (1 << width) - 1
        if width == 1:
            return [1]
        alt = 0x5555555555555555 & mask
        values = [1, mask]
        if alt not in values:
            values.append(alt)
    return values


def _flatten_anon_members(resolved_rec, resolved_map, anon_by_loc, rust_path, loc_by_id=None):
    """Collect (c_field, rust_path_or_bf) leaves reachable through C11 unnamed members."""
    reg_leaves = []
    bf_leaves = []
    c_reg = c_non_bitfield_fields(resolved_rec.ast_node, anon_by_loc, loc_by_id)
    r_reg = resolved_rec.rust.regular_fields()
    if len(c_reg) == len(r_reg):
        for (c_field, _), r_field in zip(c_reg, r_reg):
            step = (resolved_rec.rust.name, r_field.name)
            c_name = c_field.get("name")
            if c_name:
                reg_leaves.append((c_name, rust_path + [step]))
            else:
                target, ops = unwrap_rust_type(r_field.ty)
                if not ops and target in resolved_map:
                    sub_reg, sub_bf = _flatten_anon_members(
                        resolved_map[target], resolved_map, anon_by_loc, rust_path + [step], loc_by_id
                    )
                    reg_leaves.extend(sub_reg)
                    bf_leaves.extend(sub_bf)
    c_bfs = c_named_bitfield_fields(resolved_rec.ast_node)
    r_bfs = resolved_rec.rust.bitfield_entries()
    if len(c_bfs) == len(r_bfs):
        for c_field, (storage, rust_bf) in zip(c_bfs, r_bfs):
            bf_leaves.append((c_field, rust_path, storage, rust_bf))
    return reg_leaves, bf_leaves


def _find_bitfield_span(c_field_name, c_layout, rust_bf):
    if c_layout is not None:
        for lf in c_layout.fields:
            if lf.name == c_field_name and lf.bit_start is not None and lf.bit_end is not None:
                abs_start = lf.offset * 8 + lf.bit_start
                abs_end = lf.offset * 8 + lf.bit_end
                span_start = abs_start // 8
                span_end = abs_end // 8
                return span_start, span_end - span_start + 1, abs_start, abs_end
    # Fallback to whole struct when no field layout was parsed.
    if c_layout is not None and c_layout.size > 0:
        return 0, c_layout.size, None, None
    span_start = rust_bf.bit_start // 8
    span_end = rust_bf.bit_end // 8
    return span_start, span_end - span_start + 1, None, None


def dump_record_layouts(flags, source, cwd, force_types=(), complete=False):
    if complete:
        out = subprocess.check_output(
            flags + ["-Xclang", "-fdump-record-layouts-complete", "-fsyntax-only", str(source)],
            cwd=cwd,
            text=True,
            stderr=subprocess.PIPE,
        )
        return parse_record_layouts(out)
    if force_types:
        sizes = ",\n".join(f"sizeof({c_type})" for c_type in force_types)
        stdin = (
            f'#include "{source}"\n'
            f'extern const unsigned long long abi_force_layouts[];\n'
            f'const unsigned long long abi_force_layouts[] = {{\n{sizes}\n}};\n'
        )
        out = subprocess.check_output(
            flags + ["-Xclang", "-fdump-record-layouts", "-S", "-emit-llvm", "-o", os.devnull, "-x", "c", "-"],
            cwd=cwd,
            input=stdin,
            text=True,
            stderr=subprocess.PIPE,
        )
    else:
        out = subprocess.check_output(
            flags + ["-Xclang", "-fdump-record-layouts", "-S", "-emit-llvm", "-o", os.devnull, str(source)],
            cwd=cwd,
            text=True,
            stderr=subprocess.PIPE,
        )
    return parse_record_layouts(out)


def _match_lowered_bitfields(rec, c_reg, c_bfs):
    """Match lowered bitfield structs (`impl T { pub fn bf(&self) / set_bf }`) when #[bitfield] was inlined."""
    if not c_bfs or rec.bitfield_entries() or not rec.impl_bitfield_methods:
        return None
    matched_bfs = []
    for c_field in c_bfs:
        c_name = c_field["name"]
        rust_name = c_name if c_name in rec.impl_bitfield_methods else None
        if rust_name is None:
            for candidate in rec.impl_bitfield_methods:
                if _normalize_rust_field_name(candidate) == c_name:
                    rust_name = candidate
                    break
        if rust_name is None:
            return None
        matched_bfs.append((c_field, rust_name, rec.impl_bitfield_methods[rust_name]))
    # Exclude lowered bitfield storage arrays (`[u8; N]`) and `c2rust_padding` from regular fields.
    c_reg_names = {f.get("name") for f in (cf for cf, _ in c_reg) if f.get("name")}
    filtered_reg = []
    for r_field in rec.regular_fields():
        is_byte_array = bool(re.fullmatch(r"\[u8;\s*\d+\]", r_field.ty.strip()))
        if is_byte_array and (
            r_field.name.startswith("c2rust_padding")
            or (
                r_field.name not in c_reg_names
                and _normalize_rust_field_name(r_field.name) not in c_reg_names
                and any(bf_name in r_field.name for _, bf_name, _ in matched_bfs)
            )
        ):
            continue
        filtered_reg.append(r_field)
    if len(filtered_reg) != len(c_reg):
        return None
    return filtered_reg, matched_bfs


def build_unit_probes(
    module,
    unit_label,
    rust_records,
    resolved_map,
    ast_index,
    layout_dump_loader,
    bf_counter,
    complete_layout_dump_loader=None,
):
    """Build C scalar expressions, bitfield probes, and direct layout checks for one TU.

    Returns dict with keys:
      - c_values: list[str] of C constant expressions for the LLVM IR global array
      - c_scalar_checks: list[(label, rust_expr)] matching c_values 1-to-1
      - direct_checks: list[(label, expected_u64, rust_expr)] (from Clang layout dump)
      - bitfield_cases: list[BitfieldCase] (for C -O2 bitfield write/read probes)
      - checked_records: int
      - anonymous_records: int
      - bitfield_records: int
      - skipped: list[str]
    """
    anon_by_loc = ast_index["anon_by_loc"]
    loc_by_id = ast_index["loc_by_id"]
    c_values = []
    c_scalar_checks = []
    direct_checks = []
    bitfield_cases = []
    skipped = []
    checked_records = 0
    anonymous_records = 0
    bitfield_records = 0
    layout_cache = None
    complete_layout_cache = None

    def get_layouts():
        nonlocal layout_cache
        if layout_cache is None:
            force_types = tuple(dict.fromkeys(
                res.c_type for res in resolved_map.values() if res.c_type is not None
            ))
            layout_cache = layout_dump_loader(force_types)
        return layout_cache

    def _find_in_tables(res, by_loc, by_name):
        if res.c_loc:
            candidates = res.c_loc if (isinstance(res.c_loc, tuple) and res.c_loc and isinstance(res.c_loc[0], tuple)) else (res.c_loc,)
            for loc in candidates:
                if loc in by_loc:
                    return by_loc[loc]
        if res.c_type and res.c_type in by_name:
            return by_name[res.c_type]
        tag = res.ast_node.get("tagUsed")
        name = res.ast_node.get("name")
        if tag and name and f"{tag} {name}" in by_name:
            return by_name[f"{tag} {name}"]
        return None

    def lookup_layout(res):
        nonlocal complete_layout_cache
        found = _find_in_tables(res, *get_layouts())
        if found is not None or complete_layout_dump_loader is None:
            return found
        if complete_layout_cache is None:
            try:
                complete_layout_cache = complete_layout_dump_loader()
            except subprocess.CalledProcessError:
                complete_layout_cache = ({}, {})
        return _find_in_tables(res, *complete_layout_cache)

    for rec in rust_records:
        res = resolved_map.get(rec.name)
        if res is None:
            skipped.append(f"{unit_label}::{rec.name}: unresolved anonymous record")
            continue

        if rec.restricted_fields:
            skipped.append(f"{unit_label}::{rec.name}: the probe cannot read {', '.join(rec.restricted_fields)}")
            continue
        c_reg = c_non_bitfield_fields(res.ast_node, anon_by_loc, loc_by_id)
        r_reg = rec.regular_fields()
        c_bfs = c_named_bitfield_fields(res.ast_node)
        r_bfs = rec.bitfield_entries()
        lowered_bfs = None
        if c_bfs and not r_bfs:
            lowered = _match_lowered_bitfields(rec, c_reg, c_bfs)
            if lowered is not None:
                r_reg, lowered_bfs = lowered

        if res.c_type is not None:
            c_type = res.c_type
            c_values.append(f"sizeof({c_type})")
            c_scalar_checks.append((f"{module}::{rec.name}.size", f"core::mem::size_of::<{module}::{rec.name}>() as u64"))
            c_values.append(f"_Alignof({c_type})")
            c_scalar_checks.append((f"{module}::{rec.name}.alignment", f"core::mem::align_of::<{module}::{rec.name}>() as u64"))

            if len(c_reg) != len(r_reg) or (lowered_bfs is None and len(c_bfs) != len(r_bfs)):
                skipped.append(f"{unit_label}::{rec.name}: field count mismatch (C={len(c_reg)}/{len(c_bfs)}, Rust={len(r_reg)}/{len(r_bfs)})")
                continue

            # Fields are paired in order. Two swapped fields of the same size have
            # the right offsets, so the names must agree as well.
            renamed = _name_mismatches([(c_field.get("name"), r_field.name) for (c_field, _), r_field in zip(c_reg, r_reg)]
                                       + ([] if lowered_bfs is not None else
                                          [(c_field["name"], rust_bf.name) for c_field, (_, rust_bf) in zip(c_bfs, r_bfs)]))
            if renamed:
                skipped.append(f"{unit_label}::{rec.name}: {', '.join(renamed)}")
                continue

            # Regular fields and flattened C11 anonymous nested fields.
            anon_bf_leaves = []
            for (c_field, _), r_field in zip(c_reg, r_reg):
                c_name = c_field.get("name")
                if c_name:
                    c_values.append(f"__builtin_offsetof({c_type}, {c_name})")
                    c_scalar_checks.append((
                        f"{module}::{rec.name}.{c_name}",
                        f"core::mem::offset_of!({module}::{rec.name}, {r_field.name}) as u64",
                    ))
                else:
                    target, ops = unwrap_rust_type(r_field.ty)
                    if ops or target not in resolved_map:
                        skipped.append(f"{unit_label}::{rec.name}.{r_field.name}: unresolved anonymous member")
                        continue
                    sub_reg, sub_bf = _flatten_anon_members(
                        resolved_map[target], resolved_map, anon_by_loc, [(rec.name, r_field.name)], loc_by_id
                    )
                    for leaf_c_name, rust_path in sub_reg:
                        c_values.append(f"__builtin_offsetof({c_type}, {leaf_c_name})")
                        rust_off = " + ".join(
                            f"core::mem::offset_of!({module}::{r_rec}, {r_f})" for r_rec, r_f in rust_path
                        )
                        c_scalar_checks.append((
                            f"{module}::{rec.name}.{leaf_c_name}",
                            f"({rust_off}) as u64",
                        ))
                    anon_bf_leaves.extend(sub_bf)

            # Direct, lowered-impl, and anonymous-member bitfields.
            all_bfs = []
            if lowered_bfs is not None:
                c_layout = lookup_layout(res)
                for c_field, rust_bf_name, rust_bf_ty in lowered_bfs:
                    all_bfs.append((c_field, [], None, RustBitfield(rust_bf_name, rust_bf_ty, 0, 0)))
            else:
                all_bfs = [(cf, [], storage, bf) for cf, (storage, bf) in zip(c_bfs, r_bfs)]
            all_bfs.extend(anon_bf_leaves)
            if all_bfs:
                c_layout = lookup_layout(res)
                for c_field, rust_path, storage, rust_bf in all_bfs:
                    c_bf_name = c_field["name"]
                    is_signed = is_c_bitfield_signed(c_field, rust_bf)
                    span_start, span_len, abs_start, abs_end = _find_bitfield_span(c_bf_name, c_layout, rust_bf)
                    bf_width = (abs_end - abs_start + 1) if (abs_start is not None and abs_end is not None) else rust_bf.width
                    if storage is not None and abs_start is not None and abs_end is not None and not rust_path:
                        direct_checks.append((
                            f"{module}::{rec.name}.{c_bf_name}.bit_start",
                            abs_start,
                            f"(core::mem::offset_of!({module}::{rec.name}, {storage.name}) * 8 + {rust_bf.bit_start}) as u64",
                        ))
                        direct_checks.append((
                            f"{module}::{rec.name}.{c_bf_name}.bit_end",
                            abs_end,
                            f"(core::mem::offset_of!({module}::{rec.name}, {storage.name}) * 8 + {rust_bf.bit_end}) as u64",
                        ))
                    for val in bitfield_test_values(bf_width, is_signed):
                        case_id = bf_counter[0]
                        bf_counter[0] += 1
                        chunks = []
                        pos = span_start
                        end = span_start + span_len
                        while pos < end:
                            chunk_len = min(8, end - pos)
                            chunks.append((pos, chunk_len, f"abi_bf_bytes_{case_id}_{pos}"))
                            pos += chunk_len
                        bitfield_cases.append(BitfieldCase(
                            label=f"{module}::{rec.name}.{c_bf_name}={val}",
                            c_type=c_type,
                            c_field=c_bf_name,
                            rust_module=module,
                            rust_type=rec.name,
                            rust_field_path=rust_path,
                            rust_bf_name=rust_bf.name,
                            is_signed=is_signed,
                            is_bool=(rust_bf.ty.strip() == "bool"),
                            value=val,
                            span_start=span_start,
                            span_len=span_len,
                            chunks=chunks,
                            read_fn=f"abi_bf_read_{case_id}",
                        ))
                bitfield_records += 1
        else:
            # Record without a C type expression (C11 unnamed anonymous struct/union
            # member or function-local anonymous record): verify against Clang's
            # authoritative record layout dump.
            c_layout = lookup_layout(res)
            if c_layout is None:
                skipped.append(f"{unit_label}::{rec.name}: missing Clang record layout")
                continue
            direct_checks.append((
                f"{module}::{rec.name}.size",
                c_layout.size,
                f"core::mem::size_of::<{module}::{rec.name}>() as u64",
            ))
            direct_checks.append((
                f"{module}::{rec.name}.alignment",
                c_layout.align,
                f"core::mem::align_of::<{module}::{rec.name}>() as u64",
            ))
            layout_reg = [lf for lf in c_layout.fields if lf.bit_start is None and not lf.is_zero_width]
            layout_bf = [lf for lf in c_layout.fields if lf.bit_start is not None and lf.name is not None]
            if len(layout_reg) != len(r_reg) or len(layout_bf) != len(r_bfs):
                skipped.append(f"{unit_label}::{rec.name}: layout field count mismatch")
                continue
            renamed = _name_mismatches([(lf.name, r_field.name) for lf, r_field in zip(layout_reg, r_reg)]
                                       + [(lf.name, rust_bf.name) for lf, (_, rust_bf) in zip(layout_bf, r_bfs)])
            if renamed:
                skipped.append(f"{unit_label}::{rec.name}: {', '.join(renamed)}")
                continue
            for lf, r_field in zip(layout_reg, r_reg):
                label = lf.name or r_field.name
                direct_checks.append((
                    f"{module}::{rec.name}.{label}",
                    lf.offset,
                    f"core::mem::offset_of!({module}::{rec.name}, {r_field.name}) as u64",
                ))
            if layout_bf:
                for lf, (storage, rust_bf) in zip(layout_bf, r_bfs):
                    abs_start = lf.offset * 8 + lf.bit_start
                    abs_end = lf.offset * 8 + lf.bit_end
                    direct_checks.append((
                        f"{module}::{rec.name}.{lf.name}.bit_start",
                        abs_start,
                        f"(core::mem::offset_of!({module}::{rec.name}, {storage.name}) * 8 + {rust_bf.bit_start}) as u64",
                    ))
                    direct_checks.append((
                        f"{module}::{rec.name}.{lf.name}.bit_end",
                        abs_end,
                        f"(core::mem::offset_of!({module}::{rec.name}, {storage.name}) * 8 + {rust_bf.bit_end}) as u64",
                    ))
                bitfield_records += 1

        checked_records += 1
        if res.is_anonymous:
            anonymous_records += 1

    return {
        "c_values": c_values,
        "c_scalar_checks": c_scalar_checks,
        "direct_checks": direct_checks,
        "bitfield_cases": bitfield_cases,
        "checked_records": checked_records,
        "anonymous_records": anonymous_records,
        "bitfield_records": bitfield_records,
        "skipped": skipped,
    }


def emit_c_bitfield_probes(bitfield_cases):
    if not bitfield_cases:
        return ""
    lines = [
        "static unsigned long long abi_bf_pack_le(const unsigned char *b, unsigned start, unsigned len) {",
        "    unsigned long long out = 0;",
        "    for (unsigned i = 0; i < len; ++i)",
        "        out |= ((unsigned long long)b[start + i]) << (8U * i);",
        "    return out;",
        "}",
    ]
    for idx, case in enumerate(bitfield_cases):
        ty_name = f"abi_bf_t_{idx}"
        val_lit = f"{case.value}LL" if case.is_signed else f"{case.value}ULL"
        lines.append(f"typedef {case.c_type} {ty_name};")
        for chunk_start, chunk_len, fn_name in case.chunks:
            lines.append(
                f"unsigned long long {fn_name}(void);\n"
                f"unsigned long long {fn_name}(void) {{\n"
                f"    const union {{ {ty_name} v; unsigned char b[sizeof({ty_name})]; }} u = {{ .v = {{ .{case.c_field} = {val_lit} }} }};\n"
                f"    return abi_bf_pack_le(u.b, {chunk_start}U, {chunk_len}U);\n"
                f"}}"
            )
        cast = "(unsigned long long)(long long)" if case.is_signed else "(unsigned long long)"
        lines.append(
            f"unsigned long long {case.read_fn}(void);\n"
            f"unsigned long long {case.read_fn}(void) {{\n"
            f"    const union {{ {ty_name} v; unsigned char b[sizeof({ty_name})]; }} u = {{ .v = {{ .{case.c_field} = {val_lit} }} }};\n"
            f"    return {cast}(u.v.{case.c_field});\n"
            f"}}"
        )
    return "\n".join(lines) + "\n"


def parse_llvm_const_fn_u64(ir_text, fn_name):
    match = re.search(rf"define [^{{]*@{re.escape(fn_name)}\(\)[^{{]*\{{(.*?)\}}", ir_text, re.S)
    if not match:
        raise SystemExit(f"Missing bitfield probe function in LLVM IR: {fn_name}")
    ret = re.search(r"ret i64 (-?\d+)", match.group(1))
    if not ret:
        raise SystemExit(f"Bitfield probe function did not constant-fold: {fn_name}:\n{match.group(1)}")
    return int(ret.group(1)) & 0xFFFFFFFFFFFFFFFF


def evaluate_c_probes(flags, source, cwd, probe_c_path, probe_ir_path, symbol_name, c_values, bitfield_cases):
    """Compile C layout + bitfield probes to LLVM IR and return (scalar_values, bitfield_results)."""
    parts = [f'#include "{source}"']
    if c_values:
        parts.append(
            f"extern const unsigned long long {symbol_name}[];\n"
            f"const unsigned long long {symbol_name}[] = {{\n" + ",\n".join(c_values) + "\n};"
        )
    if bitfield_cases:
        parts.append(emit_c_bitfield_probes(bitfield_cases))
    probe_c_path.write_text("\n".join(parts) + "\n")
    extra_flags = ["-O2", "-g0"] if bitfield_cases else []
    proc = subprocess.run(
        flags + extra_flags + ["-S", "-emit-llvm", "-o", str(probe_ir_path), str(probe_c_path)],
        cwd=cwd,
        stderr=subprocess.PIPE,
        text=True,
    )
    if proc.returncode != 0:
        if proc.stderr:
            sys.stderr.write(proc.stderr)
        proc.check_returncode()
    ir_text = probe_ir_path.read_text()

    scalar_values = []
    if c_values:
        line = next(
            (ln for ln in ir_text.splitlines() if ln.startswith(f"@{symbol_name} =")),
            None,
        )
        if line is None:
            raise SystemExit(f"Missing Clang layout probe symbol @{symbol_name} for {source}")
        scalar_values = [int(value) for value in re.findall(r"i64 (\d+)", line)]
        if len(scalar_values) != len(c_values):
            raise SystemExit(f"Unexpected Clang layout probe output for {source}")

    bitfield_results = []
    for case in bitfield_cases:
        chunk_vals = [parse_llvm_const_fn_u64(ir_text, fn_name) for _, _, fn_name in case.chunks]
        read_val = parse_llvm_const_fn_u64(ir_text, case.read_fn)
        bitfield_results.append((case, chunk_vals, read_val))

    return scalar_values, bitfield_results


def emit_rust_unit_checks(c_scalar_checks, scalar_values, direct_checks, bitfield_results):
    """Return (expected_pairs, rust_lines, bitfield_check_count) for one translation unit."""
    expected = []
    rust_lines = []
    scalar_exprs = []

    for (label, rust_expr), c_val in zip(c_scalar_checks, scalar_values):
        expected.append((label, c_val))
        scalar_exprs.append(rust_expr)

    for label, c_val, rust_expr in direct_checks:
        expected.append((label, c_val))
        scalar_exprs.append(rust_expr)

    if scalar_exprs:
        rust_lines.append("    const SCALARS: &[u64] = &[")
        for expr in scalar_exprs:
            rust_lines.append(f"        {expr},")
        rust_lines.append("    ];")
        rust_lines.append('    for &v in SCALARS { println!("{v}"); }')

    bf_checks = 0
    for case, chunk_vals, c_read_val in bitfield_results:
        full_ty = f"{case.rust_module}::{case.rust_type}"
        access = "v" + "".join(f".{fname}" for _, fname in case.rust_field_path)
        read_access = "from_c" + "".join(f".{fname}" for _, fname in case.rust_field_path)
        val_expr = ("true" if case.value != 0 else "false") if case.is_bool else f"{case.value} as _"
        if case.is_bool:
            read_expr = f"unsafe {{ u64::from({access}.{case.rust_bf_name}()) }}"
            from_c_read_expr = f"unsafe {{ u64::from({read_access}.{case.rust_bf_name}()) }}"
        else:
            read_cast = "as i64 as u64" if case.is_signed else "as u64"
            read_expr = f"unsafe {{ {access}.{case.rust_bf_name}() {read_cast} }}"
            from_c_read_expr = f"unsafe {{ {read_access}.{case.rust_bf_name}() {read_cast} }}"
        rust_lines.append("    #[allow(unused_unsafe)] {")
        rust_lines.append(f"        let mut v: {full_ty} = unsafe {{ core::mem::zeroed() }};")
        rust_lines.append(f"        unsafe {{ {access}.set_{case.rust_bf_name}({val_expr}); }}")
        rust_lines.append(
            f"        let bytes = unsafe {{ core::slice::from_raw_parts((&v as *const {full_ty}).cast::<u8>(), core::mem::size_of::<{full_ty}>()) }};"
        )
        for (chunk_start, chunk_len, _), c_chunk_val in zip(case.chunks, chunk_vals):
            rust_lines.append(
                f"        let mut packed: u64 = 0;\n"
                f"        for i in 0..{chunk_len}usize {{ packed |= (bytes[{chunk_start} + i] as u64) << (8 * i); }}\n"
                f'        println!("{{packed}}");'
            )
            expected.append((f"{case.label}.bytes[{chunk_start}..{chunk_start + chunk_len}]", c_chunk_val))
            bf_checks += 1
        rust_lines.append(
            f"        let outside = bytes.iter().enumerate().filter(|&(i, &b)| !({case.span_start}..{case.span_start + case.span_len}).contains(&i) && b != 0).count() as u64;\n"
            f'        println!("{{outside}}");'
        )
        expected.append((f"{case.label}.outside_zero", 0))
        bf_checks += 1
        rust_lines.append(f'        println!("{{}}", {read_expr});')
        expected.append((f"{case.label}.read_back", c_read_val))
        bf_checks += 1
        # Reverse roundtrip: write C's exact bytes into a fresh Rust struct and read via Rust accessor.
        rust_lines.append(f"        let mut from_c: {full_ty} = unsafe {{ core::mem::zeroed() }};")
        rust_lines.append(
            f"        let dst = unsafe {{ core::slice::from_raw_parts_mut((&mut from_c as *mut {full_ty}).cast::<u8>(), core::mem::size_of::<{full_ty}>()) }};"
        )
        for (chunk_start, chunk_len, _), c_chunk_val in zip(case.chunks, chunk_vals):
            for byte_i in range(chunk_len):
                bval = (c_chunk_val >> (8 * byte_i)) & 0xFF
                rust_lines.append(f"        dst[{chunk_start + byte_i}] = {bval};")
        rust_lines.append(f'        println!("{{}}", {from_c_read_expr});')
        expected.append((f"{case.label}.c_bytes_to_rust_read", c_read_val))
        bf_checks += 1
        rust_lines.append("    }")

    return expected, rust_lines, bf_checks
