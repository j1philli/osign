//! JSON Canvas `text` and osign notes contain Markdown source. Design text
//! layers contain literal text: writers escape those layers for Markdown
//! viewers and readers unescape them. Notes preserve source bytes unchanged.
//! `unescape(escape(s)) == s` for every string.

/// Escaped anywhere they appear: Markdown/Obsidian syntax characters
/// (emphasis, code, links, wikilinks, tags, highlights, math, comments, HTML,
/// entities, footnotes, tables, strikethrough) and the escape character itself.
const ALWAYS: &[char] = &[
    '\\', '`', '*', '_', '[', ']', '<', '>', '#', '|', '~', '=', '$', '%', '&', '^', '{', '}',
];

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + s.len() / 8);
    for line in s.split_inclusive('\n') {
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        let (lead, rest) = line.split_at(indent);
        out.push_str(lead);
        // Block syntax that only matters at line start: list bullets and ordered lists.
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        for (i, c) in rest.chars().enumerate() {
            let line_start_marker = (i == 0 && matches!(c, '-' | '+'))
                || (digits > 0 && i == digits && matches!(c, '.' | ')'));
            if ALWAYS.contains(&c) || line_start_marker {
                out.push('\\');
            }
            out.push(c);
        }
    }
    out
}

pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&next) = chars.peek()
            && next.is_ascii_punctuation()
        {
            out.push(next);
            chars.next();
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples() {
        assert_eq!(escape("a*b* #tag [[link]]"), r"a\*b\* \#tag \[\[link\]\]");
        assert_eq!(
            escape("- item\n1. first\n  + nested"),
            "\\- item\n1\\. first\n  \\+ nested"
        );
        assert_eq!(escape("Hello, world. 3-2=1"), r"Hello, world. 3-2\=1");
        assert_eq!(escape(r"C:\path"), r"C:\\path");
        // Text typed in Obsidian without escapes reads back unchanged.
        assert_eq!(unescape("**bold** and \\n"), "**bold** and \\n");
    }

    proptest::proptest! {
        #[test]
        fn round_trip(s in "(?s).{0,80}") {
            proptest::prop_assert_eq!(unescape(&escape(&s)), s);
        }
        #[test]
        fn round_trip_markdown_heavy(s in r"[\\*_#\[\]\-+.)0-9 \n`<>|~=$%&^{}a!]{0,60}") {
            proptest::prop_assert_eq!(unescape(&escape(&s)), s);
        }
    }
}
