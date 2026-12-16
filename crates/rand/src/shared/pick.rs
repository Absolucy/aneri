// SPDX-License-Identifier: MPL-2.0
use meowtonin::{ByondResult, ByondValue};
use rand::{Rng, RngExt};

pub(crate) fn pick<Gen>(rng: &mut Gen, options: &ByondValue) -> ByondResult<ByondValue>
where
	Gen: Rng,
{
	if !options.is_list() {
		return Ok(ByondValue::NULL);
	}
	let length = options.length()?;
	match length {
		0 => return Ok(ByondValue::NULL),
		1 => return options.read_list_index(&1),
		_ => {}
	}
	let idx = rng.random_range::<usize, _>(1..=length);
	options.read_list_index(&idx)
}

fn valid_weight(value: &ByondValue) -> Option<f64> {
	value
		.get_number()
		.ok()
		.filter(|&weight| weight.is_normal() && weight.is_sign_positive())
		.map(f64::from)
}

fn pick_weighted_index<Gen>(rng: &mut Gen, pairs: &[[ByondValue; 2]]) -> Option<usize>
where
	Gen: Rng,
{
	let mut total = 0.0_f64;
	let mut valid_count = 0usize;
	let mut last_valid = 0usize;
	for (idx, [_, weight]) in pairs.iter().enumerate() {
		if let Some(weight) = valid_weight(weight) {
			total += weight;
			valid_count += 1;
			last_valid = idx;
		}
	}
	match valid_count {
		0 => return None,
		1 => return Some(last_valid),
		_ => {}
	}
	if !total.is_finite() || total <= 0.0 {
		return None;
	}
	let mut target = rng.random_range(0.0..total);
	for (idx, [_, weight]) in pairs.iter().enumerate() {
		if let Some(weight) = valid_weight(weight) {
			if target < weight {
				return Some(idx);
			}
			target -= weight;
		}
	}
	Some(last_valid)
}

pub(crate) fn pick_weighted<Gen>(rng: &mut Gen, options: &ByondValue) -> ByondResult<ByondValue>
where
	Gen: Rng,
{
	if !options.is_list() {
		return Ok(ByondValue::NULL);
	}
	let length = options.length()?;
	match length {
		0 => return Ok(ByondValue::NULL),
		1 => return options.read_list_index(&1),
		_ => {}
	}
	let mut pairs = options.read_assoc_list()?;
	let Some(idx) = pick_weighted_index(rng, &pairs) else {
		return Ok(ByondValue::NULL);
	};
	let [value, _] = pairs.swap_remove(idx);
	Ok(value)
}

#[cfg(test)]
mod tests {
	use super::pick_weighted_index;
	use meowtonin::ByondValue;
	use rand::{SeedableRng, rngs::SmallRng};

	fn num(n: f32) -> ByondValue {
		ByondValue::new_num(n)
	}

	fn pair(key: f32, weight: ByondValue) -> [ByondValue; 2] {
		[num(key), weight]
	}

	#[test]
	fn weighted_skips_invalid_and_respects_weights() {
		let mut rng = SmallRng::seed_from_u64(42);
		let invalid = [
			pair(1.0, ByondValue::NULL),
			pair(2.0, num(0.0)),
			pair(3.0, num(-5.0)),
		];
		assert_eq!(pick_weighted_index(&mut rng, &invalid), None);

		let single = [
			pair(1.0, ByondValue::NULL),
			pair(2.0, num(3.5)),
			pair(3.0, num(-1.0)),
		];
		assert_eq!(pick_weighted_index(&mut rng, &single), Some(1));

		let weighted = [
			pair(0.0, num(1.0)),
			pair(1.0, ByondValue::NULL),
			pair(2.0, num(3.0)),
		];
		let mut counts = [0usize; 3];
		for _ in 0..4000 {
			counts[pick_weighted_index(&mut rng, &weighted).unwrap()] += 1;
		}
		assert_eq!(counts[1], 0);
		assert!(counts[2] > counts[0] * 2);
	}
}
