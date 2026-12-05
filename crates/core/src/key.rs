// SPDX-License-Identifier: MPL-2.0
use meowtonin::{ByondResult, ByondValue, FromByond};
use slotmap::{Key, KeyData, new_key_type};

new_key_type! { pub struct ByondSlotKey; }

impl ByondSlotKey {
	const HIGH_VAR: &'static str = "__aneri_key_high";
	const LOW_VAR: &'static str = "__aneri_key_low";

	pub fn from_halves(high: f32, low: f32) -> Self {
		let (high, low) = (high.to_bits(), low.to_bits());
		KeyData::from_ffi(((high as u64) << 32) | (low as u64)).into()
	}

	pub fn save(&self, value: &ByondValue) -> ByondResult<()> {
		let data = self.data().as_ffi();
		value.write_var(Self::HIGH_VAR, f32::from_bits((data >> 32) as u32))?;
		value.write_var(Self::LOW_VAR, f32::from_bits((data & 0xFFFFFFFF) as u32))?;
		Ok(())
	}
}

impl FromByond for ByondSlotKey {
	fn from_byond(value: ByondValue) -> ByondResult<Self> {
		Self::from_byond_ref(&value)
	}

	fn from_byond_ref(value: &ByondValue) -> ByondResult<Self> {
		Ok(Self::from_halves(
			value.read_var(Self::HIGH_VAR)?,
			value.read_var(Self::LOW_VAR)?,
		))
	}
}
