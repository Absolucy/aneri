// SPDX-License-Identifier: MPL-2.0
use super::{INSTANCES, dispatcher::dispatch_rng};
use crate::shared;
use aneri_core::ByondSlotKey;
use meowtonin::{ByondResult, ByondValue, byond_fn};

/// `aneri_rand_pick` on a `/datum/rng`.
/// Null if the generator was deleted.
#[byond_fn(name = "aneri_raw_instanced_pick")]
pub fn instanced_pick(
	key_high: f32,
	key_low: f32,
	options: &ByondValue,
) -> ByondResult<Option<ByondValue>> {
	INSTANCES
		.with_mut(ByondSlotKey::from_halves(key_high, key_low), |rng| {
			dispatch_rng!(rng, |rng| shared::pick(rng, options))
		})
		.transpose()
}

/// `aneri_rand_pick_weighted` on a `/datum/rng`.
/// Null if the generator was deleted.
#[byond_fn(name = "aneri_raw_instanced_pick_weighted")]
pub fn instanced_pick_weighted(
	key_high: f32,
	key_low: f32,
	options: &ByondValue,
) -> ByondResult<Option<ByondValue>> {
	INSTANCES
		.with_mut(ByondSlotKey::from_halves(key_high, key_low), |rng| {
			dispatch_rng!(rng, |rng| shared::pick_weighted(rng, options))
		})
		.transpose()
}
