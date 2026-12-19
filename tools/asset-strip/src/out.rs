//! Output text that drops indentation, runs of spaces, trailing spaces and empty lines of
//! code, while text inside strings goes out exactly as it came.

#[derive(Default)]
pub struct Out {
    text: String,
    /// Code written on the current line so far (not counting spaces).
    content: bool,
    /// A space between two pieces of code is owed.
    space: bool,
}

impl Out {
    pub fn push(&mut self, c: char) {
        if self.space && self.content {
            self.text.push(' ');
        }
        self.space = false;
        self.text.push(c);
        self.content = true;
    }

    /// A character inside a string or comment-free literal: never changed.
    pub fn raw(&mut self, c: char) {
        self.push(c);
        if c == '\n' {
            // A line break inside a template literal: the next line is part of it.
            self.content = true;
        }
    }

    pub fn space(&mut self) {
        self.space = true;
    }

    pub fn newline(&mut self) {
        self.space = false;
        if self.content {
            self.text.push('\n');
        }
        self.content = false;
    }

    pub fn finish(mut self) -> String {
        if self.content {
            self.text.push('\n');
        }
        self.text
    }
}
