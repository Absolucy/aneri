// SPDX-License-Identifier: MPL-2.0

use crate::{error_message, read_image, write_rgba_png};
use dmi::icon::{Icon, IconState};
use meowtonin::{ByondError, ByondResult, ByondValue, ByondValueType, ToByond, byond_fn};
use std::{borrow::Cow, fmt::Write as _, fs::File, io::BufReader, path::Path};

struct StateKeys {
	name: ByondValue,
	dirs: ByondValue,
	delay: ByondValue,
	rewind: ByondValue,
	movement: ByondValue,
	loop_count: ByondValue,
	hotspot: ByondValue,
}

impl StateKeys {
	fn new() -> Self {
		Self {
			name: ByondValue::new_string("name"),
			dirs: ByondValue::new_string("dirs"),
			delay: ByondValue::new_string("delay"),
			rewind: ByondValue::new_string("rewind"),
			movement: ByondValue::new_string("movement"),
			loop_count: ByondValue::new_string("loop_count"),
			hotspot: ByondValue::new_string("hotspot"),
		}
	}
}

/// Lists the icon state names in a .dmi file without decoding its pixels.
/// Runtimes if the file can't be read or has no DMI metadata.
#[byond_fn(name = "aneri_raw_dmi_read_states")]
pub fn dmi_read_states(path: &Path) -> ByondResult<Vec<String>> {
	let icon = load_meta(path)?;
	Ok(icon.states.into_iter().map(|state| state.name).collect())
}

/// Reads the size and icon states of a .dmi file without decoding its pixels.
/// Runtimes if the file can't be read or has no DMI metadata.
/// Returns an assoc list in the format `dmi_inject_metadata` takes:
/// ```text
/// list(
///     "width" = number,
///     "height" = number,
///     "states" = list(list(
///         "name" = string,
///         "dirs" = 1 | 4 | 8,
///         "delay" = list(number, ...) or null,
///         "rewind" = TRUE | FALSE,
///         "movement" = TRUE | FALSE,
///         "loop_count" = number or null for forever,
///         "hotspot" = list(x, y, 1) or null,
///     ), ...),
/// )
/// ```
#[byond_fn(name = "aneri_raw_dmi_read_metadata")]
pub fn dmi_read_metadata(path: &Path) -> ByondResult<[(&'static str, ByondValue); 3]> {
	let icon = load_meta(path)?;
	let keys = StateKeys::new();
	let mut states = Vec::with_capacity(icon.states.len());
	for state in &icon.states {
		states.push(state_to_byond(state, &keys)?);
	}
	Ok([
		("width", icon.width.to_byond()?),
		("height", icon.height.to_byond()?),
		("states", states.to_byond()?),
	])
}

/// Replaces the icon states of a PNG or .dmi with `metadata`, saving over the original file.
/// `metadata` is a list in the format `dmi_read_metadata` returns.
/// `delay`, `rewind`, `movement`, `loop_count` and `hotspot` can be left out.
/// The output is always 8-bit RGBA, so a paletted file gets bigger.
/// Runtimes if the file can't be read or written, or `metadata` is malformed.
#[byond_fn]
pub fn dmi_inject_metadata(path: &Path, metadata: &ByondValue) -> ByondResult<()> {
	let text = metadata_text(metadata)?;
	let image = read_image(path)?.into_rgba8();
	write_rgba_png(path, image.width(), image.height(), &image, Some(text))
}

fn load_meta(path: &Path) -> ByondResult<Icon> {
	let file = File::open(path)
		.map(BufReader::new)
		.map_err(ByondError::boxed)?;
	Icon::load_meta(file).map_err(ByondError::boxed)
}

fn state_to_byond(state: &IconState, keys: &StateKeys) -> ByondResult<ByondValue> {
	[
		(&keys.name, state.name.to_byond()?),
		(&keys.dirs, state.dirs.to_byond()?),
		(&keys.delay, state.delay.to_byond()?),
		(&keys.rewind, state.rewind.to_byond()?),
		(&keys.movement, state.movement.to_byond()?),
		(
			&keys.loop_count,
			Option::<u32>::from(state.loop_flag).to_byond()?,
		),
		(
			&keys.hotspot,
			state
				.hotspot
				.map(|hotspot| [hotspot.x, hotspot.y, 1])
				.to_byond()?,
		),
	]
	.to_byond()
}

fn push_escaped_name(out: &mut String, name: &str) {
	if !name.contains(['\\', '"']) {
		out.push_str(name);
		return;
	}
	for ch in name.chars() {
		if ch == '\\' || ch == '"' {
			out.push('\\');
		}
		out.push(ch);
	}
}

fn metadata_text(metadata: &ByondValue) -> ByondResult<String> {
	let width = metadata.read_list_index::<u32>(&"width")?;
	let height = metadata.read_list_index::<u32>(&"height")?;
	let states = metadata.read_list_index::<Vec<ByondValue>>(&"states")?;
	let keys = StateKeys::new();

	let mut out = String::with_capacity(64 + states.len() * 64);
	let _ = writeln!(
		out,
		"# BEGIN DMI\nversion = 4.0\n\twidth = {width}\n\theight = {height}"
	);
	for state in &states {
		let name_val = state.read_list_index::<ByondValue>(&keys.name)?;
		if !matches!(
			name_val.get_type(),
			ByondValueType::String | ByondValueType::Null
		) {
			return Err(ByondError::InvalidConversion {
				expected: Cow::Borrowed("string"),
				got: name_val.get_type().name(),
			});
		}
		let dirs = state.read_list_index::<u8>(&keys.dirs)?;
		if !matches!(dirs, 1 | 4 | 8) {
			let name = if name_val.is_null() {
				String::new()
			} else {
				name_val.get_string()?
			};
			return Err(error_message(format!(
				"state \"{name}\" has invalid dir count (expected 1, 4, or 8, got {dirs})"
			)));
		}
		let delay = state.read_list_index::<Option<Vec<f32>>>(&keys.delay)?;
		out.push_str("state = \"");
		if !name_val.is_null() {
			name_val.with_str(|name| push_escaped_name(&mut out, name))?;
		}
		let _ = writeln!(
			out,
			"\"\n\tdirs = {dirs}\n\tframes = {}",
			delay.as_ref().map_or(1, Vec::len)
		);
		if let Some(delay) = &delay {
			out.push_str("\tdelay = ");
			for (idx, value) in delay.iter().enumerate() {
				if idx > 0 {
					out.push(',');
				}
				let _ = write!(out, "{value}");
			}
			out.push('\n');
		}
		if state.read_list_index::<bool>(&keys.rewind)? {
			out.push_str("\trewind = 1\n");
		}
		if state.read_list_index::<bool>(&keys.movement)? {
			out.push_str("\tmovement = 1\n");
		}
		if let Some(loop_count) = state
			.read_list_index::<Option<u32>>(&keys.loop_count)?
			.filter(|&loop_count| loop_count > 0)
		{
			let _ = writeln!(out, "\tloop = {loop_count}");
		}
		if let Some(hotspot) = state.read_list_index::<Option<Vec<u32>>>(&keys.hotspot)? {
			let [x, y, ..] = hotspot.as_slice() else {
				let name = name_val.get_string()?;
				return Err(error_message(format!(
					"state \"{name}\" has a hotspot without an x and y"
				)));
			};
			let _ = writeln!(out, "\thotspot = {x},{y},1");
		}
	}
	out.push_str("# END DMI\n");
	Ok(out)
}
