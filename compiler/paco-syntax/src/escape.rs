//! The escapes of string and `char` literals, shared by the lexer, which
//! reports the wrong ones, the parser and the formatter.

/// The escape at the start of `text`, which begins with a `\`: its character,
/// or the message of its error, and its length in bytes. `quote` delimits the
/// literal and is the only quote it can escape.
pub(crate) fn read_escape(text: &str, quote: char) -> (Result<char, String>, usize) {
    let Some(kind) = text[1..].chars().next() else {
        return (Err("a `\\` at the end of a literal escapes nothing".to_string()), 1);
    };
    let len = 1 + kind.len_utf8();
    let value = match kind {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        '0' => '\0',
        '\\' => '\\',
        'u' => {
            let (value, code_len) = read_code_point(&text[len..]);
            return (value, len + code_len);
        }
        _ if kind == quote => quote,
        _ if kind.is_control() => return (Err(format!("unknown escape `\\` before `{}`", kind.escape_debug())), len),
        _ => return (Err(format!("unknown escape `\\{kind}`")), len),
    };
    (Ok(value), len)
}

/// The `{e9}` of a `\u{e9}`, with the same result as `read_escape`.
fn read_code_point(text: &str) -> (Result<char, String>, usize) {
    let digits_end = text.find(|ch: char| !ch.is_alphanumeric() && ch != '{' && ch != '_').unwrap_or(text.len());
    let Some(digits) = text.strip_prefix('{').filter(|_| text[digits_end..].starts_with('}')) else {
        let len = if text.starts_with('{') { digits_end } else { 0 };
        return (Err("`\\u` takes a code point in braces, as in `\\u{e9}`".to_string()), len);
    };
    let digits = &digits[..digits_end - 1];
    let value = if (1..=6).contains(&digits.len()) && digits.chars().all(|ch| ch.is_ascii_hexdigit()) {
        u32::from_str_radix(digits, 16)
            .ok()
            .and_then(char::from_u32)
            .ok_or_else(|| format!("`{digits}` is not a Unicode scalar value"))
    } else {
        Err("`\\u{...}` takes one to six hexadecimal digits".to_string())
    };
    (value, digits_end + 1)
}

/// The characters of `literal`, which includes its quotes. A wrong escape,
/// already reported, is left out.
pub(crate) fn literal_chars(literal: &str, quote: char) -> impl Iterator<Item = char> {
    let mut rest = literal.strip_prefix(quote).and_then(|text| text.strip_suffix(quote)).unwrap_or_default();
    std::iter::from_fn(move || {
        loop {
            let first = rest.chars().next()?;
            let (value, len) = if first == '\\' { read_escape(rest, quote) } else { (Ok(first), first.len_utf8()) };
            rest = &rest[len..];
            if let Ok(value) = value {
                return Some(value);
            }
        }
    })
}
