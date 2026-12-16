// SPDX-License-Identifier: MPL-2.0

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, FindIter, Input, Match, MatchKind};
use aneri_core::{ByondSlotKey, ByondSlotMap};
use meowtonin::{ByondError, ByondResult, ByondValue, ToByond, byond_fn};
use std::borrow::Cow;

struct Replacer {
	automaton: AhoCorasick,
	patterns: Vec<String>,
	replacements: Vec<String>,
	whole_words: bool,
}

enum Matches<'a> {
	Direct(FindIter<'a, 'a>),
	WholeWords {
		automaton: &'a AhoCorasick,
		haystack: &'a str,
		at: usize,
	},
}

impl Iterator for Matches<'_> {
	type Item = Match;

	fn next(&mut self) -> Option<Self::Item> {
		match self {
			Self::Direct(iter) => iter.next(),
			Self::WholeWords {
				automaton,
				haystack,
				at,
			} => {
				while *at < haystack.len() {
					let found = automaton.find(Input::new(*haystack).span(*at..haystack.len()))?;
					if is_whole_word(haystack, &found) {
						*at = found.end();
						return Some(found);
					}
					*at = found.start() + 1;
				}
				None
			}
		}
	}
}

impl Replacer {
	fn find_iter<'a>(&'a self, haystack: &'a str) -> Matches<'a> {
		if !self.whole_words {
			return Matches::Direct(self.automaton.find_iter(haystack));
		}
		Matches::WholeWords {
			automaton: &self.automaton,
			haystack,
			at: 0,
		}
	}

	fn is_match(&self, haystack: &str) -> bool {
		if !self.whole_words {
			return self.automaton.is_match(haystack);
		}
		self.find_iter(haystack).next().is_some()
	}

	fn replace<'a>(&self, haystack: &'a str, replacements: &[String]) -> Cow<'a, str> {
		let mut matches = self.find_iter(haystack);
		let Some(first) = matches.next() else {
			return Cow::Borrowed(haystack);
		};
		let mut out = String::with_capacity(haystack.len() + 1);
		out.push_str(&haystack[..first.start()]);
		out.push_str(&replacements[first.pattern().as_usize()]);
		let mut last = first.end();
		for found in matches {
			out.push_str(&haystack[last..found.start()]);
			out.push_str(&replacements[found.pattern().as_usize()]);
			last = found.end();
		}
		out.push_str(&haystack[last..]);
		Cow::Owned(out)
	}
}

fn is_whole_word(haystack: &str, found: &Match) -> bool {
	let is_word = |c: char| c.is_alphanumeric() || c == '_';
	let (Some(before), Some(after)) = (haystack.get(..found.start()), haystack.get(found.end()..))
	else {
		return false;
	};
	!found.is_empty()
		&& !before.chars().next_back().is_some_and(is_word)
		&& !after.chars().next().is_some_and(is_word)
}

static INSTANCES: ByondSlotMap<Replacer> = ByondSlotMap::new();

pub fn cleanup() {
	INSTANCES.clear();
}

fn parse_match_kind(kind: Option<&str>) -> ByondResult<MatchKind> {
	match kind {
		None | Some("leftmost-longest") => Ok(MatchKind::LeftmostLongest),
		Some("leftmost-first") => Ok(MatchKind::LeftmostFirst),
		Some("standard") => Ok(MatchKind::Standard),
		Some(other) => Err(ByondError::boxed(std::io::Error::other(format!(
			"unknown match kind {other:?}, expected \"standard\", \"leftmost-first\" or \
			 \"leftmost-longest\""
		)))),
	}
}

/// Builds the automaton behind a `/datum/acreplace` and stores its key on `src`.
/// `replacements` maps each pattern to its replacement, in order. A pattern with no
/// replacement (a plain list entry) is replaced with an empty string.
/// `match_kind` is "standard", "leftmost-first" or "leftmost-longest" (the default).
/// Runtimes on an unknown `match_kind`.
/// With `whole_words`, a match only counts when no letter, digit or underscore touches it on
/// either side, so "shion" matches in "shion's" but not in "fashion".
#[byond_fn(name = "aneri_raw_acreplace_new")]
pub fn acreplace_new(
	src: &ByondValue,
	replacements: Vec<(String, Option<String>)>,
	match_kind: Option<&str>,
	ascii_case_insensitive: Option<bool>,
	whole_words: Option<bool>,
) -> ByondResult<()> {
	let match_kind = parse_match_kind(match_kind)?;
	let (patterns, replacements): (Vec<String>, Vec<String>) = replacements
		.into_iter()
		.map(|(pattern, replacement)| (pattern, replacement.unwrap_or_default()))
		.unzip();
	let automaton = AhoCorasickBuilder::new()
		.match_kind(match_kind)
		.ascii_case_insensitive(ascii_case_insensitive.unwrap_or(false))
		.build(&patterns)
		.map_err(ByondError::boxed)?;
	INSTANCES
		.insert(Replacer {
			automaton,
			patterns,
			replacements,
			whole_words: whole_words.unwrap_or(false),
		})
		.save(src)
		.map_err(ByondError::boxed)
}

/// Deletes the automaton behind a `/datum/acreplace`.
/// Returns false if it was already gone.
#[byond_fn(name = "aneri_raw_acreplace_del")]
pub fn acreplace_del(key_high: f32, key_low: f32) -> bool {
	INSTANCES
		.remove(ByondSlotKey::from_halves(key_high, key_low))
		.is_some()
}

/// Whether `haystack` contains any of the patterns.
/// Null if the `/datum/acreplace` was deleted.
#[byond_fn(name = "aneri_raw_acreplace_is_match")]
pub fn acreplace_is_match(key_high: f32, key_low: f32, haystack: &str) -> Option<bool> {
	INSTANCES.with(ByondSlotKey::from_halves(key_high, key_low), |replacer| {
		replacer.is_match(haystack)
	})
}

/// Every non-overlapping match in `haystack`, in order, as `/datum/acreplace_match`.
/// Null if the `/datum/acreplace` was deleted.
#[byond_fn(name = "aneri_raw_acreplace_find")]
pub fn acreplace_find(key_high: f32, key_low: f32, haystack: &str) -> ByondResult<ByondValue> {
	let found = INSTANCES.with(
		ByondSlotKey::from_halves(key_high, key_low),
		|replacer| -> ByondResult<ByondValue> {
			let mut results = Vec::new();
			for found in replacer.find_iter(haystack) {
				let pattern =
					ByondValue::new_string(&replacer.patterns[found.pattern().as_usize()]);
				let text = ByondValue::new_string(&haystack[found.start()..found.end()]);
				let start = (found.start() + 1).to_byond()?;
				let end = (found.end() + 1).to_byond()?;
				results.push(ByondValue::new("/datum/acreplace_match", [
					pattern, text, start, end,
				])?);
			}
			results.to_byond()
		},
	);
	found.unwrap_or(Ok(ByondValue::NULL))
}

/// Replaces every match in `haystack` with the replacement given for its pattern in `New()`.
/// Null if the `/datum/acreplace` was deleted.
#[byond_fn(name = "aneri_raw_acreplace_replace")]
pub fn acreplace_replace<'a>(
	key_high: f32,
	key_low: f32,
	haystack: &'a str,
) -> Option<Cow<'a, str>> {
	INSTANCES.with(ByondSlotKey::from_halves(key_high, key_low), |replacer| {
		replacer.replace(haystack, &replacer.replacements)
	})
}

/// Like replacing with the replacements from `New()`, but with a list for this call only, in the
/// same order as the patterns. Runtimes if the list is not exactly as long as the pattern list.
/// Null if the `/datum/acreplace` was deleted.
#[byond_fn(name = "aneri_raw_acreplace_replace_with")]
pub fn acreplace_replace_with<'a>(
	key_high: f32,
	key_low: f32,
	haystack: &'a str,
	replacements: Vec<String>,
) -> ByondResult<Option<Cow<'a, str>>> {
	INSTANCES
		.with(ByondSlotKey::from_halves(key_high, key_low), |replacer| {
			let expected = replacer.automaton.patterns_len();
			if replacements.len() != expected {
				return Err(ByondError::boxed(std::io::Error::other(format!(
					"expected {expected} replacements (one per pattern), got {}",
					replacements.len()
				))));
			}
			Ok(replacer.replace(haystack, &replacements))
		})
		.transpose()
}

#[cfg(test)]
mod tests {
	use super::{Replacer, parse_match_kind};
	use aho_corasick::AhoCorasickBuilder;
	use std::borrow::Cow;

	fn make(pairs: &[(&str, &str)], whole_words: bool) -> Replacer {
		let patterns: Vec<String> = pairs.iter().map(|(p, _)| (*p).to_owned()).collect();
		let replacements: Vec<String> = pairs.iter().map(|(_, r)| (*r).to_owned()).collect();
		let automaton = AhoCorasickBuilder::new()
			.match_kind(parse_match_kind(None).unwrap())
			.build(&patterns)
			.unwrap();
		Replacer {
			automaton,
			patterns,
			replacements,
			whole_words,
		}
	}

	#[test]
	fn replace_borrows_when_unchanged() {
		let rep = make(&[("cat", "dog")], false);
		assert!(matches!(
			rep.replace("no pets here", &rep.replacements),
			Cow::Borrowed("no pets here")
		));
		assert_eq!(rep.replace("cat and cat", &rep.replacements), "dog and dog");
	}

	#[test]
	fn whole_words_skips_substrings() {
		let rep = make(&[("shion", "nyan")], true);
		assert!(!rep.is_match("fashion"));
		assert!(matches!(
			rep.replace("fashion", &rep.replacements),
			Cow::Borrowed("fashion")
		));
		assert_eq!(
			rep.replace("fashion and shion's", &rep.replacements),
			"fashion and nyan's"
		);
	}
}
