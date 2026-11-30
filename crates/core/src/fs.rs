// SPDX-License-Identifier: MPL-2.0

use std::{
	fs::File,
	io::{BufWriter, Result, Write},
	path::{Path, PathBuf},
};

/// Writes `data` to `path`, replacing what was there and creating missing parent folders.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
	if let Some(parent) = path.parent().filter(|parent| !parent.exists()) {
		std::fs::create_dir_all(parent)?;
	}
	// write next to it and rename over it, so a crash mid-write leaves the old file intact
	let mut tmp_path = path.as_os_str().to_owned();
	tmp_path.push(".tmp");
	let tmp_path = PathBuf::from(tmp_path);
	let mut file = BufWriter::new(File::create(&tmp_path)?);
	file.write_all(data)?;
	file.into_inner()?.sync_all()?;
	std::fs::rename(&tmp_path, path)
}
