//! IDA-style byte patterns and fast scanning.
//!
//! A pattern is written the way a disassembler prints it: two hex digits per
//! fixed byte and `??` (or `?`) for a byte that may be anything, e.g.
//! `48 8B ?? ?? E8`. Wildcards exist so a signature can skip the bytes that move
//! between builds - RIP-relative displacements, call targets, absolute
//! addresses - and match only the opcodes and operands that identify the code.

use std::fmt;

use thiserror::Error;

/// One byte of a [`Pattern`]: a fixed value or a wildcard.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Nibblet {
    Fixed(u8),
    Any,
}

/// A parsed byte pattern, ready to scan with.
#[derive(Clone, PartialEq, Eq)]
pub struct Pattern {
    bytes: Vec<Nibblet>,
    /// Longest contiguous literal and its offset. One-byte anchors such
    /// as a register prefix occur millions of times in the game's code.
    anchor: usize,
    literal: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PatternError {
    #[error("pattern is empty")]
    Empty,
    #[error("pattern is all wildcards, so it would match everywhere")]
    AllWildcards,
    #[error("token {token:?} is not two hex digits or a `??` wildcard")]
    BadToken { token: String },
}

/// Why a unique scan did not find exactly one match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ScanError {
    #[error("no match")]
    NotFound,
    #[error("{count} matches; the signature is not unique")]
    Ambiguous { count: usize },
}

impl Pattern {
    /// Parses an IDA-style pattern. Tokens are whitespace-separated; each is two
    /// hex digits or `?`/`??`. At least one token must be fixed.
    pub fn parse(text: &str) -> Result<Self, PatternError> {
        let mut bytes = Vec::new();
        for token in text.split_whitespace() {
            let nibblet = if token == "?" || token == "??" {
                Nibblet::Any
            } else if token.len() == 2 {
                let value = u8::from_str_radix(token, 16).map_err(|_| PatternError::BadToken {
                    token: token.to_owned(),
                })?;
                Nibblet::Fixed(value)
            } else {
                return Err(PatternError::BadToken {
                    token: token.to_owned(),
                });
            };
            bytes.push(nibblet);
        }
        if bytes.is_empty() {
            return Err(PatternError::Empty);
        }
        let mut start = 0;
        let mut longest = 0..0;
        for (i, byte) in bytes.iter().enumerate() {
            if *byte == Nibblet::Any {
                start = i + 1;
            } else if i + 1 - start > longest.len() {
                longest = start..i + 1;
            }
        }
        if longest.is_empty() {
            return Err(PatternError::AllWildcards);
        }
        let anchor = longest.start;
        let literal = bytes[longest]
            .iter()
            .map(|byte| match byte {
                Nibblet::Fixed(b) => *b,
                Nibblet::Any => unreachable!("a contiguous literal has no wildcards"),
            })
            .collect();
        Ok(Self {
            bytes,
            anchor,
            literal,
        })
    }

    /// The pattern's length in bytes.
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Whether the pattern matches `haystack` starting exactly at `pos`.
    pub fn matches_at(&self, haystack: &[u8], pos: usize) -> bool {
        let Some(window) = haystack.get(pos..).and_then(|tail| tail.get(..self.len())) else {
            return false;
        };
        self.bytes
            .iter()
            .zip(window)
            .all(|(nibblet, &byte)| match nibblet {
                Nibblet::Fixed(value) => *value == byte,
                Nibblet::Any => true,
            })
    }

    /// Visit every possible match, including overlapping ones. The fixed
    /// run narrows the search. Check every other byte as in matches_at.
    fn visit(&self, haystack: &[u8], mut hit: impl FnMut(usize)) {
        let Some(last) = haystack.len().checked_sub(self.len()) else {
            return;
        };
        let finder = memchr::memmem::Finder::new(&self.literal);
        let search = &haystack[self.anchor..self.anchor + last + self.literal.len()];
        let mut next = 0;
        while let Some(relative) = finder.find(&search[next..]) {
            let start = next + relative;
            if self.literal.len() == self.len() || self.matches_at(haystack, start) {
                hit(start);
            }
            next = start + 1;
        }
    }

    /// Every start offset in the haystack where the pattern matches.
    pub fn find_all(&self, haystack: &[u8]) -> Vec<usize> {
        let mut hits = Vec::new();
        self.visit(haystack, |start| hits.push(start));
        hits
    }

    /// Require exactly one match. Even a very broad signature needs only
    /// constant extra space to report the exact ambiguity count.
    pub fn find_unique(&self, haystack: &[u8]) -> Result<usize, ScanError> {
        let (mut index, mut count) = (0, 0);
        self.visit(haystack, |start| {
            index = start;
            count += 1;
        });
        match count {
            0 => Err(ScanError::NotFound),
            1 => Ok(index),
            count => Err(ScanError::Ambiguous { count }),
        }
    }
}

impl fmt::Debug for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pattern(\"")?;
        for (index, nibblet) in self.bytes.iter().enumerate() {
            if index > 0 {
                f.write_str(" ")?;
            }
            match nibblet {
                Nibblet::Fixed(value) => write!(f, "{value:02X}")?,
                Nibblet::Any => f.write_str("??")?,
            }
        }
        f.write_str("\")")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fixed_and_wildcard_tokens() {
        let pattern = Pattern::parse("48 8B ?? ?? E8").unwrap();
        assert_eq!(pattern.len(), 5);
    }

    #[test]
    fn accepts_single_question_mark_wildcard() {
        let pattern = Pattern::parse("48 ? E8").unwrap();
        assert!(pattern.matches_at(&[0x48, 0x99, 0xE8], 0));
    }

    #[test]
    fn rejects_malformed_patterns() {
        assert_eq!(Pattern::parse(""), Err(PatternError::Empty));
        assert_eq!(Pattern::parse("?? ??"), Err(PatternError::AllWildcards));
        assert!(matches!(
            Pattern::parse("48 8G"),
            Err(PatternError::BadToken { .. })
        ));
        assert!(matches!(
            Pattern::parse("488B"),
            Err(PatternError::BadToken { .. })
        ));
    }

    #[test]
    fn finds_all_occurrences() {
        let haystack = [0x90, 0x48, 0x8B, 0x01, 0x48, 0x8B, 0x02, 0x48, 0x8B, 0x03];
        let pattern = Pattern::parse("48 8B ??").unwrap();
        assert_eq!(pattern.find_all(&haystack), vec![1, 4, 7]);
    }

    #[test]
    fn wildcards_match_any_byte_in_that_position() {
        let pattern = Pattern::parse("E8 ?? ?? ?? ??").unwrap();
        assert!(pattern.matches_at(&[0xE8, 0x00, 0x11, 0x22, 0x33], 0));
        assert!(pattern.matches_at(&[0xE8, 0xFF, 0xFF, 0xFF, 0xFF], 0));
        assert!(!pattern.matches_at(&[0xE9, 0x00, 0x11, 0x22, 0x33], 0));
    }

    #[test]
    fn unique_reports_not_found_and_ambiguous() {
        let haystack = [0x48, 0x8B, 0xC0, 0x48, 0x8B, 0xC0];
        let unique = Pattern::parse("48 8B C0").unwrap();
        assert_eq!(
            unique.find_unique(&haystack),
            Err(ScanError::Ambiguous { count: 2 })
        );
        let absent = Pattern::parse("CC CC CC").unwrap();
        assert_eq!(absent.find_unique(&haystack), Err(ScanError::NotFound));
        let once = Pattern::parse("8B C0 48").unwrap();
        assert_eq!(once.find_unique(&haystack), Ok(1));
    }

    #[test]
    fn anchor_skips_wildcard_prefix() {
        // A leading wildcard must not anchor the scan on offset 0.
        let haystack = [0x00, 0x11, 0xE8, 0x22];
        let pattern = Pattern::parse("?? E8").unwrap();
        assert_eq!(pattern.find_all(&haystack), vec![1]);
    }

    #[test]
    fn pattern_longer_than_haystack_never_matches() {
        let pattern = Pattern::parse("48 8B C0 90").unwrap();
        assert!(pattern.find_all(&[0x48, 0x8B]).is_empty());
    }

    #[test]
    fn overlapping_literals_and_wildcards_agree_with_every_window() {
        for text in [
            "00",
            "00 00",
            "?? 00 00 ??",
            "01 ?? 00 00",
            "00 01 ?? 00 01",
            "?? 01 ??",
        ] {
            let p = Pattern::parse(text).unwrap();
            assert!(!p.matches_at(&[0], usize::MAX));
            for len in 0..=9 {
                for bits in 0..(1 << len) {
                    let bytes: Vec<u8> = (0..len).map(|i| ((bits >> i) & 1) as u8).collect();
                    let expected: Vec<_> = (0..len).filter(|&i| p.matches_at(&bytes, i)).collect();
                    assert_eq!(p.find_all(&bytes), expected, "{text}: {bytes:?}");
                    assert_eq!(
                        p.find_unique(&bytes),
                        match expected.as_slice() {
                            [] => Err(ScanError::NotFound),
                            [at] => Ok(*at),
                            many => Err(ScanError::Ambiguous { count: many.len() }),
                        }
                    );
                }
            }
        }
    }
}
