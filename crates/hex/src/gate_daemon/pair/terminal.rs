//! The question manual pairing asks at the terminal.

use std::io::{self, BufRead, Write};

use super::stores::PendingBrowser;

/// The longest user agent the prompt shows.
const UA_SHOWN: usize = 60;

/// A character that changes what a terminal shows without being seen: a
/// bidi control, a zero-width character, a line or paragraph separator, a
/// Tag character, a variation selector, an interlinear annotation or object
/// replacement mark, a musical formatting character or a blank-rendering
/// filler. The consent subject check shares this list.
pub(crate) fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{061c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{fff9}'..='\u{fffc}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{e0000}'..='\u{e007f}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

/// `text` without control or invisible characters, cut to `limit`
/// characters: what a browser sent is never printed raw to a terminal.
pub(crate) fn tame(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control() && !invisible(*c))
        .take(limit)
        .collect()
}

/// Asks whether to pair `pending`, reading the answer from `input` and
/// writing the question to `output`. Only `y` or `Y` says yes; an empty
/// answer, any other word and the end of input say no.
///
/// # Errors
/// An [`io::Error`] from either stream.
pub fn ask_terminal(
    pending: &PendingBrowser,
    input: &mut impl BufRead,
    output: &mut impl Write,
) -> io::Result<bool> {
    write!(
        output,
        "Pair browser \"{}\" on {}? [y/N] ",
        tame(&pending.ua, UA_SHOWN),
        tame(&pending.origin, 100)
    )?;
    output.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    Ok(matches!(answer.trim(), "y" | "Y"))
}

#[cfg(test)]
mod tests {
    use super::tame;

    #[test]
    fn deprecated_format_annotation_filler_and_musical_characters_are_stripped() {
        for c in [
            '\u{206a}',
            '\u{206f}',
            '\u{fff9}',
            '\u{fffa}',
            '\u{fffb}',
            '\u{fffc}',
            '\u{17b4}',
            '\u{17b5}',
            '\u{2800}',
            '\u{1d173}',
            '\u{1d17a}',
        ] {
            assert_eq!(tame(&format!("a{c}b"), 10), "ab", "{c:?}");
        }
        assert_eq!(tame("a b日", 10), "a b日");
    }
}
