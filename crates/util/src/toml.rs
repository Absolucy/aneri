// SPDX-License-Identifier: MPL-2.0
use meowtonin::{ByondError, ByondResult, ByondValue, byond_fn};
use std::path::PathBuf;

/// Whether `toml` is a valid TOML document.
#[byond_fn]
pub fn toml_is_valid(toml: String) -> bool {
	toml::from_str::<toml::Table>(&toml).is_ok()
}

/// Whether the file at `path` is a valid TOML document.
/// Returns false if it can't be read.
#[byond_fn(name = "aneri_raw_toml_file_is_valid")]
pub fn toml_file_is_valid(path: PathBuf) -> bool {
	std::fs::read_to_string(path)
		.ok()
		.and_then(|file| toml::from_str::<toml::Table>(&file).ok())
		.is_some()
}

/// Decodes a TOML document into an assoc list.
/// Runtimes if it isn't valid TOML.
#[byond_fn]
pub fn toml_decode(toml: String) -> ByondResult<ByondValue> {
	toml::from_str::<toml::Table>(&toml)
		.map_err(ByondError::boxed)
		.and_then(|table| meowtonin_serde::serialize(&table).map_err(ByondError::boxed))
}

/// Encodes an assoc list as a TOML document.
/// Runtimes if it can't be represented as TOML, like a list holding a null.
#[byond_fn]
pub fn toml_encode(value: ByondValue) -> ByondResult<String> {
	meowtonin_serde::deserialize::<toml::Table>(value)
		.map_err(ByondError::boxed)
		.and_then(|table| toml::to_string_pretty(&table).map_err(ByondError::boxed))
}

/// Encodes an assoc list as a TOML document and writes it to `path`,
/// replacing what was there and creating missing parent folders.
/// Runtimes if it can't be represented as TOML or the write fails.
#[byond_fn(name = "aneri_raw_toml_encode_file")]
pub fn toml_encode_file(path: PathBuf, value: ByondValue) -> ByondResult<()> {
	let toml = toml_encode(value)?;
	aneri_core::fs::write_atomic(&path, toml.as_bytes()).map_err(ByondError::boxed)
}

/// Decodes a TOML file into an assoc list.
/// Runtimes if it can't be read or isn't valid TOML.
#[byond_fn(name = "aneri_raw_toml_decode_file")]
pub fn toml_decode_file(path: PathBuf) -> ByondResult<ByondValue> {
	std::fs::read_to_string(path)
		.map_err(ByondError::boxed)
		.and_then(|file| toml::from_str::<toml::Table>(&file).map_err(ByondError::boxed))
		.and_then(|table| meowtonin_serde::serialize(&table).map_err(ByondError::boxed))
}
