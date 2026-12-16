// SPDX-License-Identifier: MPL-2.0
use meowtonin::byond_fn;
use std::borrow::Cow;

/// How many single-character inserts, deletes or substitutions
/// turn `a` into `b`.
#[byond_fn]
pub fn levenshtein(a: &str, b: &str) -> usize {
	strsim::levenshtein(a, b)
}

/// Like `aneri_levenshtein`,
/// but swapping two characters next to each other also counts as one edit.
#[byond_fn]
pub fn damerau_levenshtein(a: &str, b: &str) -> usize {
	strsim::damerau_levenshtein(a, b)
}

/// `aneri_levenshtein` scaled from 0 to 1,
/// where 1 means the strings are the same.
#[byond_fn]
pub fn normalized_levenshtein(a: &str, b: &str) -> f32 {
	strsim::normalized_levenshtein(a, b) as f32
}

/// `aneri_damerau_levenshtein` scaled from 0 to 1,
/// where 1 means the strings are the same.
#[byond_fn]
pub fn normalized_damerau_levenshtein(a: &str, b: &str) -> f32 {
	strsim::normalized_damerau_levenshtein(a, b) as f32
}

/// How many positions have a different character in `a` and `b`.
/// Returns null if they aren't the same length.
#[byond_fn]
pub fn hamming(a: &str, b: &str) -> Option<usize> {
	strsim::hamming(a, b).ok()
}

/// Turns Unicode text into plain ASCII, like `Æneid` into `AEneid`.
#[byond_fn]
pub fn deunicode<'a>(
	string: &'a str,
	/// Text for characters it can't convert, default `[?]`.
	placeholder: Option<&str>,
) -> Cow<'a, str> {
	deunicode::deunicode_with_tofu_cow(string, placeholder.unwrap_or("[?]"))
}

#[cfg(test)]
mod tests {
	use super::deunicode;
	use std::borrow::Cow;

	#[test]
	fn deunicode_borrows_ascii() {
		assert!(matches!(deunicode("hello", None), Cow::Borrowed("hello")));
		assert_eq!(deunicode("Æneid", None), "AEneid");
		assert_eq!(deunicode("\u{FFFF}", Some("?")), "?");
	}
}
