//! 从 SQL 提取用于跨度命名的操作和表。
//! 基于 Laravel Rust fd92a5b7，许可证见 ../../workflow/LICENSE-UPSTREAM.md。

pub(super) fn statement_target(query: &str) -> Option<(String, Option<String>)> {
    let mut scanner = SqlScanner::new(query);
    let mut token = scanner.next();
    while matches!(token, SqlToken::LParen) {
        token = scanner.next();
    }
    let SqlToken::Word(word) = token else {
        return None;
    };
    let op = operation(word)?;
    if op == "WITH" {
        return Some(parse_cte(&mut scanner).unwrap_or((op, None)));
    }

    let collection = parse_table_for_op(&op, &mut scanner);
    Some((op, collection))
}

fn parse_cte(scanner: &mut SqlScanner<'_>) -> Option<(String, Option<String>)> {
    let mut token = scanner.next();
    if token.is_keyword("RECURSIVE") {
        token = scanner.next();
    }
    loop {
        if !matches!(token, SqlToken::Word(_) | SqlToken::Ident(_)) {
            return None;
        }
        token = scanner.next();
        if matches!(token, SqlToken::LParen) {
            if !scanner.skip_balanced_parens() {
                return None;
            }
            token = scanner.next();
        }
        if !token.is_keyword("AS") {
            return None;
        }
        token = scanner.next();
        if token.is_keyword("NOT") {
            token = scanner.next();
        }
        if token.is_keyword("MATERIALIZED") {
            token = scanner.next();
        }
        if !matches!(token, SqlToken::LParen) || !scanner.skip_balanced_parens() {
            return None;
        }
        token = scanner.next();
        if matches!(token, SqlToken::Comma) {
            token = scanner.next();
            continue;
        }
        break;
    }
    let SqlToken::Word(word) = token else {
        return None;
    };
    let op = operation(word)?;
    let collection = parse_table_for_op(&op, scanner);
    Some((op, collection))
}

fn parse_table_for_op(op: &str, scanner: &mut SqlScanner<'_>) -> Option<String> {
    match op {
        "SELECT" | "DELETE" => scanner.find_table_after_from(),
        "INSERT" | "REPLACE" => {
            let token = scanner.next();
            let mut token = scanner.skip_keywords(
                token,
                &["IGNORE", "LOW_PRIORITY", "DELAYED", "HIGH_PRIORITY"],
            );
            if token.is_keyword("INTO") {
                token = scanner.next();
            }
            scanner.read_table(token)
        }
        "UPDATE" => {
            let token = scanner.next();
            let token = scanner.skip_keywords(token, &["LOW_PRIORITY", "IGNORE", "ONLY"]);
            scanner.read_table(token)
        }
        "MERGE" => {
            let token = scanner.next();
            let token = scanner.skip_keywords(token, &["INTO", "ONLY"]);
            scanner.read_table(token)
        }
        "TRUNCATE" => {
            let token = scanner.next();
            let token = scanner.skip_keywords(token, &["TABLE", "ONLY"]);
            scanner.read_table(token)
        }
        "CREATE" | "ALTER" | "DROP" => {
            let token = scanner.next();
            let token =
                scanner.skip_keywords(token, &["TEMP", "TEMPORARY", "UNLOGGED", "GLOBAL", "LOCAL"]);
            if !token.is_keyword("TABLE") {
                return None;
            }
            let mut token = scanner.next();
            if token.is_keyword("IF") {
                token = scanner.next();
                if token.is_keyword("NOT") {
                    token = scanner.next();
                }
                if !token.is_keyword("EXISTS") {
                    return None;
                }
                token = scanner.next();
            }
            let token = scanner.skip_keywords(token, &["ONLY"]);
            scanner.read_table(token)
        }
        _ => None,
    }
}

enum SqlToken<'a> {
    Eof,
    Word(&'a str),
    Ident(String),
    LParen,
    RParen,
    Dot,
    Comma,
    Semicolon,
    Other,
}

impl SqlToken<'_> {
    fn is_keyword(&self, kw: &str) -> bool {
        matches!(self, Self::Word(word) if word.eq_ignore_ascii_case(kw))
    }
}

struct SqlScanner<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> SqlScanner<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn find_table_after_from(&mut self) -> Option<String> {
        let mut depth = 0usize;
        loop {
            match self.next() {
                SqlToken::Eof => return None,
                SqlToken::Semicolon if depth == 0 => return None,
                SqlToken::LParen => depth += 1,
                SqlToken::RParen => depth = depth.saturating_sub(1),
                SqlToken::Word(word) if depth == 0 && word.eq_ignore_ascii_case("FROM") => {
                    let mut next = self.next();
                    if next.is_keyword("ONLY") {
                        next = self.next();
                    }
                    let table = self.read_table(next)?;
                    if matches!(self.next(), SqlToken::LParen) {
                        return None;
                    }
                    return Some(table);
                }
                _ => {}
            }
        }
    }

    fn read_table(&mut self, first: SqlToken<'a>) -> Option<String> {
        let mut name = match first {
            SqlToken::Word(word) => {
                if word.is_empty()
                    || word.eq_ignore_ascii_case("LATERAL")
                    || word.eq_ignore_ascii_case("SELECT")
                    || word.eq_ignore_ascii_case("VALUES")
                    || word.eq_ignore_ascii_case("WHERE")
                    || word.eq_ignore_ascii_case("SET")
                {
                    return None;
                }
                word.to_owned()
            }
            SqlToken::Ident(ident) if !ident.is_empty() => ident,
            _ => return None,
        };

        loop {
            let saved = self.pos;
            if !matches!(self.next(), SqlToken::Dot) {
                self.pos = saved;
                return Some(name);
            }
            match self.next() {
                SqlToken::Word(part) if !part.is_empty() => {
                    name.push('.');
                    name.push_str(part);
                }
                SqlToken::Ident(part) if !part.is_empty() => {
                    name.push('.');
                    name.push_str(&part);
                }
                _ => {
                    self.pos = saved;
                    return Some(name);
                }
            }
        }
    }

    fn skip_keywords(&mut self, mut token: SqlToken<'a>, keywords: &[&str]) -> SqlToken<'a> {
        loop {
            if token.is_keyword("OR") {
                self.next();
            } else if !keywords.iter().any(|keyword| token.is_keyword(keyword)) {
                return token;
            }
            token = self.next();
        }
    }

    fn skip_balanced_parens(&mut self) -> bool {
        let mut depth = 1usize;
        while depth > 0 {
            match self.next() {
                SqlToken::Eof => return false,
                SqlToken::LParen => depth += 1,
                SqlToken::RParen => depth -= 1,
                _ => {}
            }
        }
        true
    }

    fn next(&mut self) -> SqlToken<'a> {
        while self.pos < self.bytes.len() {
            let c = self.bytes[self.pos];
            if matches!(c, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
                continue;
            }
            if c == b'-' && self.bytes.get(self.pos + 1) == Some(&b'-') {
                self.pos += 2;
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
                continue;
            }
            if c == b'/' && self.bytes.get(self.pos + 1) == Some(&b'*') {
                self.pos += 2;
                while self.pos + 1 < self.bytes.len()
                    && !(self.bytes[self.pos] == b'*' && self.bytes[self.pos + 1] == b'/')
                {
                    self.pos += 1;
                }
                self.pos = if self.pos + 1 < self.bytes.len() {
                    self.pos + 2
                } else {
                    self.bytes.len()
                };
                continue;
            }

            match c {
                b'(' => {
                    self.pos += 1;
                    return SqlToken::LParen;
                }
                b')' => {
                    self.pos += 1;
                    return SqlToken::RParen;
                }
                b'.' => {
                    self.pos += 1;
                    return SqlToken::Dot;
                }
                b',' => {
                    self.pos += 1;
                    return SqlToken::Comma;
                }
                b';' => {
                    self.pos += 1;
                    return SqlToken::Semicolon;
                }
                b'\'' => {
                    self.skip_quoted(b'\'');
                    return SqlToken::Other;
                }
                b'$' if self.skip_dollar_quoted() => return SqlToken::Other,
                b'"' | b'`' => {
                    return self.read_quoted(c).map_or(SqlToken::Other, SqlToken::Ident);
                }
                b'[' => {
                    return self
                        .read_quoted(b']')
                        .map_or(SqlToken::Other, SqlToken::Ident);
                }
                _ => {}
            }

            if is_word_start(c) {
                let start = self.pos;
                self.pos += 1;
                while self.pos < self.bytes.len() && is_word_continue(self.bytes[self.pos]) {
                    self.pos += 1;
                }
                return SqlToken::Word(&self.src[start..self.pos]);
            }

            self.pos += 1;
            return SqlToken::Other;
        }

        SqlToken::Eof
    }

    fn skip_quoted(&mut self, close: u8) {
        self.pos += 1;
        while self.pos < self.bytes.len() {
            if self.bytes[self.pos] == b'\\' {
                // 反斜线转义由驱动和 SQL 模式决定。遇到歧义时停止提取表。
                self.pos = self.bytes.len();
                return;
            }
            if self.bytes[self.pos] == close {
                self.pos += 1;
                if self.bytes.get(self.pos) == Some(&close) {
                    self.pos += 1;
                    continue;
                }
                return;
            }
            self.pos += 1;
        }
    }

    fn skip_dollar_quoted(&mut self) -> bool {
        let rest = &self.bytes[self.pos + 1..];
        let mut tag_len = 0;
        if rest.first().copied().is_some_and(is_word_start) {
            tag_len = rest
                .iter()
                .take_while(|&&byte| byte != b'$' && is_word_continue(byte))
                .count();
        }
        if rest.get(tag_len) != Some(&b'$') {
            return false;
        }
        let end = self.pos + tag_len + 2;
        let delimiter = &self.src[self.pos..end];
        self.pos = self.src[end..]
            .find(delimiter)
            .map_or(self.bytes.len(), |offset| end + offset + delimiter.len());
        true
    }

    fn read_quoted(&mut self, close: u8) -> Option<String> {
        self.pos += 1;
        let mut start = self.pos;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            if self.bytes[self.pos] == close {
                let end = self.pos;
                self.pos += 1;
                if self.bytes.get(self.pos) == Some(&close) {
                    out.push_str(&self.src[start..end]);
                    out.push(char::from(close));
                    self.pos += 1;
                    start = self.pos;
                    continue;
                }
                if out.is_empty() {
                    return Some(self.src[start..end].to_owned());
                }
                out.push_str(&self.src[start..end]);
                return Some(out);
            }
            self.pos += 1;
        }
        None
    }
}

fn operation(word: &str) -> Option<String> {
    const OPERATIONS: &[&str] = &[
        "SELECT", "INSERT", "UPDATE", "DELETE", "REPLACE", "MERGE", "CREATE", "ALTER", "DROP",
        "TRUNCATE", "WITH", "PRAGMA", "CALL", "EXPLAIN", "SHOW", "VALUES", "SET",
    ];
    OPERATIONS
        .iter()
        .find(|operation| word.eq_ignore_ascii_case(operation))
        .map(|operation| (*operation).to_owned())
}

fn is_word_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_word_continue(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}
