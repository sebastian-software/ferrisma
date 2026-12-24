//! What one Rust source file contributes to the safety measurement of
//! libavif-rs ADR 0059: its function-body lines, safe and `unsafe`, and its
//! `unsafe` regions.
//!
//! The definitions, which `codecs/libavif-rs/crates/aom/UNSAFE.md` repeats
//! for readers:
//!
//! - A **function body** is the block of a `fn` that has one: a free
//!   function, a method of an `impl`, a default method of a trait, a function
//!   nested in another body, and a function written inside macro input. Its
//!   braces are not part of it.
//! - A **function-body line** is a source line with at least one token of a
//!   function body on it. Blank lines and lines that hold only comments
//!   (doc comments included) have none. Items nested in a body (a `static`
//!   table, a type, an `extern` block, a `use`, a macro definition) are
//!   declarations and do not count; a nested function counts as its own
//!   function.
//! - A line is **`unsafe`** when one of its body tokens lies in the body of
//!   an `unsafe fn` or in an `unsafe` block (from the keyword to the closing
//!   brace); otherwise it is **safe**. A closure inherits its surroundings; a
//!   nested function does not.
//! - An **`unsafe` region** is an outermost piece of code the compiler does
//!   not check: the body of an `unsafe fn`, an `unsafe` block that is not
//!   already inside a region (also outside any function, as in the
//!   initializer of a `static`), or an `unsafe impl`. Declarations without
//!   code are not regions: `unsafe trait`, an `unsafe fn` without a body,
//!   `extern` blocks, function pointer types.
//! - A region **has a `SAFETY:` comment** when a comment with that marker
//!   lies inside it, or in the comment lines directly above its first line,
//!   or (for a block) directly above the first line of the statement or item
//!   that contains it.
//! - **Test code is left out**, decided per item: `#[test]`, `#[bench]`, and
//!   a `#[cfg(..)]` that cannot hold without `test` or one of the crate's
//!   test-only features.
//! - **Macros are measured as written, not as expanded.** Macro input is not
//!   Rust syntax before expansion, so inside it three token shapes are
//!   recognized: `unsafe { .. }`, `unsafe impl`, and a function item
//!   (`fn name` or `fn $name`, its parameter list, its braces) with the
//!   qualifiers in front of it. A function that a macro generates therefore
//!   counts once, where the macro defines it.
//! - **A block given to a macro outside a function** (`name!(.., { .. })` as
//!   an item) is the body of a function when the `macro_rules! name` of the
//!   same file writes a function around a `$body:block` fragment
//!   (`fn $name(..) $body`): then each `{ .. }` of the call counts as that
//!   body, `unsafe` and one region if the function is. Other macros of the
//!   file use braces as their own syntax, and their calls are read like any
//!   macro input. A call with a `{ .. }` to a macro the file does not define
//!   stops the tool: it cannot tell what becomes of the block.
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    str::FromStr,
};

use proc_macro2::{Delimiter, Ident, Spacing, Span, TokenStream, TokenTree};
use quote::ToTokens;
use syn::{
    Attribute, Block, Expr, ExprLit, ExprPath, ExprUnsafe, ImplItem, ImplItemFn, Item, ItemFn,
    ItemForeignMod, ItemImpl, ItemMod, ItemStatic, Lit, LitStr, Macro, Meta, Safety, Signature,
    Stmt, Token, TraitItem, TraitItemFn, Type, Visibility,
    punctuated::Punctuated,
    spanned::Spanned,
    visit::{self, Visit},
};

use crate::comments::{Comment, comments};

/// The marker of a safety comment, as Clippy's
/// `undocumented_unsafe_blocks` expects it.
pub const MARKER: &str = "SAFETY:";

const NONE: u8 = 0;
const SAFE: u8 = 1;
const UNSAFE: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The body of an `unsafe fn`.
    Function,
    /// An `unsafe` block outside any other region.
    Block,
    /// An `unsafe impl`.
    Impl,
    /// A block given, outside a function, to a macro that makes it the body
    /// of an `unsafe fn`.
    MacroBlock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub kind: Kind,
    /// The function's name; for a block the function or item it is in; for
    /// an impl `Trait for Type`.
    pub name: String,
    /// The line of the region's first token (1-based).
    pub line: usize,
    /// The text of its `SAFETY:` comment.
    pub safety: Option<String>,
    /// It names a function or static that an `extern` block of the file
    /// declares, or a `libc::` item.
    pub foreign: bool,
}

/// A function or a `static` that stands in a module by itself: not in an
/// `impl`, a trait, another body or macro input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleItem {
    pub name: String,
    /// Its tokens without comments, visibility and attributes (except
    /// `#[target_feature]`, which a kernel is compiled for), so that two
    /// copies are equal however they are formatted or exported, and whatever
    /// number C2Rust gave their temporaries.
    pub text: String,
    pub function: bool,
    /// The function-body lines inside the item.
    pub safe_lines: usize,
    pub unsafe_lines: usize,
    /// For each `unsafe` region inside the item, in the order of the text,
    /// whether it has a `SAFETY:` comment.
    pub documented: Vec<bool>,
    /// No other token stands on the lines of the item, so that its lines are
    /// its own.
    pub apart: bool,
}

/// A file this one pulls into the crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Child {
    /// `mod name;`, with its `#[path]` and the directories that the inline
    /// modules around it add: their names, or their own `#[path]`.
    Module {
        name: String,
        path: Option<String>,
        parents: Vec<String>,
        /// The outermost inline module has a `#[path]`, which starts at the
        /// directory of this file and not at the one of its modules.
        beside_file: bool,
        test_only: bool,
    },
    /// `include!("path")`.
    Include { path: String, test_only: bool },
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Measured {
    pub safe_lines: usize,
    pub unsafe_lines: usize,
    pub regions: Vec<Region>,
    pub items: Vec<ModuleItem>,
    /// The file starts with `#![forbid(unsafe_code)]`, plainly or for
    /// non-test builds (`#![cfg_attr(not(test), forbid(unsafe_code))]`).
    pub forbids_unsafe: bool,
    pub children: Vec<Child>,
}

/// The source text with what the tokenizer and the comment scanner say
/// about each byte.
struct Source<'a> {
    text: &'a str,
    /// The byte belongs to a token that is not a doc comment.
    token: Vec<bool>,
    comments: Vec<Comment>,
    /// The byte offset at which each line starts.
    lines: Vec<usize>,
}

impl Source<'_> {
    /// The 1-based line of a byte offset.
    fn line(&self, at: usize) -> usize {
        self.lines.partition_point(|start| *start <= at)
    }

    fn line_range(&self, line: usize) -> Range<usize> {
        let end = self.lines.get(line).copied().unwrap_or(self.text.len());
        self.lines[line - 1]..end
    }

    fn comment_at(&self, at: usize) -> Option<usize> {
        let index = self.comments.partition_point(|c| c.range.end <= at);
        (self.comments.get(index)?.range.start <= at).then_some(index)
    }

    /// The line holds comments and no token.
    fn comment_only(&self, line: usize) -> bool {
        let range = self.line_range(line);
        !range.clone().any(|at| self.token[at])
            && range.clone().any(|at| self.comment_at(at).is_some())
    }

    /// The comments on a line.
    fn comments_on(&self, line: usize) -> Range<usize> {
        let range = self.line_range(line);
        let first = self
            .comments
            .partition_point(|c| c.range.end <= range.start);
        let last = self.comments.partition_point(|c| c.range.start < range.end);
        first..last.max(first)
    }

    /// The text of a comment without its delimiters and decoration.
    fn comment_text(&self, index: usize) -> String {
        let comment = &self.comments[index];
        let text = &self.text[comment.range.clone()];
        let body = if comment.line {
            text.trim_start_matches('/').trim_start_matches('!')
        } else {
            text.strip_prefix("/*")
                .and_then(|t| t.strip_suffix("*/"))
                .unwrap_or(text)
                .trim_start_matches(['*', '!'])
        };
        body.lines()
            .map(|line| line.trim().trim_start_matches('*').trim())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The safety comment that starts in comment `index`: the text after the
    /// marker, continued over the `//` lines that directly follow it.
    fn safety_text(&self, index: usize) -> Option<String> {
        let first = self.comment_text(index);
        let mut text = first[first.find(MARKER)? + MARKER.len()..].to_string();
        let mut last = index;
        while self.comments[last].line
            && let Some(next) = self.comments.get(last + 1)
            && next.line
            && self.line(next.range.start) == self.line(self.comments[last].range.start) + 1
            && self.comment_only(self.line(next.range.start))
        {
            let more = self.comment_text(last + 1);
            if more.is_empty() || more.contains(MARKER) {
                break;
            }
            text.push(' ');
            text.push_str(&more);
            last += 1;
        }
        Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    /// The safety comment of a region: inside `range`, or in the comment
    /// lines directly above one of the `anchors`.
    fn safety(&self, range: &Range<usize>, anchors: &[usize]) -> Option<String> {
        let first = self
            .comments
            .partition_point(|c| c.range.start < range.start);
        let inside = self.comments[first..]
            .iter()
            .take_while(|c| c.range.end <= range.end)
            .position(|c| self.text[c.range.clone()].contains(MARKER))
            .map(|offset| first + offset);
        if let Some(index) = inside {
            return self.safety_text(index);
        }
        for &anchor in anchors {
            let mut line = anchor;
            while line > 1 && self.comment_only(line - 1) {
                line -= 1;
                let marked = self
                    .comments_on(line)
                    .find(|index| self.text[self.comments[*index].range.clone()].contains(MARKER));
                if let Some(index) = marked {
                    return self.safety_text(index);
                }
            }
        }
        None
    }
}

/// Marks the bytes of every token of `stream` that is not a doc comment.
fn mark_tokens(stream: TokenStream, source: &Source, token: &mut [bool]) -> Result<(), String> {
    for tree in stream {
        let span = tree.span();
        let range = span.byte_range();
        if let Some(index) = source.comment_at(range.start) {
            if !source.comments[index].doc {
                return Err(format!(
                    "line {}: the tokenizer sees a token where the comment scanner sees a comment",
                    source.line(range.start)
                ));
            }
            // The `#[doc = ".."]` the tokenizer makes of a doc comment.
            continue;
        }
        match tree {
            TokenTree::Group(group) => {
                if group.delimiter() != Delimiter::None {
                    token[group.span_open().byte_range()].fill(true);
                    token[group.span_close().byte_range()].fill(true);
                }
                mark_tokens(group.stream(), source, token)?;
            }
            _ => token[range].fill(true),
        }
    }
    Ok(())
}

/// `Some(false)`: the predicate cannot hold in a build without tests.
/// `Some(true)`: it always holds. `None`: it depends on something else.
fn holds(meta: &Meta, test_features: &[&str]) -> Option<bool> {
    match meta {
        Meta::Path(path) if path.is_ident("test") => Some(false),
        Meta::NameValue(pair) if pair.path.is_ident("feature") => match &pair.value {
            Expr::Lit(ExprLit {
                lit: Lit::Str(name),
                ..
            }) if test_features.contains(&name.value().as_str()) => Some(false),
            _ => None,
        },
        Meta::List(list) => {
            let nested = list
                .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                .ok()?;
            let values: Vec<_> = nested.iter().map(|m| holds(m, test_features)).collect();
            if list.path.is_ident("all") {
                if values.contains(&Some(false)) {
                    Some(false)
                } else {
                    values.iter().all(|v| *v == Some(true)).then_some(true)
                }
            } else if list.path.is_ident("any") {
                if values.contains(&Some(true)) {
                    Some(true)
                } else {
                    values.iter().all(|v| *v == Some(false)).then_some(false)
                }
            } else if list.path.is_ident("not") && values.len() == 1 {
                values[0].map(|v| !v)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The item exists only in test builds.
fn test_only(attrs: &[Attribute], test_features: &[&str]) -> bool {
    attrs.iter().any(|attr| {
        let path = attr.path();
        path.is_ident("test")
            || path.is_ident("bench")
            || (path.is_ident("cfg")
                && attr
                    .parse_args::<Meta>()
                    .ok()
                    .and_then(|meta| holds(&meta, test_features))
                    == Some(false))
    })
}

/// The names C2Rust gives to temporaries: `fresh12`.
fn is_fresh(name: &str) -> bool {
    name.strip_prefix("fresh").is_some_and(|digits| {
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
    })
}

/// Writes the tokens of an item so that two copies give the same text.
#[derive(Default)]
struct PlainText {
    out: String,
    /// The temporaries in scope, as C2Rust numbered them through a whole
    /// file, with the number they get here: counted from the item's start.
    fresh: Vec<(String, usize)>,
    count: usize,
}

impl PlainText {
    fn word(&mut self, text: &str) {
        self.out.push_str(text);
        self.out.push(' ');
    }

    /// Writes `stream` without its comments. Every other token counts, also a
    /// last comma: `(a,)` is not `(a)`, and a macro sees each token.
    ///
    /// Only a name that a `let fresh12 =` of the item binds is renumbered,
    /// from the end of that statement to the end of the block around it.
    /// The same name stays as it is where it is not that variable: in a path,
    /// as a field or a macro, and in the input of a macro (`literal`).
    fn tokens(&mut self, stream: TokenStream, literal: bool, braces: bool) {
        let scope = self.fresh.len();
        let mut bound = None;
        let trees: Vec<TokenTree> = stream.into_iter().collect();
        let mut at = 0;
        while at < trees.len() {
            match &trees[at] {
                TokenTree::Group(group) => {
                    let (open, close) = match group.delimiter() {
                        Delimiter::Parenthesis => ("(", ")"),
                        Delimiter::Bracket => ("[", "]"),
                        Delimiter::Brace => ("{", "}"),
                        Delimiter::None => ("", ""),
                    };
                    let call = at >= 2
                        && is_punct(trees.get(at - 1), '!')
                        && matches!(&trees[at - 2], TokenTree::Ident(_));
                    self.word(open);
                    self.tokens(
                        group.stream(),
                        literal || call,
                        group.delimiter() == Delimiter::Brace,
                    );
                    self.word(close);
                }
                // `///` is `#[doc = ".."]` to the tokenizer.
                TokenTree::Punct(punct)
                    if punct.as_char() == '#'
                        && matches!(trees.get(at + 1), Some(TokenTree::Group(group))
                            if is_word(group.stream().into_iter().next().as_ref(), &["doc"])) =>
                {
                    at += 1;
                }
                TokenTree::Punct(punct) => {
                    self.out.push(punct.as_char());
                    if punct.spacing() == Spacing::Alone {
                        self.out.push(' ');
                    }
                    if punct.as_char() == ';' {
                        self.fresh.extend(bound.take());
                    }
                }
                TokenTree::Ident(name) if !literal && is_fresh(&name.to_string()) => {
                    let name = name.to_string();
                    let binds = at >= 1
                        && is_word(trees.get(at - 1), &["let"])
                        && is_punct(trees.get(at + 1), '=');
                    let (last, next) = (at.checked_sub(1).map(|i| &trees[i]), trees.get(at + 1));
                    let edge = |tree: Option<&TokenTree>| tree.is_none() || is_punct(tree, ',');
                    let elsewhere = is_punct(last, '.')
                        || is_punct(last, ':')
                        || is_punct(next, ':')
                        || is_punct(next, '!')
                        // `S { fresh12 }` also names the field.
                        || (braces && edge(last) && edge(next));
                    let known = self.fresh.iter().rev().find(|(known, _)| *known == name);
                    if binds {
                        self.count += 1;
                        bound = Some((name, self.count));
                        self.word(&format!("fresh #{}", self.count));
                    } else if let Some((_, number)) = known
                        && !elsewhere
                    {
                        let number = *number;
                        self.word(&format!("fresh #{number}"));
                    } else {
                        self.word(&name);
                    }
                }
                other => self.word(&other.to_string()),
            }
            at += 1;
        }
        self.fresh.truncate(scope);
    }
}

fn has_ident(stream: TokenStream, name: &str) -> bool {
    stream.into_iter().any(|tree| match tree {
        TokenTree::Ident(ident) => ident == name,
        TokenTree::Group(group) => has_ident(group.stream(), name),
        _ => false,
    })
}

/// `#![forbid(unsafe_code)]`, plainly or for every build but the tests.
fn forbids_unsafe(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let Meta::List(list) = &attr.meta else {
            return false;
        };
        let arguments: String = list.tokens.to_string().split_whitespace().collect();
        (list.path.is_ident("forbid") && arguments == "unsafe_code")
            || (list.path.is_ident("cfg_attr") && arguments == "not(test),forbid(unsafe_code)")
    })
}

fn item_attrs(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(i) => &i.attrs,
        Item::Enum(i) => &i.attrs,
        Item::ExternCrate(i) => &i.attrs,
        Item::Fn(i) => &i.attrs,
        Item::ForeignMod(i) => &i.attrs,
        Item::Impl(i) => &i.attrs,
        Item::Macro(i) => &i.attrs,
        Item::Mod(i) => &i.attrs,
        Item::Static(i) => &i.attrs,
        Item::Struct(i) => &i.attrs,
        Item::Trait(i) => &i.attrs,
        Item::TraitAlias(i) => &i.attrs,
        Item::Type(i) => &i.attrs,
        Item::Union(i) => &i.attrs,
        Item::Use(i) => &i.attrs,
        _ => &[],
    }
}

/// What a file declares that the measurement of its code needs: the names
/// of its `extern` blocks, and for each `macro_rules!` whether it writes a
/// function around a block of its caller, and whether that function is
/// `unsafe`.
#[derive(Default)]
struct Declared {
    foreign: BTreeSet<String>,
    macros: BTreeMap<String, Option<bool>>,
}

/// The names of the `$name:block` fragments of a macro definition.
fn block_fragments(stream: TokenStream, found: &mut BTreeSet<String>) {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    for (i, tree) in trees.iter().enumerate() {
        match tree {
            TokenTree::Group(group) => block_fragments(group.stream(), found),
            TokenTree::Punct(punct) if punct.as_char() == '$' => {
                if let Some(TokenTree::Ident(name)) = trees.get(i + 1)
                    && is_punct(trees.get(i + 2), ':')
                    && is_word(trees.get(i + 3), &["block"])
                {
                    found.insert(name.to_string());
                }
            }
            _ => {}
        }
    }
}

/// Whether a macro definition writes a function whose body is one of its
/// block `fragments`, and whether such a function is `unsafe`.
fn fragment_bodies(stream: TokenStream, fragments: &BTreeSet<String>, found: &mut Option<bool>) {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    for (i, tree) in trees.iter().enumerate() {
        match tree {
            TokenTree::Group(group) => fragment_bodies(group.stream(), fragments, found),
            TokenTree::Ident(word) if word == "fn" => {
                if let Some(shape) = function_shape(&trees, i, fragments)
                    && matches!(shape.body, Body::Fragment(_))
                {
                    *found = Some(found.unwrap_or(false) | shape.is_unsafe);
                }
            }
            _ => {}
        }
    }
}

impl<'ast> Visit<'ast> for Declared {
    fn visit_item_foreign_mod(&mut self, node: &'ast ItemForeignMod) {
        for item in &node.items {
            match item {
                syn::ForeignItem::Fn(f) => self.foreign.insert(f.sig.ident.to_string()),
                syn::ForeignItem::Static(s) => self.foreign.insert(s.ident.to_string()),
                _ => false,
            };
        }
    }

    fn visit_item_macro(&mut self, node: &'ast syn::ItemMacro) {
        if let (Some(name), true) = (&node.ident, node.mac.path.is_ident("macro_rules")) {
            let mut fragments = BTreeSet::new();
            block_fragments(node.mac.tokens.clone(), &mut fragments);
            let mut found = None;
            fragment_bodies(node.mac.tokens.clone(), &fragments, &mut found);
            // Two definitions of one name: what either does.
            let entry = self.macros.entry(name.to_string()).or_default();
            *entry = match (*entry, found) {
                (Some(a), Some(b)) => Some(a | b),
                (a, b) => a.or(b),
            };
        }
    }
}

/// The statement or item around the code being visited: a safety comment
/// may stand above it.
#[derive(Clone, Copy)]
enum Around<'ast> {
    Stmt(&'ast Stmt),
    Item(&'ast Item),
}

struct Pending {
    region: Region,
    range: Range<usize>,
    anchors: Vec<usize>,
}

/// An item to compare with other modules' copies, with its place.
struct Standing {
    name: String,
    text: String,
    function: bool,
    range: Range<usize>,
}

struct Walker<'a, 'ast> {
    source: &'a Source<'a>,
    test_features: &'a [&'a str],
    declared: Declared,
    /// The block fragments of the macro definition being scanned.
    fragments: BTreeSet<String>,
    class: Vec<u8>,
    regions: Vec<Pending>,
    items: Vec<Standing>,
    children: Vec<Child>,
    errors: Vec<String>,
    /// Inside test-only code: only `children` are collected.
    testing: bool,
    in_body: bool,
    /// The region the visited code is in.
    region: Option<usize>,
    /// The function or item the visited code is in.
    context: String,
    parents: Vec<String>,
    beside_file: bool,
    around: Vec<Around<'ast>>,
}

impl<'ast> Walker<'_, 'ast> {
    fn paint(&mut self, range: Range<usize>, class: u8) {
        self.class[range].fill(class);
    }

    fn open_region(
        &mut self,
        kind: Kind,
        name: String,
        range: Range<usize>,
        mut anchors: Vec<usize>,
    ) -> usize {
        let line = self.source.line(range.start);
        anchors.push(line);
        self.regions.push(Pending {
            region: Region {
                kind,
                name,
                line,
                safety: None,
                foreign: false,
            },
            range,
            anchors,
        });
        self.regions.len() - 1
    }

    /// Notes an item whose tokens after the visibility are `parts`.
    fn stand(
        &mut self,
        name: &Ident,
        function: bool,
        parts: &[&dyn ToTokens],
        range: Range<usize>,
    ) {
        let mut text = PlainText::default();
        for part in parts {
            text.tokens(part.to_token_stream(), false, false);
        }
        self.items.push(Standing {
            name: name.to_string(),
            text: text.out,
            function,
            range,
        });
    }

    /// The first line of the innermost statement or item around the code.
    fn around_line(&self) -> Vec<usize> {
        let span = match self.around.last() {
            Some(Around::Stmt(stmt)) => stmt.span(),
            Some(Around::Item(item)) => item.span(),
            None => return Vec::new(),
        };
        vec![span.start().line]
    }

    /// The item being visited is not test code and stands in a module (or an
    /// inline module), not in a body.
    fn standing(&self) -> bool {
        !self.testing
            && self
                .around
                .iter()
                .rev()
                .skip(1)
                .all(|around| matches!(around, Around::Item(Item::Mod(_))))
    }

    /// An `unsafe` block from its keyword to its closing brace. Returns what
    /// `leave_block` restores.
    fn enter_block(&mut self, range: Range<usize>) -> Option<usize> {
        let saved = self.region;
        if self.in_body {
            self.paint(range.clone(), UNSAFE);
        }
        if self.region.is_none() {
            let anchors = self.around_line();
            self.region = Some(self.open_region(Kind::Block, self.context.clone(), range, anchors));
        }
        saved
    }

    fn function(
        &mut self,
        attrs: &'ast [Attribute],
        vis: Option<&'ast Visibility>,
        sig: &'ast Signature,
        block: &'ast Block,
    ) {
        if self.testing || test_only(attrs, self.test_features) {
            return;
        }
        let open = block.brace_token.span.open().byte_range().end;
        let close = block.brace_token.span.close().byte_range().start;
        let is_unsafe = matches!(sig.safety, Safety::Unsafe(_));
        let name = sig.ident.to_string();
        let saved = (
            self.in_body,
            self.region,
            std::mem::replace(&mut self.context, name.clone()),
        );
        self.paint(open..close, if is_unsafe { UNSAFE } else { SAFE });
        self.in_body = true;
        self.region = is_unsafe.then(|| {
            let start = item_start(attrs, vis, sig).byte_range().start;
            self.open_region(Kind::Function, name, start..close + 1, Vec::new())
        });
        for stmt in &block.stmts {
            self.visit_stmt(stmt);
        }
        (self.in_body, self.region, self.context) = saved;
    }

    /// Macro input and syntax the parser keeps as tokens: see the module
    /// documentation for the three shapes recognized here.
    fn scan(&mut self, stream: TokenStream) {
        let trees: Vec<TokenTree> = stream.into_iter().collect();
        let mut i = 0;
        while i < trees.len() {
            match &trees[i] {
                TokenTree::Ident(word) if word == "unsafe" => match trees.get(i + 1) {
                    Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Brace => {
                        let range =
                            word.span().byte_range().start..group.span_close().byte_range().end;
                        let saved = self.enter_block(range);
                        self.scan(group.stream());
                        self.region = saved;
                        i += 2;
                        continue;
                    }
                    Some(TokenTree::Ident(next)) if next == "impl" => {
                        let range = word.span().byte_range();
                        self.open_region(Kind::Impl, "impl".to_string(), range, Vec::new());
                    }
                    _ => {}
                },
                TokenTree::Ident(word) if word == "fn" => {
                    match function_shape(&trees, i, &self.fragments) {
                        Some(Shape {
                            body: Body::Fragment(end),
                            ..
                        }) => {
                            // The caller writes the body: counted at the call.
                            i = end + 1;
                            continue;
                        }
                        Some(Shape {
                            name,
                            is_unsafe,
                            start,
                            body: Body::Braces(at),
                        }) => {
                            let TokenTree::Group(body) = &trees[at] else {
                                unreachable!()
                            };
                            let open = body.span_open().byte_range().end;
                            let close = body.span_close().byte_range().start;
                            let saved = (
                                self.in_body,
                                self.region,
                                std::mem::replace(&mut self.context, name.clone()),
                            );
                            self.paint(open..close, if is_unsafe { UNSAFE } else { SAFE });
                            self.in_body = true;
                            self.region = is_unsafe.then(|| {
                                let first = trees[start].span().byte_range().start;
                                self.open_region(Kind::Function, name, first..close + 1, Vec::new())
                            });
                            self.scan(body.stream());
                            (self.in_body, self.region, self.context) = saved;
                            i = at + 1;
                            continue;
                        }
                        None => {}
                    }
                }
                TokenTree::Group(group) => self.scan(group.stream()),
                _ => {}
            }
            i += 1;
        }
    }

    /// The arguments of a call, outside a function, to a macro that writes
    /// a function around its caller's block: each outermost `{ .. }` is that
    /// function's body (see the module documentation).
    fn scan_call(&mut self, stream: TokenStream, name: &str, is_unsafe: bool) {
        let trees: Vec<TokenTree> = stream.into_iter().collect();
        let mut i = 0;
        while i < trees.len() {
            match &trees[i] {
                TokenTree::Ident(word)
                    if word == "unsafe" && is_group(trees.get(i + 1), Delimiter::Brace) =>
                {
                    let TokenTree::Group(group) = &trees[i + 1] else {
                        unreachable!()
                    };
                    let range = word.span().byte_range().start..group.span_close().byte_range().end;
                    let saved = self.enter_block(range);
                    self.scan(group.stream());
                    self.region = saved;
                    i += 1;
                }
                TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => {
                    let open = group.span_open().byte_range();
                    let close = group.span_close().byte_range();
                    let saved = (
                        self.in_body,
                        self.region,
                        std::mem::replace(&mut self.context, format!("{name}!")),
                    );
                    self.paint(open.end..close.start, if is_unsafe { UNSAFE } else { SAFE });
                    self.in_body = true;
                    self.region = is_unsafe.then(|| {
                        let anchors = self.around_line();
                        self.open_region(
                            Kind::MacroBlock,
                            format!("{name}!"),
                            open.start..close.end,
                            anchors,
                        )
                    });
                    self.scan(group.stream());
                    (self.in_body, self.region, self.context) = saved;
                }
                TokenTree::Group(group) => self.scan_call(group.stream(), name, is_unsafe),
                _ => {}
            }
            i += 1;
        }
    }
}

/// The first token of a function item.
fn item_start(attrs: &[Attribute], vis: Option<&Visibility>, sig: &Signature) -> Span {
    if let Some(attr) = attrs
        .iter()
        .find(|attr| matches!(attr.style, syn::AttrStyle::Outer))
    {
        return attr.pound_token.span;
    }
    match vis {
        Some(Visibility::Public(token)) => return token.span,
        Some(Visibility::Restricted(restricted)) => return restricted.pub_token.span,
        _ => {}
    }
    if let Some(token) = &sig.constness {
        token.span
    } else if let Some(token) = &sig.asyncness {
        token.span
    } else if let Safety::Unsafe(token) = &sig.safety {
        token.span
    } else if let Some(abi) = &sig.abi {
        abi.extern_token.span
    } else {
        sig.fn_token.span
    }
}

/// Where the body of a function in macro input is.
enum Body {
    /// The index of its `{ .. }`.
    Braces(usize),
    /// A `$body:block` fragment of the macro: the index of its name.
    Fragment(usize),
}

struct Shape {
    name: String,
    is_unsafe: bool,
    /// The index of the item's first token, attributes and visibility
    /// included.
    start: usize,
    body: Body,
}

fn has_group(stream: TokenStream, delimiter: Delimiter) -> bool {
    stream.into_iter().any(|tree| match tree {
        TokenTree::Group(group) => {
            group.delimiter() == delimiter || has_group(group.stream(), delimiter)
        }
        _ => false,
    })
}

fn is_word(tree: Option<&TokenTree>, words: &[&str]) -> bool {
    matches!(tree, Some(TokenTree::Ident(ident)) if words.iter().any(|w| ident == w))
}

fn is_punct(tree: Option<&TokenTree>, ch: char) -> bool {
    matches!(tree, Some(TokenTree::Punct(punct)) if punct.as_char() == ch)
}

fn is_group(tree: Option<&TokenTree>, delimiter: Delimiter) -> bool {
    matches!(tree, Some(TokenTree::Group(group)) if group.delimiter() == delimiter)
}

/// The function item whose `fn` keyword is `trees[at]`, if the tokens have
/// that shape: a name (`fn(` is a function pointer type), a parameter list,
/// then a body before any `;`. The body is a `{ .. }` or one of the macro's
/// block `fragments`.
fn function_shape(trees: &[TokenTree], at: usize, fragments: &BTreeSet<String>) -> Option<Shape> {
    let mut next = at + 1;
    let name = match trees.get(next)? {
        TokenTree::Ident(ident) => ident.to_string(),
        TokenTree::Punct(punct) if punct.as_char() == '$' => {
            next += 1;
            match trees.get(next)? {
                TokenTree::Ident(ident) => format!("${ident}"),
                _ => return None,
            }
        }
        _ => return None,
    };
    while !is_group(trees.get(next), Delimiter::Parenthesis) {
        if is_punct(trees.get(next), ';') || is_group(trees.get(next), Delimiter::Brace) {
            return None;
        }
        trees.get(next)?;
        next += 1;
    }
    let body = loop {
        if is_group(trees.get(next), Delimiter::Brace) {
            break Body::Braces(next);
        }
        if is_punct(trees.get(next), '$')
            && matches!(trees.get(next + 1), Some(TokenTree::Ident(name)) if fragments.contains(&name.to_string()))
        {
            break Body::Fragment(next + 1);
        }
        if is_punct(trees.get(next), ';') {
            return None;
        }
        trees.get(next)?;
        next += 1;
    };
    let before = |index: usize| index.checked_sub(1).and_then(|i| trees.get(i));
    let mut start = at;
    let mut is_unsafe = false;
    // Qualifiers: `const`, `async`, `unsafe`, `extern "abi"`.
    loop {
        if matches!(before(start), Some(TokenTree::Literal(_)))
            && is_word(before(start - 1), &["extern"])
        {
            start -= 2;
        } else if is_word(before(start), &["extern", "const", "async"]) {
            start -= 1;
        } else if is_word(before(start), &["unsafe"]) {
            is_unsafe = true;
            start -= 1;
        } else {
            break;
        }
    }
    // Visibility and attributes.
    loop {
        if is_group(before(start), Delimiter::Parenthesis) && is_word(before(start - 1), &["pub"]) {
            start -= 2;
        } else if is_word(before(start), &["pub"]) {
            start -= 1;
        } else if is_group(before(start), Delimiter::Bracket) && is_punct(before(start - 1), '#') {
            start -= 2;
        } else {
            break;
        }
    }
    Some(Shape {
        name,
        is_unsafe,
        start,
        body,
    })
}

impl<'ast> Visit<'ast> for Walker<'_, 'ast> {
    fn visit_item(&mut self, item: &'ast Item) {
        if let Item::Verbatim(tokens) = item {
            if !self.testing {
                self.scan(tokens.clone());
            }
            return;
        }
        if !self.testing && test_only(item_attrs(item), self.test_features) {
            self.testing = true;
            visit::visit_item(self, item);
            self.testing = false;
            return;
        }
        let saved = (self.in_body, self.region);
        if self.in_body && !self.testing {
            self.paint(item.span().byte_range(), NONE);
        }
        self.in_body = false;
        self.region = None;
        self.around.push(Around::Item(item));
        visit::visit_item(self, item);
        self.around.pop();
        (self.in_body, self.region) = saved;
    }

    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        if matches!(stmt, Stmt::Item(_)) {
            return visit::visit_stmt(self, stmt);
        }
        self.around.push(Around::Stmt(stmt));
        visit::visit_stmt(self, stmt);
        self.around.pop();
    }

    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        if self.standing() {
            // A kernel for another CPU feature is another function.
            let features: TokenStream = node
                .attrs
                .iter()
                .filter(|attr| attr.path().is_ident("target_feature"))
                .map(ToTokens::to_token_stream)
                .collect();
            // rustfmt adds a comma after the last parameter when it breaks a
            // signature, which a longer visibility is enough for.
            let mut signature = node.sig.clone();
            signature.inputs.pop_punct();
            let range = node.span().byte_range();
            self.stand(
                &node.sig.ident,
                true,
                &[&features, &signature, &node.block],
                range,
            );
        }
        self.function(&node.attrs, Some(&node.vis), &node.sig, &node.block);
    }

    fn visit_item_static(&mut self, node: &'ast ItemStatic) {
        if self.standing() {
            // As for parameters: rustfmt breaks a table when its line gets
            // too long.
            let mut value = node.expr.clone();
            if let Expr::Array(array) = &mut *value {
                array.elems.pop_punct();
            }
            let range = node.span().byte_range();
            self.stand(
                &node.ident,
                false,
                &[&node.mutability, &node.ty, &value],
                range,
            );
        }
        visit::visit_item_static(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        self.function(&node.attrs, Some(&node.vis), &node.sig, &node.block);
    }

    fn visit_trait_item_fn(&mut self, node: &'ast TraitItemFn) {
        if let Some(block) = &node.default {
            self.function(&node.attrs, None, &node.sig, block);
        }
    }

    fn visit_impl_item(&mut self, node: &'ast ImplItem) {
        match node {
            ImplItem::Verbatim(tokens) if !self.testing => self.scan(tokens.clone()),
            _ => visit::visit_impl_item(self, node),
        }
    }

    fn visit_trait_item(&mut self, node: &'ast TraitItem) {
        match node {
            TraitItem::Verbatim(tokens) if !self.testing => self.scan(tokens.clone()),
            _ => visit::visit_trait_item(self, node),
        }
    }

    fn visit_expr(&mut self, node: &'ast Expr) {
        match node {
            Expr::Verbatim(tokens) if !self.testing => self.scan(tokens.clone()),
            _ => visit::visit_expr(self, node),
        }
    }

    fn visit_item_impl(&mut self, node: &'ast ItemImpl) {
        if let (Some(token), false) = (&node.unsafety, self.testing) {
            let last = |path: &syn::Path| {
                path.segments
                    .last()
                    .map_or(String::new(), |s| s.ident.to_string())
            };
            let target = match &*node.self_ty {
                Type::Path(path) => last(&path.path),
                _ => "..".to_string(),
            };
            let name = match &node.trait_ {
                Some((path, _)) => format!("{} for {target}", last(path)),
                None => target,
            };
            let range =
                token.span.byte_range().start..node.brace_token.span.close().byte_range().end;
            let anchors = self.around_line();
            self.open_region(Kind::Impl, name, range, anchors);
        }
        visit::visit_item_impl(self, node);
    }

    fn visit_item_foreign_mod(&mut self, _: &'ast ItemForeignMod) {
        // Declarations: no code, no region.
    }

    fn visit_item_mod(&mut self, node: &'ast ItemMod) {
        let mut path = None;
        for attr in &node.attrs {
            if attr.path().is_ident("path") {
                match &attr.meta {
                    Meta::NameValue(pair) => match &pair.value {
                        Expr::Lit(ExprLit {
                            lit: Lit::Str(text),
                            ..
                        }) => path = Some(text.value()),
                        _ => self
                            .errors
                            .push(format!("mod {}: unreadable #[path]", node.ident)),
                    },
                    _ => self
                        .errors
                        .push(format!("mod {}: unreadable #[path]", node.ident)),
                }
            } else if attr.path().is_ident("cfg_attr")
                && let Meta::List(list) = &attr.meta
                && has_ident(list.tokens.clone(), "path")
            {
                self.errors.push(format!(
                    "mod {}: a conditional #[path] is not supported",
                    node.ident
                ));
            }
        }
        if node.content.is_some() {
            if self.parents.is_empty() {
                self.beside_file = path.is_some();
            }
            self.parents
                .push(path.unwrap_or_else(|| node.ident.to_string()));
            visit::visit_item_mod(self, node);
            self.parents.pop();
        } else {
            if path.is_some() && !self.parents.is_empty() {
                self.errors.push(format!(
                    "mod {}: #[path] inside an inline module is not supported",
                    node.ident
                ));
            }
            self.children.push(Child::Module {
                name: node.ident.to_string(),
                path,
                parents: self.parents.clone(),
                beside_file: self.beside_file && !self.parents.is_empty(),
                test_only: self.testing,
            });
        }
    }

    fn visit_expr_unsafe(&mut self, node: &'ast ExprUnsafe) {
        if self.testing {
            return visit::visit_expr_unsafe(self, node);
        }
        let range = node.unsafe_token.span.byte_range().start
            ..node.block.brace_token.span.close().byte_range().end;
        let saved = self.enter_block(range);
        visit::visit_expr_unsafe(self, node);
        self.region = saved;
    }

    fn visit_expr_path(&mut self, node: &'ast ExprPath) {
        if let Some(region) = self.region {
            let segments = &node.path.segments;
            let first = segments.first().map(|s| s.ident.to_string());
            if first.as_deref() == Some("libc")
                || (segments.len() == 1
                    && first.is_some_and(|name| self.declared.foreign.contains(&name)))
            {
                self.regions[region].region.foreign = true;
            }
        }
        visit::visit_expr_path(self, node);
    }

    fn visit_macro(&mut self, node: &'ast Macro) {
        if node.path.is_ident("include") {
            match syn::parse2::<LitStr>(node.tokens.clone()) {
                Ok(path) => self.children.push(Child::Include {
                    path: path.value(),
                    test_only: self.testing,
                }),
                Err(_) => self
                    .errors
                    .push("include! with a path that is not one string literal".to_string()),
            }
        } else if self.testing {
        } else if node.path.is_ident("macro_rules") {
            block_fragments(node.tokens.clone(), &mut self.fragments);
            self.scan(node.tokens.clone());
            self.fragments.clear();
        } else if self.in_body {
            self.scan(node.tokens.clone());
        } else {
            let name = node
                .path
                .segments
                .last()
                .map_or(String::new(), |segment| segment.ident.to_string());
            match self.declared.macros.get(&name) {
                Some(Some(is_unsafe)) => {
                    let is_unsafe = *is_unsafe;
                    self.scan_call(node.tokens.clone(), &name, is_unsafe);
                }
                Some(None) => self.scan(node.tokens.clone()),
                None if has_group(node.tokens.clone(), Delimiter::Brace) => {
                    self.errors.push(format!(
                        "line {}: `{name}!` gets a `{{ .. }}` outside a function, and no `macro_rules! {name}` in this file says what becomes of it",
                        node.bang_token.span.start().line
                    ));
                }
                None => self.scan(node.tokens.clone()),
            }
        }
    }
}

/// Measures one source file. With `test_only` the file as a whole is test
/// code and only its `children` are reported.
pub fn measure(text: &str, test_only: bool, test_features: &[&str]) -> Result<Measured, String> {
    if text.starts_with('\u{feff}') || (text.starts_with("#!") && !text.starts_with("#![")) {
        return Err("a byte order mark or shebang line is not supported".to_string());
    }
    let result = measure_tokens(text, test_only, test_features);
    // The tokenizer keeps every text it was given for its spans.
    proc_macro2::extra::invalidate_current_thread_spans();
    result
}

fn measure_tokens(text: &str, test_only: bool, test_features: &[&str]) -> Result<Measured, String> {
    let bytes = text.as_bytes();
    let mut source = Source {
        text,
        token: Vec::new(),
        comments: comments(text)?,
        lines: std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect(),
    };
    let stream = TokenStream::from_str(text).map_err(|e| {
        let at = e.span().start();
        format!("line {}: {e}", at.line)
    })?;
    let mut token = vec![false; bytes.len()];
    mark_tokens(stream.clone(), &source, &mut token)?;
    source.token = token;
    // The comment scanner and the tokenizer must agree on every byte: what
    // is neither a token nor white space is a comment, and nothing else is.
    let mut commented = vec![false; bytes.len()];
    for comment in &source.comments {
        commented[comment.range.clone()].fill(true);
    }
    for (at, byte) in bytes.iter().enumerate() {
        if !source.token[at] && !commented[at] && !byte.is_ascii_whitespace() {
            return Err(format!(
                "line {}: text that is neither a token nor a comment",
                source.line(at)
            ));
        }
    }
    let file: syn::File = syn::parse2(stream).map_err(|e| {
        let at = e.span().start();
        format!("line {}: {e}", at.line)
    })?;
    let mut declared = Declared::default();
    declared.visit_file(&file);
    let mut walker = Walker {
        source: &source,
        test_features,
        declared,
        fragments: BTreeSet::new(),
        class: vec![NONE; bytes.len()],
        regions: Vec::new(),
        items: Vec::new(),
        children: Vec::new(),
        errors: Vec::new(),
        testing: test_only,
        in_body: false,
        region: None,
        context: String::new(),
        parents: Vec::new(),
        beside_file: false,
        around: Vec::new(),
    };
    walker.visit_file(&file);
    if let Some(error) = walker.errors.first() {
        return Err(error.clone());
    }
    let mut measured = Measured {
        forbids_unsafe: forbids_unsafe(&file.attrs),
        children: walker.children,
        ..Measured::default()
    };
    // By line number, so the first entry is unused.
    let mut classes = vec![NONE];
    for line in 1..=source.lines.len() {
        let mut class = NONE;
        for at in source.line_range(line) {
            if source.token[at] && !bytes[at].is_ascii_whitespace() {
                class = class.max(walker.class[at]);
            }
        }
        classes.push(class);
        match class {
            SAFE => measured.safe_lines += 1,
            UNSAFE => measured.unsafe_lines += 1,
            _ => {}
        }
    }
    let mut inside: Vec<(usize, bool)> = Vec::new();
    for pending in walker.regions {
        let mut region = pending.region;
        region.safety = source.safety(&pending.range, &pending.anchors);
        inside.push((pending.range.start, region.safety.is_some()));
        measured.regions.push(region);
    }
    for item in walker.items {
        let (first, last) = (
            source.line(item.range.start),
            source.line(item.range.end - 1),
        );
        let lines = &classes[first..=last];
        let before = source.line_range(first).start..item.range.start;
        let after = item.range.end..source.line_range(last).end;
        let count = |class| lines.iter().filter(|line| **line == class).count();
        let mut regions: Vec<_> = inside
            .iter()
            .filter(|(at, _)| item.range.contains(at))
            .collect();
        regions.sort();
        measured.items.push(ModuleItem {
            name: item.name,
            text: item.text,
            function: item.function,
            safe_lines: count(SAFE),
            unsafe_lines: count(UNSAFE),
            documented: regions.iter().map(|(_, documented)| *documented).collect(),
            apart: !before.chain(after).any(|at| source.token[at]),
        });
    }
    measured.regions.sort_by_key(|region| region.line);
    Ok(measured)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(source: &str) -> Measured {
        measure(source, false, &["bridges"]).unwrap()
    }

    /// Safe and `unsafe` function-body lines.
    fn lines(source: &str) -> (usize, usize) {
        let measured = measured(source);
        (measured.safe_lines, measured.unsafe_lines)
    }

    fn regions(source: &str) -> Vec<(Kind, String)> {
        measured(source)
            .regions
            .into_iter()
            .map(|region| (region.kind, region.name))
            .collect()
    }

    fn safety(source: &str) -> Vec<Option<String>> {
        measured(source)
            .regions
            .into_iter()
            .map(|region| region.safety)
            .collect()
    }

    #[test]
    fn a_body_line_carries_a_token_between_the_braces() {
        // The signature and the braces are not body lines.
        assert_eq!(lines("fn f(a: u8) -> u8 {\n    a\n}\n"), (1, 0));
        assert_eq!(lines("fn f() {}\n"), (0, 0));
        assert_eq!(lines("fn f() { g() }\n"), (1, 0));
        // Blank lines, comments and doc comments are not code.
        let source = "fn f() {\n\n    // note\n    /* block\n       comment */\n    /// doc\n    let a = 1;\n    a;\n}\n";
        assert_eq!(lines(source), (2, 0));
        // A statement over three lines is three lines.
        assert_eq!(lines("fn f() {\n    g(\n        1,\n    );\n}\n"), (3, 0));
        // Only the lines of a string literal that hold text.
        assert_eq!(lines("fn f() {\n    g(\"a\n\n    b\");\n}\n"), (2, 0));
    }

    #[test]
    fn the_body_of_an_unsafe_fn_is_unsafe_and_one_region() {
        let source =
            "unsafe fn f(p: *mut u8) {\n    *p = 1;\n    *p = 2;\n}\nfn g() {\n    h();\n}\n";
        assert_eq!(lines(source), (1, 2));
        assert_eq!(regions(source), [(Kind::Function, "f".to_string())]);
        for qualified in [
            "pub unsafe extern \"C-unwind\" fn f() {\n    g();\n}\n",
            "#[no_mangle]\npub(crate) const unsafe fn f() {\n    g();\n}\n",
            "struct S;\nimpl S {\n    unsafe fn f(&self) {\n        g();\n    }\n}\n",
            "trait T {\n    unsafe fn f(&self) {\n        g();\n    }\n}\n",
        ] {
            assert_eq!(lines(qualified), (0, 1), "{qualified}");
            assert_eq!(regions(qualified), [(Kind::Function, "f".to_string())]);
        }
    }

    #[test]
    fn an_unsafe_block_is_unsafe_from_its_keyword_to_its_brace() {
        let source = "fn f(p: *mut u8) {\n    let a = 1;\n    unsafe {\n        *p = a;\n    }\n    g();\n}\n";
        assert_eq!(lines(source), (2, 3));
        assert_eq!(regions(source), [(Kind::Block, "f".to_string())]);
        // A line with safe and unsafe code is unsafe.
        assert_eq!(
            lines("fn f(p: *mut u8) {\n    let a = unsafe { *p } + 1;\n}\n"),
            (0, 1)
        );
        // Two blocks are two regions.
        let two = "fn f(p: *mut u8) {\n    unsafe { *p = 1 };\n    unsafe { *p = 2 };\n}\n";
        assert_eq!(regions(two).len(), 2);
    }

    #[test]
    fn nested_unsafe_is_one_region() {
        let in_function = "unsafe fn f(p: *mut u8) {\n    unsafe {\n        *p = 1;\n    }\n}\n";
        assert_eq!(regions(in_function), [(Kind::Function, "f".to_string())]);
        assert_eq!(lines(in_function), (0, 3));
        let in_block = "fn f(p: *mut u8) {\n    unsafe {\n        unsafe { *p = 1 };\n        g(|| unsafe { *p });\n    }\n}\n";
        assert_eq!(regions(in_block), [(Kind::Block, "f".to_string())]);
        assert_eq!(lines(in_block), (0, 4));
    }

    #[test]
    fn a_closure_inherits_and_a_nested_function_does_not() {
        let closure = "unsafe fn f(p: *mut u8) {\n    let g = || {\n        *p = 1;\n    };\n}\n";
        assert_eq!(lines(closure), (0, 3));
        assert_eq!(regions(closure).len(), 1);
        // The nested function is safe code of its own; its signature and
        // braces are declaration lines of no body.
        let nested =
            "unsafe fn f(p: *mut u8) {\n    fn g() -> u8 {\n        1\n    }\n    *p = g();\n}\n";
        assert_eq!(lines(nested), (1, 1));
        assert_eq!(regions(nested), [(Kind::Function, "f".to_string())]);
        let unsafe_nested =
            "fn f() {\n    unsafe fn g(p: *mut u8) {\n        *p = 1;\n    }\n    h();\n}\n";
        assert_eq!(lines(unsafe_nested), (1, 1));
        assert_eq!(regions(unsafe_nested), [(Kind::Function, "g".to_string())]);
    }

    #[test]
    fn items_nested_in_a_body_are_declarations() {
        let source = "unsafe fn f() -> u8 {\n    static TABLE: [u8; 4] = [\n        1, 2,\n        3, 4,\n    ];\n    extern \"C\" {\n        fn g(a: u8) -> u8;\n    }\n    struct S {\n        a: u8,\n    }\n    use core::ptr;\n    g(TABLE[0])\n}\n";
        assert_eq!(lines(source), (0, 1));
        assert_eq!(regions(source).len(), 1);
    }

    #[test]
    fn declarations_are_neither_lines_nor_regions() {
        for source in [
            "unsafe extern \"C\" {\n    fn f(a: u8) -> u8;\n    static mut S: u8;\n}\n",
            "extern \"C-unwind\" {\n    pub fn f(a: u8, ...) -> u8;\n}\n",
            "unsafe trait T {\n    unsafe fn f(&self);\n}\n",
            "type F = unsafe extern \"C\" fn(*mut u8) -> u8;\n",
            "pub static mut P: Option<unsafe extern \"C\" fn(*mut u8)> = None;\n",
            "static TABLE: [u8; 2] = [\n    1,\n    2,\n];\nstruct S {\n    a: u8,\n}\n",
            "#[no_mangle]\npub static mut COUNT: u32 = 0;\n",
        ] {
            assert_eq!(lines(source), (0, 0), "{source}");
            assert_eq!(regions(source), [], "{source}");
        }
    }

    #[test]
    fn an_unsafe_impl_is_a_region_and_its_methods_are_what_they_are() {
        let source = "struct S(*mut u8);\nunsafe impl Send for S {}\nunsafe impl T for S {\n    fn f(&self) {\n        g();\n    }\n}\n";
        assert_eq!(
            regions(source),
            [
                (Kind::Impl, "Send for S".to_string()),
                (Kind::Impl, "T for S".to_string())
            ]
        );
        assert_eq!(lines(source), (1, 0));
    }

    #[test]
    fn an_unsafe_block_outside_a_function_is_a_region_without_lines() {
        let source = "static P: usize = unsafe {\n    core::mem::transmute(1usize)\n};\nconst Q: u8 = unsafe { R };\n";
        assert_eq!(lines(source), (0, 0));
        assert_eq!(
            regions(source),
            [(Kind::Block, String::new()), (Kind::Block, String::new())]
        );
    }

    #[test]
    fn test_code_is_left_out() {
        for source in [
            "#[cfg(test)]\nmod tests {\n    unsafe fn f() {\n        g();\n    }\n    #[test]\n    fn t() {\n        unsafe { f() };\n    }\n}\n",
            "#[test]\nfn t() {\n    unsafe { f() };\n}\n",
            "#[cfg(feature = \"bridges\")]\npub unsafe fn bridge() {\n    g();\n}\n",
            "#[cfg(all(test, target_arch = \"x86_64\"))]\nunsafe fn f() {\n    g();\n}\n",
            "#[cfg(any(test, feature = \"bridges\"))]\nunsafe fn f() {\n    g();\n}\n",
            "#[cfg(not(not(test)))]\nunsafe fn f() {\n    g();\n}\n",
            "struct S;\nimpl S {\n    #[cfg(test)]\n    unsafe fn f() {\n        g();\n    }\n}\n",
            "#[cfg(test)]\nunsafe impl Send for S {}\n",
        ] {
            assert_eq!(lines(source), (0, 0), "{source}");
            assert_eq!(regions(source), [], "{source}");
        }
        // Code that a build without tests can contain stays in.
        for source in [
            "#[cfg(not(test))]\nunsafe fn f() {\n    g();\n}\n",
            "#[cfg(any(test, debug_assertions))]\nunsafe fn f() {\n    g();\n}\n",
            "#[cfg(feature = \"other\")]\nunsafe fn f() {\n    g();\n}\n",
            "#[cfg(all(target_arch = \"aarch64\", debug_assertions))]\nunsafe fn f() {\n    g();\n}\n",
            "#[cfg_attr(test, allow(unused))]\nunsafe fn f() {\n    g();\n}\n",
        ] {
            assert_eq!(lines(source), (0, 1), "{source}");
            assert_eq!(regions(source).len(), 1, "{source}");
        }
    }

    #[test]
    fn a_whole_test_file_reports_only_its_children() {
        let source = "unsafe fn f() {\n    g();\n}\nmod more;\ninclude!(\"x.rs\");\n";
        let measured = measure(source, true, &[]).unwrap();
        assert_eq!((measured.safe_lines, measured.unsafe_lines), (0, 0));
        assert_eq!(measured.regions, []);
        assert_eq!(measured.children.len(), 2);
    }

    #[test]
    fn unsafe_in_a_macro_call_is_found() {
        let source = "fn f(p: *mut u8) {\n    assert!(unsafe { *p } == 1);\n    g();\n    log!(\"{}\", unsafe {\n        *p\n    });\n}\n";
        assert_eq!(lines(source), (1, 4));
        assert_eq!(regions(source).len(), 2);
        // Already inside a region: no further one.
        let inside = "unsafe fn f(p: *mut u8) {\n    assert!(unsafe { *p } == 1);\n}\n";
        assert_eq!(regions(inside), [(Kind::Function, "f".to_string())]);
    }

    #[test]
    fn a_function_in_a_macro_definition_counts_where_it_is_written() {
        let source = "macro_rules! kernel {\n    ($name:ident, $w:literal) => {\n        #[no_mangle]\n        pub unsafe extern \"C-unwind\" fn $name(p: *mut u8) {\n            inner(p, $w);\n            inner(p, $w);\n        }\n    };\n}\nkernel!(a, 4);\nkernel!(b, 8);\n";
        assert_eq!(lines(source), (0, 2));
        assert_eq!(regions(source), [(Kind::Function, "$name".to_string())]);
        let safe = "macro_rules! helper {\n    ($name:ident) => {\n        fn $name(a: u8) -> u8 {\n            let b = unsafe { g(a) };\n            b\n        }\n    };\n}\n";
        assert_eq!(lines(safe), (1, 1));
        assert_eq!(regions(safe), [(Kind::Block, "$name".to_string())]);
        // Statements of a macro that defines no function are not body lines;
        // a function pointer type and a declaration are not functions.
        let other = "macro_rules! store {\n    ($p:ident) => {\n        vst1q_u8($p, x);\n        let f: unsafe extern \"C\" fn(*mut u8) = g;\n    };\n    (decl) => {\n        extern \"C\" {\n            fn h(a: u8);\n        }\n    };\n}\n";
        assert_eq!(lines(other), (0, 0));
        assert_eq!(regions(other), []);
        let in_macro = "macro_rules! m {\n    ($t:ty) => {\n        unsafe impl Send for $t {}\n        const A: u8 = unsafe { B };\n    };\n}\n";
        assert_eq!(
            regions(in_macro),
            [
                (Kind::Impl, "impl".to_string()),
                (Kind::Block, String::new())
            ]
        );
    }

    #[test]
    fn a_block_given_to_a_macro_outside_a_function_is_a_body() {
        // The macro wraps the caller's block in an unsafe function: nothing
        // counts at the definition, each call's block does.
        let source = "macro_rules! kernel {\n    ($name:ident, |$p:ident| $body:block) => {\n        #[no_mangle]\n        pub unsafe extern \"C\" fn $name($p: *mut u8) $body\n    };\n}\nkernel!(a, |p| {\n    *p = 1;\n    *p = 2;\n});\n// SAFETY: one byte.\nkernel!(b, |p| { *p = 1 });\n";
        assert_eq!(lines(source), (0, 3));
        assert_eq!(
            regions(source),
            [
                (Kind::MacroBlock, "kernel!".to_string()),
                (Kind::MacroBlock, "kernel!".to_string())
            ]
        );
        assert_eq!(safety(source), [None, Some("one byte.".to_string())]);
        // A safe function around the block gives safe lines; an `unsafe`
        // block in the caller's block is then a region of its own.
        let safe = "macro_rules! helper {\n    ($name:ident, $body:block) => {\n        fn $name() -> u8 $body\n        fn other() {\n            g();\n        }\n    };\n}\nhelper!(a, {\n    let b = 1;\n    unsafe { g(b) }\n});\n";
        assert_eq!(lines(safe), (2, 1));
        assert_eq!(regions(safe), [(Kind::Block, "helper!".to_string())]);
    }

    #[test]
    fn braces_that_are_a_macros_own_syntax_are_no_body() {
        // The functions count at the definition, the calls add nothing.
        let source = "macro_rules! stack {\n    ($name:ident { V($h:literal, $f:ident) }) => {\n        unsafe fn $name(p: *mut u8) {\n            $f(p);\n            $f(p.add($h));\n        }\n    };\n}\nstack!(a { V(8, b) });\nstack!(c { V(16, a) });\n";
        assert_eq!(lines(source), (0, 2));
        assert_eq!(regions(source), [(Kind::Function, "$name".to_string())]);
        // An `unsafe` block in such a call is an unsafe block.
        let block = "macro_rules! table {\n    ($e:expr) => {\n        static T: u8 = $e;\n    };\n}\ntable!(unsafe { G });\n";
        assert_eq!(regions(block), [(Kind::Block, String::new())]);
        // Without a definition in the file nothing is known about a block.
        let error = measure("elsewhere!(a, { *p = 1 });\n", false, &[]).unwrap_err();
        assert!(
            error.contains("line 1: `elsewhere!` gets a `{ .. }`"),
            "{error}"
        );
        // Arguments without braces, and calls inside a function, need none.
        assert_eq!(
            lines("elsewhere!(a, 4, 8);\nfn f() {\n    elsewhere!({ 1 });\n}\n"),
            (1, 0)
        );
    }

    #[test]
    fn a_safety_comment_inside_or_directly_above_counts() {
        // Inside the body of an unsafe fn.
        let inside =
            "unsafe fn f(p: *mut u8) {\n    // SAFETY: the caller owns `p`.\n    *p = 1;\n}\n";
        assert_eq!(safety(inside), [Some("the caller owns `p`.".to_string())]);
        // Above the function, also above its attributes and as a doc comment.
        for above in [
            "// SAFETY: a\nunsafe fn f() {\n    g();\n}\n",
            "// SAFETY: a\n#[inline]\nunsafe fn f() {\n    g();\n}\n",
            "/// Does it.\n///\n/// SAFETY: a\npub unsafe fn f() {\n    g();\n}\n",
            "/* SAFETY: a */\nunsafe fn f() {\n    g();\n}\n",
        ] {
            assert_eq!(safety(above), [Some("a".to_string())], "{above}");
        }
        // Above the block, and above the statement or item it is in.
        for block in [
            "fn f(p: *mut u8) {\n    // SAFETY: a\n    unsafe { *p = 1 };\n}\n",
            "fn f(p: *mut u8) {\n    // SAFETY: a\n    let b = g(\n        1,\n        unsafe { *p },\n    );\n}\n",
            "fn f(p: *mut u8) {\n    let b =\n        // SAFETY: a\n        unsafe { *p };\n}\n",
            "fn f(p: *mut u8) {\n    unsafe {\n        // SAFETY: a\n        *p = 1;\n    }\n}\n",
            "// SAFETY: a\nstatic P: u8 = unsafe { Q };\n",
            "// SAFETY: a\nunsafe impl Send for S {}\n",
        ] {
            assert_eq!(safety(block), [Some("a".to_string())], "{block}");
        }
    }

    #[test]
    fn a_safety_comment_keeps_its_following_lines() {
        let source = "fn f(p: *mut u8) {\n    // Why this is here.\n    // SAFETY: the pointer is valid\n    // for one byte.\n    unsafe { *p = 1 };\n}\n";
        assert_eq!(
            safety(source),
            [Some("the pointer is valid for one byte.".to_string())]
        );
        let block = "fn f(p: *mut u8) {\n    /* SAFETY: valid\n     * for one byte. */\n    unsafe { *p = 1 };\n}\n";
        assert_eq!(safety(block), [Some("valid for one byte.".to_string())]);
    }

    #[test]
    fn other_comments_are_no_safety_comment() {
        for source in [
            // Not directly above: a blank line or code in between.
            "fn f(p: *mut u8) {\n    // SAFETY: a\n\n    unsafe { *p = 1 };\n}\n",
            "fn f(p: *mut u8) {\n    // SAFETY: a\n    g();\n    unsafe { *p = 1 };\n}\n",
            // After the region.
            "fn f(p: *mut u8) {\n    unsafe { *p = 1 };\n    // SAFETY: a\n}\n",
            // Another spelling, a string, the documentation heading.
            "fn f(p: *mut u8) {\n    // Safety: a\n    unsafe { *p = 1 };\n}\n",
            "fn f(p: *mut u8) {\n    let s = \"// SAFETY: a\";\n    unsafe { *p = 1 };\n}\n",
            "/// # Safety\n/// The caller owns `p`.\nunsafe fn f(p: *mut u8) {\n    *p = 1;\n}\n",
            // The comment of a neighbor.
            "fn f(p: *mut u8) {\n    // SAFETY: a\n    unsafe { *p = 1 };\n    unsafe { *p = 2 };\n}\n",
        ] {
            assert_eq!(safety(source).last(), Some(&None), "{source}");
        }
    }

    #[test]
    fn foreign_names_are_noticed() {
        let source = "extern \"C\" {\n    fn getenv(name: *const u8) -> *mut u8;\n    static mut environ: *mut u8;\n}\nunsafe fn a() {\n    getenv(core::ptr::null());\n}\nunsafe fn b() -> *mut u8 {\n    environ\n}\nunsafe fn c() {\n    libc::abort();\n}\nunsafe fn d(p: *mut u8) {\n    *p = 1;\n}\n";
        let foreign: Vec<bool> = measured(source).regions.iter().map(|r| r.foreign).collect();
        assert_eq!(foreign, [true, true, true, false]);
    }

    #[test]
    fn children_are_reported_with_their_place() {
        let source = "mod a;\n#[path = \"dir/b.rs\"]\npub mod b;\nmod inline {\n    mod c;\n}\n#[path = \"dir/e\"]\nmod inline_path {\n    mod d;\n}\n#[cfg(test)]\nmod t;\n#[cfg(feature = \"bridges\")]\nmod bridge {\n    include!(\"x.rs\");\n}\ninclude!(\"y.rs\");\n";
        let module = |name: &str, path: Option<&str>, parents: &[&str], test_only| Child::Module {
            name: name.to_string(),
            path: path.map(str::to_string),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            beside_file: parents.iter().any(|p| p.contains('/')),
            test_only,
        };
        assert_eq!(
            measured(source).children,
            [
                module("a", None, &[], false),
                module("b", Some("dir/b.rs"), &[], false),
                module("c", None, &["inline"], false),
                module("d", None, &["dir/e"], false),
                module("t", None, &[], true),
                Child::Include {
                    path: "x.rs".to_string(),
                    test_only: true
                },
                Child::Include {
                    path: "y.rs".to_string(),
                    test_only: false
                },
            ]
        );
        assert!(measure("#[cfg_attr(unix, path = \"a.rs\")]\nmod a;\n", false, &[]).is_err());
        assert!(measure("include!(concat!(\"a\", \".rs\"));\n", false, &[]).is_err());
    }

    #[test]
    fn forbid_is_read_from_the_file_attributes() {
        assert!(measured("#![forbid(unsafe_code)]\nfn f() {}\n").forbids_unsafe);
        assert!(
            measured("//! Doc.\n#![cfg_attr(not(test), forbid(unsafe_code))]\n").forbids_unsafe
        );
        assert!(!measured("#![deny(unsafe_code)]\n").forbids_unsafe);
        assert!(!measured("#![cfg_attr(feature = \"x\", forbid(unsafe_code))]\n").forbids_unsafe);
        assert!(!measured("#[forbid(unsafe_code)]\nmod a {}\n").forbids_unsafe);
    }

    #[test]
    fn items_are_compared_by_their_tokens() {
        let items = |source: &str| measured(source).items;
        let one = items("unsafe fn f(a: *mut u8) {\n    let fresh3 = a;\n    *fresh3 = 1;\n}\n");
        let two = items(
            "/// Text.\n#[inline]\npub(crate) unsafe fn f(\n    a: *mut u8,\n) {\n    // More text.\n    let fresh7 = a;\n\n    *fresh7 = 1;\n}\n",
        );
        assert_eq!(one, two);
        assert_eq!((one[0].name.as_str(), one[0].function), ("f", true));
        assert_eq!((one[0].safe_lines, one[0].unsafe_lines), (0, 2));
        assert_eq!((&one[0].documented[..], one[0].apart), (&[false][..], true));
        for other in [
            // Two temporaries are not one, and a token is not another.
            "unsafe fn f(a: *mut u8) {\n    let fresh3 = a;\n    *fresh4 = 1;\n}\n",
            "unsafe fn f(a: *mut u8) {\n    let fresh3 = a;\n    *fresh3 = 2;\n}\n",
            "fn f(a: *mut u8) {\n    let fresh3 = a;\n    *fresh3 = 1;\n}\n",
            "#[target_feature(enable = \"avx2\")]\nunsafe fn f(a: *mut u8) {\n    let fresh3 = a;\n    *fresh3 = 1;\n}\n",
        ] {
            assert_ne!(one[0].text, items(other)[0].text, "{other}");
        }
        // Only the parameters may differ in a last comma, and only a name that
        // a `let` of the item binds is a temporary.
        let text = |body: &str| {
            items(&format!("fn f(a: u8) {{\n    {body}\n}}\n"))[0]
                .text
                .clone()
        };
        for (one, other) in [
            ("g((a,));", "g((a));"),
            ("g(stringify!(a,));", "g(stringify!(a));"),
            ("fresh1();", "fresh2();"),
            ("let fresh1 = fresh1();", "let fresh2 = fresh2();"),
            (
                "{ let fresh1 = a; } fresh1();",
                "{ let fresh2 = a; } fresh2();",
            ),
            ("let fresh1 = a; a.fresh1;", "let fresh2 = a; a.fresh2;"),
            (
                "let fresh1 = a; crate::fresh1(a);",
                "let fresh2 = a; crate::fresh2(a);",
            ),
            (
                "let fresh1 = a; S { fresh1 };",
                "let fresh2 = a; S { fresh2 };",
            ),
            ("let fresh1 = a; fresh1!(a);", "let fresh2 = a; fresh2!(a);"),
            (
                "let fresh1 = a; g(stringify!(fresh1));",
                "let fresh2 = a; g(stringify!(fresh2));",
            ),
        ] {
            assert_ne!(text(one), text(other), "{one}");
        }
        assert_eq!(
            text("let fresh4 = a; { let fresh1 = a; g(fresh1, fresh4); } g(fresh4);"),
            text("let fresh8 = a; { let fresh9 = a; g(fresh9, fresh8); } g(fresh8);")
        );
        assert!(
            items("fn f() {} fn g() {\n    a();\n}\n")
                .iter()
                .all(|item| !item.apart)
        );
        assert_eq!(
            items("static T: [u8; 2] = [1, 2];\n")[0].text,
            items("pub(crate) static T: [u8; 2] = [\n    1, 2,\n];\n")[0].text
        );
        // Statics count, and what is not in a module by itself does not.
        let found = items(
            "static T: [u8; 1] = [1];\nconst C: u8 = 1;\nmod inner {\n    fn g() {\n        fn nested() {}\n        static N: u8 = 1;\n    }\n}\nimpl S {\n    fn method() {}\n}\n#[test]\nfn t() {}\n",
        );
        let names: Vec<_> = found
            .iter()
            .map(|item| (item.name.as_str(), item.function))
            .collect();
        assert_eq!(names, [("T", false), ("g", true)]);
    }

    #[test]
    fn text_that_does_not_parse_is_an_error() {
        assert!(measure("fn f( {", false, &[]).is_err());
        assert!(measure("fn f() { let }", false, &[]).is_err());
        assert!(measure("#!/usr/bin/env run\nfn f() {}\n", false, &[]).is_err());
    }
}
