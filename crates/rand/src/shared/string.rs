// SPDX-License-Identifier: MPL-2.0
use meowtonin::ByondValue;
use rand::{
	Rng, RngExt,
	distr::{Alphanumeric, Bernoulli, Distribution},
};
use std::fmt::Write as _;

pub(crate) fn random_string_alphanumeric<Gen>(rng: &mut Gen, length: usize) -> ByondValue
where
	Gen: Rng,
{
	ByondValue::new_string_with(|writer| {
		writer.resize(length, 0);
		for byte in writer.as_mut_bytes() {
			*byte = rng.sample(Alphanumeric);
		}
	})
}

pub(crate) fn replace_chars_prob<Gen>(
	rng: &mut Gen,
	input: &str,
	replacement: &str,
	prob: f32,
	skip_whitespace: Option<bool>,
) -> ByondValue
where
	Gen: Rng,
{
	if !prob.is_normal() || !prob.is_sign_positive() {
		return ByondValue::new_string(input);
	}
	let skip_whitespace = skip_whitespace.unwrap_or(false);
	let distro =
		Bernoulli::new((prob as f64 / 100.0).clamp(0.0, 1.0)).expect("invalid probability, wtf???");
	ByondValue::new_string_with(|writer| {
		writer.reserve(input.len());
		for c in input.chars() {
			if (!skip_whitespace || !c.is_whitespace()) && distro.sample(rng) {
				writer.push_str(replacement);
			} else {
				let _ = writer.write_char(c);
			}
		}
	})
}
