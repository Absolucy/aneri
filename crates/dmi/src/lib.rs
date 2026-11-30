// SPDX-License-Identifier: MPL-2.0

mod metadata;

use image::{DynamicImage, ImageFormat, imageops::FilterType};
use meowtonin::{ByondError, ByondResult, byond_fn};
use std::{
	fs::{File, create_dir_all},
	io::{BufReader, BufWriter},
	path::{Path, PathBuf},
};

const METADATA_KEYWORD: &str = "Description";

/// Removes the icon states from a .dmi and saves it over the original file, leaving a plain PNG.
/// The output is always 8-bit RGBA, so a paletted file gets bigger.
/// Runtimes if the file can't be read or written.
#[byond_fn]
pub fn dmi_strip_metadata(path: PathBuf) -> ByondResult<()> {
	let image = read_image(&path)?.into_rgba8();
	write_rgba_png(&path, image.width(), image.height(), &image, None)
}

/// Writes a new PNG from a string of pixels, left to right then top to bottom.
/// Each pixel is `#rrggbb` or `#rrggbbaa` in hex, so a 2x1 image is `"#ff0000#00ff0080"`.
/// Creates any missing folders on the way to `path`.
/// Runtimes if a pixel is malformed or there aren't exactly `width * height` of them.
#[byond_fn]
pub fn dmi_create_png(path: PathBuf, width: u32, height: u32, data: String) -> ByondResult<()> {
	let rgba = parse_pixels(&data)?;
	if width == 0 || height == 0 || u64::from(width) * u64::from(height) * 4 != rgba.len() as u64 {
		return Err(error_message(format!(
			"expected {width}x{height} pixels, got {}",
			rgba.len() / 4
		)));
	}
	if let Some(folder) = path.parent() {
		create_dir_all(folder).map_err(ByondError::boxed)?;
	}
	write_rgba_png(&path, width, height, &rgba, None)
}

/// Resizes a PNG or DMI and saves it over the original file.
/// For a DMI, `width` and `height` are the size of each frame, and the icon states are kept.
/// For a plain PNG, they're the size of the whole image.
/// Runtimes if the file can't be read or written.
#[byond_fn]
pub fn dmi_resize_png(
	path: PathBuf,
	width: u32,
	height: u32,
	/// One of the `ANERI_RESIZE_*` defines:
	/// `catmull`, `triangle`, `gaussian` or `lanczos3`.
	/// Anything else is nearest-neighbor.
	filter: Option<String>,
) -> ByondResult<()> {
	let metadata = read_metadata(&path)?;
	let image = read_image(&path)?;
	let filter = match filter.as_deref() {
		Some("catmull") => FilterType::CatmullRom,
		Some("triangle") => FilterType::Triangle,
		Some("gaussian") => FilterType::Gaussian,
		Some("lanczos3") => FilterType::Lanczos3,
		_ => FilterType::Nearest,
	};
	let (sheet_width, sheet_height, metadata) = match metadata {
		Some(metadata) => {
			let columns = image.width() / frame_size(&metadata, "width")?;
			let rows = image.height() / frame_size(&metadata, "height")?;
			let metadata = set_frame_size(&metadata, width, height);
			(columns * width, rows * height, Some(metadata))
		}
		None => (width, height, None),
	};
	let image = image
		.resize_exact(sheet_width, sheet_height, filter)
		.into_rgba8();
	write_rgba_png(&path, sheet_width, sheet_height, &image, metadata)
}

fn read_image(path: &Path) -> ByondResult<DynamicImage> {
	let file = File::open(path)
		.map(BufReader::new)
		.map_err(ByondError::boxed)?;
	image::load(file, ImageFormat::Png).map_err(ByondError::boxed)
}

fn write_rgba_png(
	path: &Path,
	width: u32,
	height: u32,
	rgba: &[u8],
	metadata: Option<String>,
) -> ByondResult<()> {
	let file = File::create(path)
		.map(BufWriter::new)
		.map_err(ByondError::boxed)?;
	let mut encoder = png::Encoder::new(file, width, height);
	encoder.set_color(png::ColorType::Rgba);
	encoder.set_depth(png::BitDepth::Eight);
	if let Some(metadata) = metadata {
		encoder
			.add_ztxt_chunk(METADATA_KEYWORD.to_owned(), metadata)
			.map_err(ByondError::boxed)?;
	}
	let mut writer = encoder.write_header().map_err(ByondError::boxed)?;
	writer.write_image_data(rgba).map_err(ByondError::boxed)?;
	writer.finish().map_err(ByondError::boxed)
}

fn parse_pixels(data: &str) -> ByondResult<Vec<u8>> {
	let mut rgba = Vec::new();
	for pixel in data.split('#').skip(1) {
		let digits = pixel
			.chars()
			.map(|digit| {
				digit
					.to_digit(16)
					.and_then(|digit| u8::try_from(digit).ok())
			})
			.collect::<Option<Vec<u8>>>()
			.filter(|digits| matches!(digits.len(), 6 | 8))
			.ok_or_else(|| error_message(format!("invalid pixel \"#{pixel}\"")))?;
		let (pairs, _) = digits.as_chunks::<2>();
		rgba.extend(pairs.iter().map(|&[high, low]| (high << 4) | low));
		if digits.len() == 6 {
			rgba.push(u8::MAX);
		}
	}
	Ok(rgba)
}

fn error_message(message: impl Into<String>) -> ByondError {
	ByondError::Boxed(Box::<dyn std::error::Error + Send + Sync>::from(
		message.into(),
	))
}

/// The DMI metadata text, or `None` for a plain PNG.
fn read_metadata(path: &Path) -> ByondResult<Option<String>> {
	let file = File::open(path)
		.map(BufReader::new)
		.map_err(ByondError::boxed)?;
	let reader = png::Decoder::new(file)
		.read_info()
		.map_err(ByondError::boxed)?;
	for chunk in &reader.info().compressed_latin1_text {
		if chunk.keyword != METADATA_KEYWORD {
			continue;
		}
		let text = chunk.get_text().map_err(ByondError::boxed)?;
		if text.contains("# BEGIN DMI") {
			return Ok(Some(text));
		}
	}
	Ok(None)
}

fn frame_size(metadata: &str, key: &str) -> ByondResult<u32> {
	metadata
		.lines()
		.find_map(|line| {
			line.trim()
				.strip_prefix(key)?
				.strip_prefix(" = ")?
				.parse()
				.ok()
		})
		.filter(|&size| size > 0)
		.ok_or_else(|| error_message(format!("dmi metadata has no valid {key}")))
}

fn set_frame_size(metadata: &str, width: u32, height: u32) -> String {
	metadata
		.split('\n')
		.map(|line| match line.trim() {
			trimmed if trimmed.starts_with("width = ") => format!("\twidth = {width}"),
			trimmed if trimmed.starts_with("height = ") => format!("\theight = {height}"),
			_ => line.to_owned(),
		})
		.collect::<Vec<_>>()
		.join("\n")
}
