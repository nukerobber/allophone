/// Convert spoken punctuation commands (e.g., "period", "comma", "question mark",
/// "new line", "new paragraph") into formatted text with natural spacing and capitalization.
pub fn apply_spoken_punctuation(input: &str) -> String {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    if tokens.is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(input.len());
    let mut capitalize_next = false;
    let mut open_quote_pending = false;
    let mut i = 0;

    while i < tokens.len() {
        let t1 = normalize_token(tokens[i]);
        let t2 = tokens.get(i + 1).map(|t| normalize_token(t));

        // Check two-word spoken punctuation commands first.
        let two_word = match (t1.as_str(), t2.as_deref()) {
            ("full", Some("stop")) => Some((".", true, false)),
            ("question", Some("mark")) => Some(("?", true, false)),
            ("exclamation", Some("mark")) | ("exclamation", Some("point")) => Some(("!", true, false)),
            ("new", Some("line")) => Some(("\n", true, true)),
            ("new", Some("paragraph")) => Some(("\n\n", true, true)),
            ("open", Some("quote")) => Some(("\"", false, false)),
            ("close", Some("quote")) => Some(("\"", false, false)),
            ("open", Some("parenthesis")) | ("open", Some("paren")) => Some(("(", false, false)),
            ("close", Some("parenthesis")) | ("close", Some("paren")) => Some((")", false, false)),
            _ => None,
        };

        if let Some((sym, cap_after, is_newline)) = two_word {
            match (t1.as_str(), t2.as_deref()) {
                ("open", Some("quote")) => {
                    append_prefix_space_if_needed(&mut out);
                    out.push('"');
                    open_quote_pending = true;
                }
                ("close", Some("quote")) => {
                    trim_trailing_space(&mut out);
                    out.push('"');
                    open_quote_pending = false;
                }
                ("open", Some("parenthesis")) | ("open", Some("paren")) => {
                    append_prefix_space_if_needed(&mut out);
                    out.push('(');
                }
                ("close", Some("parenthesis")) | ("close", Some("paren")) => {
                    trim_trailing_space(&mut out);
                    out.push(')');
                }
                _ => {
                    trim_trailing_space(&mut out);
                    out.push_str(sym);
                    if cap_after {
                        capitalize_next = true;
                    }
                    if is_newline {
                        open_quote_pending = false;
                    }
                }
            }
            i += 2;
            continue;
        }

        // Check single-word spoken punctuation commands.
        let one_word = match t1.as_str() {
            "period" => Some((".", true)),
            "comma" => Some((",", false)),
            "colon" => Some((":", false)),
            "semicolon" => Some((";", false)),
            _ => None,
        };

        if let Some((sym, cap_after)) = one_word {
            trim_trailing_space(&mut out);
            out.push_str(sym);
            if cap_after {
                capitalize_next = true;
            }
            i += 1;
            continue;
        }

        // Regular word token.
        let word = if capitalize_next {
            capitalize_next = false;
            capitalize_first(tokens[i])
        } else {
            tokens[i].to_string()
        };

        if !out.is_empty()
            && !out.ends_with('\n')
            && !out.ends_with('(')
            && !(open_quote_pending && out.ends_with('"'))
        {
            out.push(' ');
        }
        open_quote_pending = false;
        out.push_str(&word);

        if word.ends_with('.') || word.ends_with('?') || word.ends_with('!') {
            capitalize_next = true;
        }

        i += 1;
    }

    out
}

fn normalize_token(token: &str) -> String {
    token
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_ascii_lowercase()
}

fn trim_trailing_space(s: &mut String) {
    while s.ends_with(' ') {
        s.pop();
    }
}

fn append_prefix_space_if_needed(s: &mut String) {
    if !s.is_empty() && !s.ends_with(' ') && !s.ends_with('\n') && !s.ends_with('(') {
        s.push(' ');
    }
}

fn capitalize_first(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_spoken_punctuation_and_capitalization() {
        let input = "hello comma how are you question mark i am doing well period";
        assert_eq!(
            apply_spoken_punctuation(input),
            "hello, how are you? I am doing well."
        );
    }

    #[test]
    fn formats_new_line_and_new_paragraph_cleanly() {
        let input = "dear doctor smith comma new line please reschedule my visit period new paragraph thank you exclamation mark";
        assert_eq!(
            apply_spoken_punctuation(input),
            "dear doctor smith,\nPlease reschedule my visit.\n\nThank you!"
        );
    }

    #[test]
    fn formats_quotes_and_parentheses() {
        let input = "press open quote save close quote open parenthesis top left close parenthesis period";
        assert_eq!(
            apply_spoken_punctuation(input),
            "press \"save\" (top left)."
        );
    }
}
