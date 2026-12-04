//! The comments of a Rust source text.
//!
//! The parser drops ordinary comments, and `SAFETY:` comments are ordinary
//! comments, so this scanner finds them. It knows only what it needs to tell
//! a comment from the inside of a literal: line and block comments (nested),
//! string, byte-string and C-string literals with escapes, raw strings, and
//! character literals as opposed to lifetimes. `measure` checks its result
//! against the real tokenizer on every file.
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    /// Byte range in the source text, delimiters included.
    pub range: Range<usize>,
    /// A doc comment (`///`, `//!`, `/** */`, `/*! */`): the tokenizer turns
    /// it into a `#[doc]` attribute, an ordinary comment into nothing.
    pub doc: bool,
    /// A `//` comment; otherwise a `/* */` comment.
    pub line: bool,
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

/// The end of the block comment that opens at `at` (nested comments count).
fn block_end(bytes: &[u8], at: usize) -> Result<usize, String> {
    let mut depth = 0usize;
    let mut i = at;
    while i + 1 < bytes.len() {
        if bytes[i] == b'/' && bytes[i + 1] == b'*' {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return Ok(i);
            }
        } else {
            i += 1;
        }
    }
    Err(format!("unterminated block comment at byte {at}"))
}

/// The end of the quoted literal whose opening quote is at `at`: the byte
/// after the closing quote. A backslash escapes the next byte.
fn quoted_end(bytes: &[u8], at: usize, quote: u8) -> Result<usize, String> {
    let mut i = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            byte if byte == quote => return Ok(i + 1),
            _ => i += 1,
        }
    }
    Err(format!("unterminated literal at byte {at}"))
}

/// The end of the raw string whose opening quote is at `at`, closed by a
/// quote and `hashes` hash signs.
fn raw_end(bytes: &[u8], at: usize, hashes: usize) -> Result<usize, String> {
    let mut i = at + 1;
    while i < bytes.len() {
        if bytes[i] == b'"'
            && bytes.len() - (i + 1) >= hashes
            && bytes[i + 1..i + 1 + hashes].iter().all(|b| *b == b'#')
        {
            return Ok(i + 1 + hashes);
        }
        i += 1;
    }
    Err(format!("unterminated raw string at byte {at}"))
}

/// Every comment of `text`, in source order.
pub fn comments(text: &str) -> Result<Vec<Comment>, String> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        let next = bytes.get(i + 1).copied();
        if byte == b'/' && next == Some(b'/') {
            let end = bytes[i..]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(bytes.len(), |n| i + n);
            let body = &bytes[i + 2..end];
            let doc = body.first() == Some(&b'!')
                || (body.first() == Some(&b'/') && body.get(1) != Some(&b'/'));
            found.push(Comment {
                range: i..end,
                doc,
                line: true,
            });
            i = end;
        } else if byte == b'/' && next == Some(b'*') {
            let end = block_end(bytes, i)?;
            let body = &bytes[i + 2..end - 2];
            // `/**/` and `/***` are ordinary comments.
            let doc = body.first() == Some(&b'!')
                || (body.first() == Some(&b'*') && body.get(1) != Some(&b'*'));
            found.push(Comment {
                range: i..end,
                doc,
                line: false,
            });
            i = end;
        } else if byte == b'"' {
            i = quoted_end(bytes, i, b'"')?;
        } else if byte == b'\'' {
            // A character literal is a quote, one character or one escape,
            // and a quote. Anything else after a quote is a lifetime or label.
            if next == Some(b'\\') {
                i = quoted_end(bytes, i, b'\'')?;
            } else {
                let width = text[i + 1..].chars().next().map_or(0, char::len_utf8);
                if width > 0 && bytes.get(i + 1 + width) == Some(&b'\'') {
                    i += width + 2;
                } else {
                    i += 1;
                }
            }
        } else if is_ident(byte) {
            let start = i;
            while i < bytes.len() && is_ident(bytes[i]) {
                i += 1;
            }
            let word = &bytes[start..i];
            let raw = matches!(word, b"r" | b"br" | b"cr");
            let plain = matches!(word, b"b" | b"c");
            if raw {
                let hashes = bytes[i..].iter().take_while(|b| **b == b'#').count();
                // `r#name` is a raw identifier, not a string.
                if bytes.get(i + hashes) == Some(&b'"') {
                    i = raw_end(bytes, i + hashes, hashes)?;
                }
            } else if plain && bytes.get(i) == Some(&b'"') {
                i = quoted_end(bytes, i, b'"')?;
            } else if word == b"b" && bytes.get(i) == Some(&b'\'') {
                i = quoted_end(bytes, i, b'\'')?;
            }
        } else {
            i += 1;
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(source: &str) -> Vec<(&str, bool)> {
        comments(source)
            .unwrap()
            .into_iter()
            .map(|c| (&source[c.range], c.doc))
            .collect()
    }

    #[test]
    fn line_and_block_comments_are_found_with_their_kind() {
        let source = "// a\n/// doc\n//! inner\n//// four\nfn f() {} /* b */ /** d */ /*! i */ /**/ /*** s */";
        assert_eq!(
            texts(source),
            [
                ("// a", false),
                ("/// doc", true),
                ("//! inner", true),
                ("//// four", false),
                ("/* b */", false),
                ("/** d */", true),
                ("/*! i */", true),
                ("/**/", false),
                ("/*** s */", false),
            ]
        );
    }

    #[test]
    fn block_comments_nest() {
        assert_eq!(
            texts("a /* x /* y */ z */ b // c"),
            [("/* x /* y */ z */", false), ("// c", false)]
        );
        assert!(comments("/* open /* closed */").is_err());
    }

    #[test]
    fn literals_hide_comment_markers() {
        for source in [
            r#"let a = "// not a comment";"#,
            r#"let a = "quote \" // still inside";"#,
            r#"let a = "/* not a comment */";"#,
            r###"let a = r#"raw " // inside"#;"###,
            r####"let a = br##"raw "# // inside"##;"####,
            r#"let a = b"// bytes"; let c = c"// c string";"#,
            r#"let a = '"'; let b = "// inside";"#,
            r#"let a = '\''; let b = '/'; let c = '"';"#,
            r#"let a = b'"'; let b = b'\''; let c = "// x";"#,
        ] {
            assert_eq!(texts(source), [], "{source}");
        }
    }

    #[test]
    fn lifetimes_and_raw_identifiers_are_not_literals() {
        assert_eq!(
            texts("fn f<'a>(x: &'a str) -> &'a str { x } // c"),
            [("// c", false)]
        );
        assert_eq!(
            texts("'outer: loop { break 'outer; } // c"),
            [("// c", false)]
        );
        assert_eq!(texts("let r#type = 1; // c"), [("// c", false)]);
        assert_eq!(texts("let r = 1; let br = r; // c"), [("// c", false)]);
        // A multi-byte character literal.
        assert_eq!(texts("let a = 'é'; // c"), [("// c", false)]);
    }

    #[test]
    fn a_comment_after_a_literal_is_found() {
        assert_eq!(
            texts("let a = \"x\"; // SAFETY: y\nlet b = r\"z\"; /* w */"),
            [("// SAFETY: y", false), ("/* w */", false)]
        );
    }
}
