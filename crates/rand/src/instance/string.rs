// SPDX-License-Identifier: MPL-2.0
use super::{INSTANCES, dispatcher::dispatch_rng};
use crate::shared;
use aneri_core::ByondSlotKey;
use meowtonin::{ByondValue, byond_fn};

/// `aneri_rand_string` on a `/datum/rng`.
/// Null if the generator was deleted.
#[byond_fn(name = "aneri_raw_instanced_random_string_alphanumeric")]
pub fn instanced_random_string_alphanumeric(
	key_high: f32,
	key_low: f32,
	length: usize,
) -> Option<ByondValue> {
	INSTANCES.with_mut(ByondSlotKey::from_halves(key_high, key_low), |rng| {
		dispatch_rng!(rng, |rng| {
			shared::random_string_alphanumeric(rng, length)
		})
	})
}

/// `aneri_rand_replace_chars_prob` on a `/datum/rng`.
/// Null if the generator was deleted.
#[byond_fn(name = "aneri_raw_instanced_replace_chars_prob")]
pub fn instanced_replace_chars_prob(
	key_high: f32,
	key_low: f32,
	input: &str,
	replacement: &str,
	prob: f32,
	skip_whitespace: Option<bool>,
) -> Option<ByondValue> {
	INSTANCES.with_mut(ByondSlotKey::from_halves(key_high, key_low), |rng| {
		dispatch_rng!(rng, |rng| {
			shared::replace_chars_prob(rng, input, replacement, prob, skip_whitespace)
		})
	})
}
