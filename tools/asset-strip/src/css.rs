//! CSS without comments, indentation and empty lines; strings stay as they are.

use crate::out::Out;

pub fn strip(src: &str) -> Result<String, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Out::default();
    let mut quote: Option<char> = None;
    let mut comment = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if comment {
            if c == '*' && next == Some('/') {
                comment = false;
                i += 1;
                out.space();
            }
        } else if let Some(q) = quote {
            out.raw(c);
            if c == '\\' {
                if let Some(n) = next {
                    out.raw(n);
                    i += 1;
                }
            } else if c == q {
                quote = None;
            }
        } else if c == '/' && next == Some('*') {
            comment = true;
            i += 1;
        } else if c == '\n' {
            out.newline();
        } else if c.is_whitespace() {
            out.space();
        } else {
            if c == '"' || c == '\'' {
                quote = Some(c);
            }
            out.push(c);
        }
        i += 1;
    }
    if comment || quote.is_some() {
        return Err("file ends inside a comment or string".into());
    }
    Ok(out.finish())
}

#[cfg(test)]
mod tests {
    use super::strip;

    #[test]
    fn comments_and_indentation_go() {
        let src = "/* Head. */\n.a {\n  color: red; /* why */\n\n  content: \"/* kept */\";\n}\n";
        assert_eq!(
            strip(src).unwrap(),
            ".a {\ncolor: red;\ncontent: \"/* kept */\";\n}\n"
        );
    }

    #[test]
    fn open_comment_is_an_error() {
        assert!(strip(".a { /* open").is_err());
    }
}
