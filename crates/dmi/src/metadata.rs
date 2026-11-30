// SPDX-License-Identifier: MPL-2.0

use crate::{error_message, read_image, write_rgba_png};
use dmi::icon::{Icon, IconState};
use meowtonin::{ByondError, ByondResult, ByondValue, ToByond, byond_fn};
use std::{
	fs::File,
	io::BufReader,
	path::{Path, PathBuf},
};

/// Lists the icon state names in a .dmi file without decoding its pixels.
/// Runtimes if the file can't be read or has no DMI metadata.
#[byond_fn(name = "aneri_raw_dmi_read_states")]
pub fn dmi_read_states(path: PathBuf) -> ByondResult<Vec<String>> {
	let icon = load_meta(&path)?;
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
pub fn dmi_read_metadata(path: PathBuf) -> ByondResult<Vec<(&'static str, ByondValue)>> {
	let icon = load_meta(&path)?;
	let states = icon
		.states
		.iter()
		.map(state_to_byond)
		.collect::<ByondResult<Vec<_>>>()?;
	Ok(vec![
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
pub fn dmi_inject_metadata(path: PathBuf, metadata: ByondValue) -> ByondResult<()> {
	let text = metadata_text(&metadata)?;
	let image = read_image(&path)?.into_rgba8();
	write_rgba_png(&path, image.width(), image.height(), &image, Some(text))
}

fn load_meta(path: &Path) -> ByondResult<Icon> {
	let file = File::open(path)
		.map(BufReader::new)
		.map_err(ByondError::boxed)?;
	Icon::load_meta(file).map_err(ByondError::boxed)
}

fn state_to_byond(state: &IconState) -> ByondResult<ByondValue> {
	vec![
		("name", state.name.to_byond()?),
		("dirs", state.dirs.to_byond()?),
		("delay", state.delay.to_byond()?),
		("rewind", state.rewind.to_byond()?),
		("movement", state.movement.to_byond()?),
		(
			"loop_count",
			Option::<u32>::from(state.loop_flag).to_byond()?,
		),
		(
			"hotspot",
			state
				.hotspot
				.map(|hotspot| [hotspot.x, hotspot.y, 1])
				.to_byond()?,
		),
	]
	.to_byond()
}

fn metadata_text(metadata: &ByondValue) -> ByondResult<String> {
	let width = metadata.read_list_index::<_, u32>(&"width")?;
	let height = metadata.read_list_index::<_, u32>(&"height")?;
	let states = metadata.read_list_index::<_, Vec<ByondValue>>(&"states")?;

	let mut lines = vec![
		"# BEGIN DMI".to_owned(),
		"version = 4.0".to_owned(),
		format!("\twidth = {width}"),
		format!("\theight = {height}"),
	];
	for state in &states {
		let name = state.read_list_index::<_, String>(&"name")?;
		let dirs = state.read_list_index::<_, u8>(&"dirs")?;
		if !matches!(dirs, 1 | 4 | 8) {
			return Err(error_message(format!(
				"state \"{name}\" has invalid dir count (expected 1, 4, or 8, got {dirs})"
			)));
		}
		let delay = state.read_list_index::<_, Option<Vec<f32>>>(&"delay")?;
		lines.push(format!(
			"state = \"{}\"",
			name.replace('\\', "\\\\").replace('"', "\\\"")
		));
		lines.push(format!("\tdirs = {dirs}"));
		lines.push(format!("\tframes = {}", delay.as_ref().map_or(1, Vec::len)));
		if let Some(delay) = &delay {
			let delay = delay.iter().map(f32::to_string).collect::<Vec<_>>();
			lines.push(format!("\tdelay = {}", delay.join(",")));
		}
		if state.read_list_index::<_, bool>(&"rewind")? {
			lines.push("\trewind = 1".to_owned());
		}
		if state.read_list_index::<_, bool>(&"movement")? {
			lines.push("\tmovement = 1".to_owned());
		}
		if let Some(loop_count) = state
			.read_list_index::<_, Option<u32>>(&"loop_count")?
			.filter(|&loop_count| loop_count > 0)
		{
			lines.push(format!("\tloop = {loop_count}"));
		}
		if let Some(hotspot) = state.read_list_index::<_, Option<Vec<u32>>>(&"hotspot")? {
			let [x, y, ..] = hotspot.as_slice() else {
				return Err(error_message(format!(
					"state \"{name}\" has a hotspot without an x and y"
				)));
			};
			lines.push(format!("\thotspot = {x},{y},1"));
		}
	}
	lines.push("# END DMI".to_owned());
	lines.push(String::new());
	Ok(lines.join("\n"))
}
