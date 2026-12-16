// SPDX-License-Identifier: MPL-2.0
use super::{INSTANCES, dispatcher::dispatch_rng};
use crate::shared;
use aneri_core::ByondSlotKey;
use meowtonin::byond_fn;
use rand::{
	RngExt,
	distr::{Distribution, StandardUniform},
};

fn rand_impl<Output>(key_high: f32, key_low: f32) -> Option<Output>
where
	StandardUniform: Distribution<Output>,
{
	INSTANCES.with_mut(ByondSlotKey::from_halves(key_high, key_low), |rng| {
		dispatch_rng!(rng, |rng| rng.random())
	})
}

/// `aneri_rand_byte` on a `/datum/rng`.
/// Null if the generator was deleted.
#[byond_fn(name = "aneri_raw_instanced_random_byte")]
pub fn instanced_random_byte(key_high: f32, key_low: f32) -> Option<u8> {
	rand_impl(key_high, key_low)
}

/// `aneri_rand_float` on a `/datum/rng`.
/// Null if the generator was deleted.
#[byond_fn(name = "aneri_raw_instanced_random_float")]
pub fn instanced_random_float(key_high: f32, key_low: f32) -> Option<f32> {
	rand_impl(key_high, key_low)
}

/// `aneri_rand_uint` on a `/datum/rng`.
/// Null if the generator was deleted.
#[byond_fn(name = "aneri_raw_instanced_random_int_unsigned")]
pub fn instanced_random_int_unsigned(key_high: f32, key_low: f32) -> Option<f32> {
	rand_impl::<u32>(key_high, key_low).map(|num| num as f32)
}

/// `aneri_rand_int` on a `/datum/rng`.
/// Null if the generator was deleted.
#[byond_fn(name = "aneri_raw_instanced_random_int_signed")]
pub fn instanced_random_int_signed(key_high: f32, key_low: f32) -> Option<f32> {
	rand_impl::<i32>(key_high, key_low).map(|num| num as f32)
}

/// `aneri_rand_ranged_uint` on a `/datum/rng`.
/// Null if the generator was deleted.
#[byond_fn(name = "aneri_raw_instanced_random_range_int_unsigned")]
pub fn instanced_random_range_int_unsigned(
	key_high: f32,
	key_low: f32,
	min: u32,
	max: u32,
) -> Option<u32> {
	INSTANCES.with_mut(ByondSlotKey::from_halves(key_high, key_low), |rng| {
		dispatch_rng!(rng, |rng| {
			shared::random_range_int_unsigned(rng, min, max)
		})
	})
}

/// `aneri_rand_ranged_int` on a `/datum/rng`.
/// Null if the generator was deleted.
#[byond_fn(name = "aneri_raw_instanced_random_range_int_signed")]
pub fn instanced_random_range_int_signed(
	key_high: f32,
	key_low: f32,
	min: i32,
	max: i32,
) -> Option<i32> {
	INSTANCES.with_mut(ByondSlotKey::from_halves(key_high, key_low), |rng| {
		dispatch_rng!(rng, |rng| shared::random_range_int_signed(rng, min, max))
	})
}
