// SPDX-License-Identifier: MPL-2.0
use data_encoding::{BASE64, BASE64URL, Encoding};
use meowtonin::{ByondValue, byond_fn};

fn encode_with(encoding: &Encoding, data: &[u8]) -> ByondValue {
	ByondValue::new_string_with(|writer| {
		writer.resize(encoding.encode_len(data.len()), 0);
		encoding.encode_mut(data, writer.as_mut_bytes());
	})
}

fn decode_with(encoding: &Encoding, data: &str) -> Option<ByondValue> {
	let trimmed = data.trim().as_bytes();
	let max_len = encoding.decode_len(trimmed.len()).ok()?;
	ByondValue::try_new_string_with(|writer| {
		writer.resize(max_len, 0);
		let written = encoding
			.decode_mut(trimmed, writer.as_mut_bytes())
			.map_err(|_| ())?;
		writer.truncate(written);
		if std::str::from_utf8(writer.as_bytes()).is_err() {
			let lossy = String::from_utf8_lossy(writer.as_bytes()).into_owned();
			writer.truncate(0);
			writer.push_str(&lossy);
		}
		Ok::<(), ()>(())
	})
	.ok()
}

/// Encodes text as standard base64, with `=` padding.
#[byond_fn]
pub fn base64_encode(data: &[u8]) -> ByondValue {
	encode_with(&BASE64, data)
}

/// Decodes standard base64 (padding required) into text.
/// Bytes that aren't valid UTF-8 are replaced, so binary data won't survive.
/// Returns null if the input isn't valid base64.
#[byond_fn]
pub fn base64_decode(data: &str) -> Option<ByondValue> {
	decode_with(&BASE64, data)
}

/// Encodes text as URL-safe base64, with `=` padding.
/// It uses `-` and `_` instead of `+` and `/`.
#[byond_fn]
pub fn base64url_encode(data: &[u8]) -> ByondValue {
	encode_with(&BASE64URL, data)
}

/// Decodes URL-safe base64 (padding required) into text.
/// Bytes that aren't valid UTF-8 are replaced, so binary data won't survive.
/// Returns null if the input isn't valid base64.
#[byond_fn]
pub fn base64url_decode(data: &str) -> Option<ByondValue> {
	decode_with(&BASE64URL, data)
}
