// SPDX-License-Identifier: MPL-2.0
use meowtonin::{ByondResult, ByondValue, ToByond};
use regex::Regex;

pub(crate) fn regex_capture(regex: &Regex, input: &str) -> ByondResult<ByondValue> {
	let names: Vec<ByondValue> = regex
		.capture_names()
		.map(|name| name.map_or(ByondValue::NULL, ByondValue::new_string))
		.collect();
	let mut matches = Vec::new();
	let mut groups = Vec::with_capacity(names.len());
	for captures in regex.captures_iter(input) {
		let Some(full_match) = captures.get(0) else {
			continue;
		};
		groups.clear();
		for (idx, capture) in captures.iter().enumerate() {
			let Some(capture) = capture else {
				continue;
			};
			let group = ByondValue::new("/datum/regex_capture_group", [
				names[idx].clone(),
				(capture.start() + 1).to_byond()?,
				(capture.end() + 1).to_byond()?,
				ByondValue::new_string(capture.as_str()),
			])?;
			groups.push(group);
		}
		let found = ByondValue::new("/datum/regex_match", [
			ByondValue::new_string(full_match.as_str()),
			(full_match.start() + 1).to_byond()?,
			(full_match.end() + 1).to_byond()?,
			groups.to_byond()?,
		])?;
		matches.push(found);
	}
	matches.to_byond()
}
