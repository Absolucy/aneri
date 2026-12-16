// SPDX-License-Identifier: MPL-2.0
use meowtonin::{ByondValue, byond_fn};

/// Encodes text as hex, two characters per byte.
#[byond_fn]
pub fn hex_encode(
	input: &[u8],
	/// Use `A-F` instead of `a-f`, default false.
	upper: Option<bool>,
) -> ByondValue {
	ByondValue::new_string_with(|writer| {
		writer.resize(input.len() * 2, 0);
		let out = writer.as_mut_bytes();
		match upper {
			Some(true) => faster_hex::hex_encode_upper(input, out),
			_ => faster_hex::hex_encode(input, out),
		}
		.expect("hex buffer sized to 2x");
	})
}

/// Decodes hex into text.
/// Bytes that aren't valid UTF-8 are replaced, so binary data won't survive.
/// Returns null if the input isn't valid hex.
#[byond_fn]
pub fn hex_decode(input: &str) -> Option<ByondValue> {
	let trimmed = input.trim().as_bytes();
	if !trimmed.len().is_multiple_of(2) {
		return None;
	}
	if trimmed.is_empty() {
		return Some(ByondValue::new_string(""));
	}
	ByondValue::try_new_string_with(|writer| {
		writer.resize(trimmed.len() / 2, 0);
		faster_hex::hex_decode(trimmed, writer.as_mut_bytes()).map_err(|_| ())?;
		if std::str::from_utf8(writer.as_bytes()).is_err() {
			let lossy = String::from_utf8_lossy(writer.as_bytes()).into_owned();
			writer.truncate(0);
			writer.push_str(&lossy);
		}
		Ok::<(), ()>(())
	})
	.ok()
}
