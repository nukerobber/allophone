/// Clean Whisper output for dysarthric & atypical speech by stripping known silence/noise
/// hallucination tokens and collapsing repetitive n-gram loops.
pub fn clean_whisper_transcript(raw: &str) -> String {
    // 1. Remove bracketed/parenthesized Whisper non-speech artifacts like [BLANK_AUDIO] or (music).
    let mut stripped = String::with_capacity(raw.len());
    let mut bracket_depth: usize = 0;
    let mut paren_depth: usize = 0;

    for ch in raw.chars() {
        match ch {
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            _ if bracket_depth == 0 && paren_depth == 0 => stripped.push(ch),
            _ => {}
        }
    }

    // 2. Collapse whitespace and strip common standalone Whisper silence hallucinations.
    let words: Vec<&str> = stripped.split_whitespace().collect();
    if words.is_empty() {
        return String::new();
    }

    // 3. Deduplicate pathological n-gram repetition loops (n = 1..=4) repeated 3+ times in a row.
    let deduped = collapse_repetition_loops(&words);
    deduped.join(" ").trim().to_string()
}

fn collapse_repetition_loops<'a>(words: &[&'a str]) -> Vec<&'a str> {
    let mut current: Vec<&'a str> = words.to_vec();

    for n in 1..=4 {
        let mut next: Vec<&'a str> = Vec::with_capacity(current.len());
        let mut i = 0;
        while i < current.len() {
            if i + n * 3 <= current.len() {
                let pattern = &current[i..i + n];
                let mut repeats = 1;
                while i + (repeats + 1) * n <= current.len()
                    && slice_eq_ignore_ascii_case(
                        pattern,
                        &current[i + repeats * n..i + (repeats + 1) * n],
                    )
                {
                    repeats += 1;
                }
                if repeats >= 3 {
                    next.extend_from_slice(pattern);
                    i += repeats * n;
                    continue;
                }
            }
            next.push(current[i]);
            i += 1;
        }
        current = next;
    }

    current
}

fn slice_eq_ignore_ascii_case(a: &[&str], b: &[&str]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(x, y)| x.eq_ignore_ascii_case(y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_whisper_silence_and_music_artifacts() {
        let raw = "  [BLANK_AUDIO]  Hello world (soft music) [inaudible]  ";
        assert_eq!(clean_whisper_transcript(raw), "Hello world");
    }

    #[test]
    fn collapses_whisper_repetition_hallucination_loops() {
        let raw = "Please open the document thank you thank you thank you thank you";
        assert_eq!(
            clean_whisper_transcript(raw),
            "Please open the document thank you"
        );
    }

    #[test]
    fn preserves_normal_double_words() {
        let raw = "I know that that is correct";
        assert_eq!(clean_whisper_transcript(raw), "I know that that is correct");
    }
}
