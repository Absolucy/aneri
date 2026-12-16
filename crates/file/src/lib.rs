// SPDX-License-Identifier: MPL-2.0

use meowtonin::{ByondValue, byond_fn};
use std::{
	fs::{File, OpenOptions},
	io::{BufRead, BufReader, Read, Write},
	path::Path,
};

/// Whether a file or folder exists at `path`.
#[byond_fn]
pub fn file_exists(path: &Path) -> bool {
	path.exists()
}

fn read_text_normalized(path: &Path) -> Option<String> {
	let mut file = File::open(path).ok()?;
	let len = file.metadata().ok()?.len() as usize;
	// +1 so ByondValue::new_string_owned can append NUL in place without reallocating
	let mut buf = String::with_capacity(len.saturating_add(1));
	file.read_to_string(&mut buf).ok()?;
	if buf.as_bytes().contains(&b'\r') {
		buf.retain(|c| c != '\r');
	}
	Some(buf)
}

/// Reads a whole text file.
/// Every `\r` is removed, so Windows line endings come back as `\n`.
/// Returns null if the file can't be read or isn't valid UTF-8.
#[byond_fn]
pub fn file_read(path: &Path) -> Option<ByondValue> {
	read_text_normalized(path).map(ByondValue::new_string_owned)
}

/// Writes text to a file, replacing what was there.
/// Creates missing parent folders.
/// Returns false on failure.
#[byond_fn]
pub fn file_write(path: &Path, data: &[u8]) -> bool {
	aneri_core::fs::write_atomic(path, data).is_ok()
}

/// Adds text to the end of a file, creating it and any missing parent folders.
/// No newline is added.
/// Returns false on failure.
#[byond_fn]
pub fn file_append(path: &Path, data: &[u8]) -> bool {
	let file_append_impl = || -> Option<()> {
		if let Some(parent) = path.parent().filter(|parent| !parent.exists()) {
			std::fs::create_dir_all(parent).ok()?;
		}
		let mut file = OpenOptions::new()
			.create(true)
			.append(true)
			.open(path)
			.ok()?;
		file.write_all(data).ok()?;
		Some(())
	};
	file_append_impl().is_some()
}

/// Counts the `\n` characters in a file,
/// so a last line with no newline after it isn't counted.
/// Returns null if the file can't be opened.
#[byond_fn]
pub fn file_get_line_count(path: &Path) -> Option<usize> {
	let mut file = File::open(path).ok()?;
	let mut lines = 0_usize;
	let mut buffer = [0; 8192];
	while let Ok(bytes_read) = file.read(&mut buffer) {
		if bytes_read == 0 {
			break;
		}
		lines += buffer[..bytes_read].iter().filter(|&&b| b == b'\n').count();
	}
	Some(lines)
}

/// Reads one line of a file, without its line ending.
/// It reads from the start of the file every call,
/// so use `aneri_file_read` to go through a whole file.
/// Returns null if the file can't be read or is too short.
#[byond_fn]
pub fn file_seek_line(
	path: &Path,
	/// Which line, counting from 0.
	line: usize,
) -> Option<String> {
	let mut file = File::open(path).ok().map(BufReader::new)?;
	for _ in 0..line {
		if file.skip_until(b'\n').ok()? == 0 {
			return None;
		}
	}
	let mut text = String::new();
	if file.read_line(&mut text).ok()? == 0 {
		return None;
	}
	if text.ends_with('\n') {
		text.pop();
		if text.ends_with('\r') {
			text.pop();
		}
	}
	Some(text)
}

/// Deletes a file.
/// Returns false on failure, including when it didn't exist.
#[byond_fn]
pub fn file_delete(path: &Path) -> bool {
	std::fs::remove_file(path).is_ok()
}

/// Creates a folder and any missing parents.
/// Returns true if the folder exists afterwards, even if it already did.
#[byond_fn]
pub fn mkdir(path: &Path) -> bool {
	path.is_dir() || std::fs::create_dir_all(path).is_ok()
}

/// Deletes a folder and everything inside it.
/// Returns false on failure.
#[byond_fn]
pub fn rmdir(path: &Path) -> bool {
	std::fs::remove_dir_all(path).is_ok()
}

#[cfg(test)]
mod tests {
	use super::{file_append, file_get_line_count, file_write, read_text_normalized};

	#[test]
	fn read_strips_cr_and_keeps_spare_capacity() {
		let path = std::env::temp_dir().join(format!("aneri_file_test_{}.txt", std::process::id()));
		assert!(file_write(&path, b"a\r\nb\n"));
		assert!(file_append(&path, b"c\r\n"));
		assert_eq!(file_get_line_count(&path), Some(3));
		let text = read_text_normalized(&path).unwrap();
		assert_eq!(text, "a\nb\nc\n");
		assert!(text.capacity() > text.len());
		let _ = std::fs::remove_file(&path);
	}
}
