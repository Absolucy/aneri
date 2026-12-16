// SPDX-License-Identifier: MPL-2.0
use meowtonin::byond_fn;
use serde::de::IgnoredAny;

/// Whether `json` is valid JSON.
/// Use DM's `json_decode()` to actually decode it.
#[byond_fn]
pub fn json_is_valid(json: &str) -> bool {
	serde_json::from_str::<IgnoredAny>(json).is_ok()
}

#[cfg(test)]
mod tests {
	use super::json_is_valid;

	#[test]
	fn validates_json() {
		assert!(json_is_valid(r#"{"a":[1,true,null,"hi"]}"#));
		assert!(!json_is_valid(r#"{"a": [1, 2,]}"#));
		assert!(!json_is_valid(""));
	}
}
