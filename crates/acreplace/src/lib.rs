// SPDX-License-Identifier: MPL-2.0

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, Input, Match, MatchKind};
use aneri_core::{ByondSlotKey, ByondSlotMap};
use meowtonin::{ByondError, ByondResult, ByondValue, ToByond, byond_fn};

struct Replacer {
	automaton: AhoCorasick,
	patterns: Vec<String>,
	replacements: Vec<String>,
	whole_words: bool,
}

impl Replacer {
	fn find_iter<'a>(&'a self, haystack: &'a str) -> Box<dyn Iterator<Item = Match> + 'a> {
		if !self.whole_words {
			return Box::new(self.automaton.find_iter(haystack));
		}
		let mut at = 0;
		Box::new(std::iter::from_fn(move || {
			while at < haystack.len() {
				let found = self
					.automaton
					.find(Input::new(haystack).span(at..haystack.len()))?;
				if is_whole_word(haystack, &found) {
					at = found.end();
					return Some(found);
				}
				at = found.start() + 1;
			}
			None
		}))
	}

	fn is_match(&self, haystack: &str) -> bool {
		if !self.whole_words {
			return self.automaton.is_match(haystack);
		}
		self.find_iter(haystack).next().is_some()
	}

	fn replace(&self, haystack: &str, replacements: &[String]) -> String {
		if !self.whole_words {
			return self.automaton.replace_all(haystack, replacements);
		}
		let mut out = String::with_capacity(haystack.len());
		let mut last = 0;
		for found in self.find_iter(haystack) {
			out.push_str(&haystack[last..found.start()]);
			out.push_str(&replacements[found.pattern().as_usize()]);
			last = found.end();
		}
		out.push_str(&haystack[last..]);
		out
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
	match_kind: Option<String>,
	ascii_case_insensitive: Option<bool>,
	whole_words: Option<bool>,
) -> ByondResult<()> {
	let match_kind = parse_match_kind(match_kind.as_deref())?;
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
pub fn acreplace_is_match(key_high: f32, key_low: f32, haystack: String) -> Option<bool> {
	INSTANCES.with(ByondSlotKey::from_halves(key_high, key_low), |replacer| {
		replacer.is_match(&haystack)
	})
}

/// Every non-overlapping match in `haystack`, in order, as `/datum/acreplace_match`.
/// Null if the `/datum/acreplace` was deleted.
#[byond_fn(name = "aneri_raw_acreplace_find")]
pub fn acreplace_find(key_high: f32, key_low: f32, haystack: String) -> ByondResult<ByondValue> {
	let found = INSTANCES.with(
		ByondSlotKey::from_halves(key_high, key_low),
		|replacer| -> ByondResult<ByondValue> {
			let list = ByondValue::new_list()?;
			for found in replacer.find_iter(&haystack) {
				let pattern = replacer.patterns[found.pattern().as_usize()].to_byond()?;
				let text = (&haystack[found.start()..found.end()]).to_byond()?;
				let start = (found.start() + 1).to_byond()?;
				let end = (found.end() + 1).to_byond()?;
				let found = ByondValue::new("/datum/acreplace_match", [pattern, text, start, end])?;
				list.push_list(found)?;
			}
			Ok(list)
		},
	);
	found.unwrap_or(Ok(ByondValue::NULL))
}

/// Replaces every match in `haystack` with the replacement given for its pattern in `New()`.
/// Null if the `/datum/acreplace` was deleted.
#[byond_fn(name = "aneri_raw_acreplace_replace")]
pub fn acreplace_replace(key_high: f32, key_low: f32, haystack: String) -> Option<String> {
	INSTANCES.with(ByondSlotKey::from_halves(key_high, key_low), |replacer| {
		replacer.replace(&haystack, &replacer.replacements)
	})
}

/// Like replacing with the replacements from `New()`, but with a list for this call only, in the
/// same order as the patterns. Runtimes if the list is not exactly as long as the pattern list.
/// Null if the `/datum/acreplace` was deleted.
#[byond_fn(name = "aneri_raw_acreplace_replace_with")]
pub fn acreplace_replace_with(
	key_high: f32,
	key_low: f32,
	haystack: String,
	replacements: Vec<String>,
) -> ByondResult<Option<String>> {
	INSTANCES
		.with(ByondSlotKey::from_halves(key_high, key_low), |replacer| {
			let expected = replacer.automaton.patterns_len();
			if replacements.len() != expected {
				return Err(ByondError::boxed(std::io::Error::other(format!(
					"expected {expected} replacements (one per pattern), got {}",
					replacements.len()
				))));
			}
			Ok(replacer.replace(&haystack, &replacements))
		})
		.transpose()
}
