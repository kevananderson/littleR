//! r and p indexes written in text, such as a requirement's description or a
//! project's name.
//!
//! An index counts only as a whole word, in lower case: `r` and exactly 8
//! digits, or `p` and exactly 6 digits, with no letter or digit just before or
//! after it. `r00000012` counts; `xr00000012` and `r000000123` do not.
//!
//! A short form, `r` and 1 to 7 digits or `p` and 1 to 5 digits, also as a
//! whole word and not 0, is expanded to the full index: `r12` becomes
//! `r00000012`.
use crate::project::PIndex;
use crate::requirement::RIndex;

/// A part of a text: plain text, or an index written in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(&'a str),
    R(RIndex),
    P(PIndex),
}

/// The kinds of index: their letter and their number of digits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    R,
    P,
}

impl Kind {
    fn letter(self) -> char {
        match self {
            Kind::R => 'r',
            Kind::P => 'p',
        }
    }

    fn digits(self) -> usize {
        match self {
            Kind::R => 8,
            Kind::P => 6,
        }
    }
}

/// A word made of a letter and digits, found in a text.
struct Word {
    kind: Kind,
    /// Where it starts and ends, in bytes.
    start: usize,
    end: usize,
    number: u32,
    /// How many digits are written.
    digits: usize,
}

/// The words of `text` that are an index letter followed only by digits.
fn words(text: &str) -> Vec<Word> {
    let mut found = Vec::new();
    let mut previous: Option<char> = None;
    for (start, c) in text.char_indices() {
        let after_word = previous.is_some_and(char::is_alphanumeric);
        previous = Some(c);
        let kind = match c {
            'r' => Kind::R,
            'p' => Kind::P,
            _ => continue,
        };
        if after_word {
            continue;
        }
        let rest = &text[start + 1..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let end = start + 1 + digits;
        if digits == 0
            || text[end..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        // More digits than any index has are not an index; there is no number to keep.
        let number = rest[..digits].parse().unwrap_or(u32::MAX);
        found.push(Word {
            kind,
            start,
            end,
            number,
            digits,
        });
    }
    found
}

/// The r indexes written in `text`, in order.
pub fn r_indexes(text: &str) -> Vec<RIndex> {
    (words(text).into_iter())
        .filter(|word| word.kind == Kind::R && word.digits == Kind::R.digits())
        .filter_map(|word| RIndex::new(word.number))
        .collect()
}

/// The p indexes written in `text`, in order.
pub fn p_indexes(text: &str) -> Vec<PIndex> {
    (words(text).into_iter())
        .filter(|word| word.kind == Kind::P && word.digits == Kind::P.digits())
        .filter_map(|word| PIndex::new(word.number))
        .collect()
}

/// `text` with each short r index written in full, and each short p index
/// too if `with_p`.
pub fn expand(text: &str, with_p: bool) -> String {
    let mut expanded = String::with_capacity(text.len());
    let mut done = 0;
    for word in words(text) {
        let short = word.digits < word.kind.digits() && word.number > 0;
        if !short || (word.kind == Kind::P && !with_p) {
            continue;
        }
        expanded.push_str(&text[done..word.start]);
        let width = word.kind.digits();
        expanded.push_str(&format!("{}{:0width$}", word.kind.letter(), word.number));
        done = word.end;
    }
    expanded.push_str(&text[done..]);
    expanded
}

/// `text` cut into plain text and the indexes written in it: r indexes, and p
/// indexes too if `with_p`.
pub fn pieces(text: &str, with_p: bool) -> Vec<Piece<'_>> {
    let mut found = Vec::new();
    let mut done = 0;
    for word in words(text) {
        let piece = match word.kind {
            _ if word.digits != word.kind.digits() => continue,
            Kind::R => RIndex::new(word.number).map(Piece::R),
            Kind::P if with_p => PIndex::new(word.number).map(Piece::P),
            Kind::P => None,
        };
        let Some(piece) = piece else { continue };
        if done < word.start {
            found.push(Piece::Text(&text[done..word.start]));
        }
        found.push(piece);
        done = word.end;
    }
    if done < text.len() {
        found.push(Piece::Text(&text[done..]));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(number: u32) -> RIndex {
        RIndex::new(number).unwrap()
    }

    #[test]
    fn indexes_count_only_as_whole_words() {
        let text = "See r00000012, xr00000013 r000000014 r00000015a and (r00000016). R00000017";
        assert_eq!(r_indexes(text), [r(12), r(16)]);
        assert_eq!(
            p_indexes("p000001.yml p0000012 ap000003 é p000004"),
            [PIndex::new(1).unwrap(), PIndex::new(4).unwrap()]
        );
        assert!(r_indexes("/requirement/r00000001").contains(&r(1)));
    }

    #[test]
    fn short_indexes_are_expanded() {
        assert_eq!(
            expand("r12, r1234567 and r0", false),
            "r00000012, r01234567 and r0"
        );
        assert_eq!(
            expand("r00000012 r123456789 xr12 r12a", false),
            "r00000012 r123456789 xr12 r12a"
        );
        assert_eq!(expand("p12 and r3", false), "p12 and r00000003");
        assert_eq!(expand("p12 and r3", true), "p000012 and r00000003");
        assert_eq!(expand("p123456", true), "p123456");
    }

    #[test]
    fn text_is_cut_into_pieces() {
        let p1 = PIndex::new(1).unwrap();
        assert_eq!(
            pieces("a r00000002 b p000001", true),
            [
                Piece::Text("a "),
                Piece::R(r(2)),
                Piece::Text(" b "),
                Piece::P(p1)
            ]
        );
        assert_eq!(
            pieces("p000001 r00000002", false),
            [Piece::Text("p000001 "), Piece::R(r(2))]
        );
        assert_eq!(pieces("", true), []);
    }
}
