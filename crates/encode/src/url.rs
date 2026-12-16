// SPDX-License-Identifier: MPL-2.0
use meowtonin::{ByondValue, byond_fn};

/// Encodes text for a URL query string or form body.
/// Spaces become `+`.
#[byond_fn]
pub fn url_encode(data: &[u8]) -> ByondValue {
	ByondValue::new_string_with(|writer| {
		writer.reserve(data.len());
		for chunk in form_urlencoded::byte_serialize(data) {
			writer.push_str(chunk);
		}
	})
}

fn decode_url_into(encoded: &[u8], mut push: impl FnMut(&str)) {
	for (idx, segment) in encoded.split(|&byte| byte == b'+').enumerate() {
		if idx > 0 {
			push(" ");
		}
		push(&percent_encoding::percent_decode(segment).decode_utf8_lossy());
	}
}

/// Decodes a URL-encoded string, turning `+` into a space.
/// Never fails: bad `%` sequences are left as they are.
#[byond_fn]
pub fn url_decode(encoded: &str) -> ByondValue {
	let bytes = encoded.as_bytes();
	if !bytes.iter().any(|&b| b == b'+' || b == b'%') {
		return ByondValue::new_string(encoded);
	}
	ByondValue::new_string_with(|writer| {
		writer.reserve(bytes.len());
		decode_url_into(bytes, |part| writer.push_str(part));
	})
}

#[cfg(test)]
mod tests {
	use super::decode_url_into;

	fn decode_old(encoded: &str) -> String {
		let mut bytes = encoded.as_bytes().to_vec();
		for byte in &mut bytes {
			if *byte == b'+' {
				*byte = b' ';
			}
		}
		percent_encoding::percent_decode(&bytes)
			.decode_utf8_lossy()
			.into_owned()
	}

	fn decode_new(encoded: &str) -> String {
		let mut out = String::new();
		decode_url_into(encoded.as_bytes(), |part| out.push_str(part));
		out
	}

	#[test]
	fn url_decode_matches_reference() {
		for case in [
			"",
			"plain",
			"a+b+c",
			"a%2Bb",
			"hello+%20+world%21",
			"%C3%A9+%C3+%A9",
			"%ZZ+ok+%",
			"+++",
		] {
			assert_eq!(decode_new(case), decode_old(case), "case {case:?}");
		}
	}
}
