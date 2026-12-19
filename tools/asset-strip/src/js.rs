//! JavaScript without comments, indentation and empty lines. Line breaks stay where they
//! were, so automatic semicolons work exactly as before, and nothing inside strings,
//! template literals or regular expressions is touched.

use crate::out::Out;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Code,
    Str(char),
    Template,
    Regex { class: bool },
    LineComment,
    BlockComment { newline: bool },
}

/// Words after which `/` starts a regular expression, not a division.
const REGEX_AFTER: &[&str] = &[
    "return",
    "typeof",
    "case",
    "do",
    "else",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "yield",
    "await",
    "instanceof",
];

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

pub fn strip(src: &str) -> Result<String, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Out::default();
    let mut mode = Mode::Code;
    // Open `${` of template literals: how many `{` are open inside each one.
    let mut braces: Vec<usize> = Vec::new();
    // The last code character and the word it ends, to tell a regex from a division.
    let mut prev: Option<char> = None;
    let mut word = String::new();
    let mut line = 1;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '\n' {
            line += 1;
        }
        match mode {
            Mode::Code => {
                if c == '\n' {
                    out.newline();
                } else if c == ' ' || c == '\t' || c == '\r' {
                    out.space();
                } else if c == '/' && next == Some('/') {
                    mode = Mode::LineComment;
                } else if c == '/' && next == Some('*') {
                    mode = Mode::BlockComment { newline: false };
                    i += 1;
                } else {
                    if c == '/' && regex_allowed(prev, &word) {
                        mode = Mode::Regex { class: false };
                    } else if c == '"' || c == '\'' {
                        mode = Mode::Str(c);
                    } else if c == '`' {
                        mode = Mode::Template;
                    } else if c == '{' {
                        if let Some(top) = braces.last_mut() {
                            *top += 1;
                        }
                    } else if c == '}' {
                        match braces.last_mut() {
                            Some(0) => {
                                braces.pop();
                                mode = Mode::Template;
                            }
                            Some(top) => *top -= 1,
                            None => {}
                        }
                    }
                    out.push(c);
                    if word_char(c) {
                        if !prev.is_some_and(word_char) {
                            word.clear();
                        }
                        word.push(c);
                    } else {
                        word.clear();
                    }
                    prev = Some(c);
                }
            }
            Mode::Str(q) => {
                out.raw(c);
                if c == '\\' {
                    if let Some(n) = next {
                        out.raw(n);
                        i += 1;
                    }
                } else if c == q {
                    mode = Mode::Code;
                } else if c == '\n' {
                    return Err(format!("line {line}: string not closed"));
                }
            }
            Mode::Template => {
                out.raw(c);
                if c == '\\' {
                    if let Some(n) = next {
                        out.raw(n);
                        i += 1;
                    }
                } else if c == '`' {
                    mode = Mode::Code;
                    prev = Some('`');
                    word.clear();
                } else if c == '$' && next == Some('{') {
                    out.raw('{');
                    i += 1;
                    braces.push(0);
                    mode = Mode::Code;
                    prev = Some('{');
                    word.clear();
                }
            }
            Mode::Regex { class } => {
                out.raw(c);
                if c == '\\' {
                    if let Some(n) = next {
                        out.raw(n);
                        i += 1;
                    }
                } else if c == '\n' {
                    return Err(format!("line {line}: regular expression not closed"));
                } else if c == '[' {
                    mode = Mode::Regex { class: true };
                } else if c == ']' {
                    mode = Mode::Regex { class: false };
                } else if c == '/' && !class {
                    mode = Mode::Code;
                    prev = Some('/');
                    word.clear();
                }
            }
            Mode::LineComment => {
                if c == '\n' {
                    mode = Mode::Code;
                    out.newline();
                }
            }
            Mode::BlockComment { newline } => {
                if c == '*' && next == Some('/') {
                    i += 1;
                    mode = Mode::Code;
                    // A comment with a line break in it ends a line for automatic semicolons.
                    if newline {
                        out.newline();
                    } else {
                        out.space();
                    }
                } else if c == '\n' {
                    mode = Mode::BlockComment { newline: true };
                }
            }
        }
        i += 1;
    }
    match mode {
        Mode::Code | Mode::LineComment => Ok(out.finish()),
        _ => Err("file ends inside a string, comment or regular expression".into()),
    }
}

fn regex_allowed(prev: Option<char>, word: &str) -> bool {
    match prev {
        None => true,
        Some(c) if word_char(c) => REGEX_AFTER.contains(&word),
        Some(c) => "(,=:[!&|?{};+-*%<>~^".contains(c),
    }
}

#[cfg(test)]
mod tests {
    use super::strip;

    fn s(src: &str) -> String {
        strip(src).unwrap()
    }

    #[test]
    fn comments_and_indentation_go() {
        let src = "// head\nimport { a } from \"./a.js\";\n\n  /* block */\n  const b = 1; // why\n    return b;\n";
        assert_eq!(
            s(src),
            "import { a } from \"./a.js\";\nconst b = 1;\nreturn b;\n"
        );
    }

    #[test]
    fn strings_keep_slashes() {
        assert_eq!(
            s("const u = \"https://x\"; // c\n"),
            "const u = \"https://x\";\n"
        );
        assert_eq!(s("const u = 'a/*b*/c';\n"), "const u = 'a/*b*/c';\n");
        assert_eq!(
            s("const q = \"say \\\"// no\\\"\";\n"),
            "const q = \"say \\\"// no\\\"\";\n"
        );
    }

    #[test]
    fn template_literals_stay_whole() {
        let src = "const t = `a\n    // kept\n  ${x + `in ${y}`} b`;\n";
        assert_eq!(s(src), src);
        assert_eq!(s("f(`${ {a: 1}.a }`); // c\n"), "f(`${ {a: 1}.a }`);\n");
    }

    #[test]
    fn regex_or_division() {
        assert_eq!(
            s("const r = /[/\"']\\//g; // c\n"),
            "const r = /[/\"']\\//g;\n"
        );
        assert_eq!(s("const h = w / 2 / 3; // c\n"), "const h = w / 2 / 3;\n");
        assert_eq!(s("return /`/.test(x);\n"), "return /`/.test(x);\n");
        assert_eq!(s("x = (a) / b; // c\n"), "x = (a) / b;\n");
    }

    #[test]
    fn block_comment_with_a_line_break_keeps_the_break() {
        assert_eq!(s("a = 1 /*\n*/ b = 2\n"), "a = 1\nb = 2\n");
        assert_eq!(s("f(a, /* x */ b)\n"), "f(a, b)\n");
    }

    #[test]
    fn broken_input_is_an_error() {
        assert!(strip("const a = \"x\n").is_err());
        assert!(strip("/* open").is_err());
    }
}
