// SPDX-License-Identifier: MPL-2.0
use meowtonin::{ByondResult, ByondValue, ToByond};
use regex::Regex;
use std::borrow::Cow;

pub(crate) fn regex_find(regex: &Regex, haystack: &str) -> ByondResult<ByondValue> {
	crate::capture::regex_capture(regex, haystack)
}

pub(crate) fn regex_split(regex: &Regex, haystack: &str) -> ByondResult<ByondValue> {
	regex.split(haystack).collect::<Vec<_>>().to_byond()
}

pub(crate) fn regex_splitn(regex: &Regex, haystack: &str, limit: usize) -> ByondResult<ByondValue> {
	regex.splitn(haystack, limit).collect::<Vec<_>>().to_byond()
}

fn cow_to_byond(value: Cow<'_, str>) -> ByondValue {
	match value {
		Cow::Borrowed(text) => ByondValue::new_string(text),
		Cow::Owned(text) => ByondValue::new_string_owned(text),
	}
}

pub(crate) fn regex_replace(regex: &Regex, haystack: &str, with: &str) -> ByondResult<ByondValue> {
	Ok(cow_to_byond(regex.replace(haystack, with)))
}

pub(crate) fn regex_replace_all(
	regex: &Regex,
	haystack: &str,
	with: &str,
) -> ByondResult<ByondValue> {
	Ok(cow_to_byond(regex.replace_all(haystack, with)))
}
