use std::collections::BTreeMap;

pub struct Pgn {
    pub tags: BTreeMap<String, String>,
    pub moves: Vec<String>,
    pub result: String,
}

pub const RESULTS: [&str; 4] = ["1-0", "0-1", "1/2-1/2", "*"];

pub fn read_pgn(input: &str) -> Result<Pgn, String> {
    let mut pgn = Pgn {
        tags: BTreeMap::new(),
        moves: Vec::new(),
        result: "*".into(),
    };
    let mut text = input.trim_start_matches('\u{feff}').trim_start();
    while let Some(rest) = text.strip_prefix('[') {
        let start = rest.find('"').ok_or("Malformed PGN tag")?;
        let name = rest[..start].trim();
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        {
            return Err("Malformed PGN tag name".into());
        }
        let mut value = String::new();
        let mut escaped = false;
        let mut end = None;
        for (index, ch) in rest[start + 1..].char_indices() {
            if escaped {
                value.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                end = Some(start + index + 2);
                break;
            } else if ch.is_control() {
                return Err("Control character in PGN tag".into());
            } else {
                value.push(ch);
            }
        }
        text = rest[end.ok_or("Unclosed PGN tag")?..]
            .trim_start()
            .strip_prefix(']')
            .ok_or("Missing PGN tag bracket")?
            .trim_start();
        pgn.tags.insert(name.into(), value);
    }

    let mut mainline = String::new();
    let mut variation = 0usize;
    let mut comment = false;
    let mut line_comment = false;
    let mut line_start = true;
    for ch in text.chars() {
        if line_comment {
            line_comment = ch != '\n';
        } else if comment {
            comment = ch != '}';
        } else {
            match ch {
                '%' if line_start => line_comment = true,
                ';' => line_comment = true,
                '{' => comment = true,
                '(' => variation += 1,
                ')' => variation = variation.checked_sub(1).ok_or("Unmatched PGN variation")?,
                _ if variation == 0 => mainline.push(ch),
                _ => {}
            }
            if variation == 0 && (comment || line_comment || ch == ')') {
                mainline.push(' ');
            }
        }
        line_start = ch == '\n';
    }
    if variation != 0 || comment {
        return Err("Unclosed PGN comment or variation".into());
    }
    let mut ended = false;
    for raw in mainline.split_whitespace() {
        let after_number = raw.trim_start_matches(|ch: char| ch.is_ascii_digit());
        let token = if after_number.starts_with('.') {
            after_number.trim_start_matches('.')
        } else {
            raw
        };
        let token = token
            .split('$')
            .next()
            .unwrap_or("")
            .trim_end_matches(['!', '?']);
        if token.is_empty() {
            continue;
        }
        if ended {
            return Err("PGN import accepts one game at a time".into());
        }
        if RESULTS.contains(&token) {
            ended = true;
            pgn.result = token.into();
        } else {
            pgn.moves.push(token.replace('0', "O"));
        }
    }
    if let Some(tag) = pgn.tags.get("Result") {
        if !RESULTS.contains(&tag.as_str()) || (ended && tag != &pgn.result) {
            return Err("PGN result and movetext disagree".into());
        }
        pgn.result.clone_from(tag);
    }
    if pgn.tags.is_empty() && pgn.moves.is_empty() && !ended {
        return Err("Empty PGN".into());
    }
    Ok(pgn)
}

pub fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}
