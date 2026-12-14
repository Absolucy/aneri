// SPDX-License-Identifier: MPL-2.0

pub(crate) mod counter;
pub(crate) mod format;
pub mod message;
pub mod queue;
pub mod writer;

use meowtonin::{ByondError, ByondResult, ByondValue, ByondValueType, byond_fn};
use message::LogMessage;
use std::{borrow::Cow, path::Path};

fn not_text(value: &ByondValue) -> ByondError {
	ByondError::InvalidConversion {
		expected: Cow::Borrowed("string"),
		got: value.get_type().name(),
	}
}

fn check_path(path: &ByondValue) -> ByondResult<()> {
	if path.is_string() {
		Ok(())
	} else {
		Err(not_text(path))
	}
}

fn send(path: &ByondValue, message: LogMessage) -> ByondResult<bool> {
	path.with_str(|path| queue::send(Path::new(path), message))
}

/// Queues a message to be appended to a log file.
/// A background thread does the writing, so this only waits on the disk the
/// first time a path is used, to create its folder.
/// Returns false only if the log file's writer has shut down.
#[byond_fn]
pub fn log_write(
	path: &ByondValue,
	message: &ByondValue,
	/// When true (the default), the first line gets a UTC timestamp,
	/// later lines start with ` - `, and a newline is added.
	/// False writes `message` as given, with no timestamp or newline added.
	format: Option<bool>,
) -> ByondResult<bool> {
	check_path(path)?;
	// no spare capacity on purpose: the message sits in the queue, so size it exactly
	let mut bytes = Vec::new();
	match message.get_type() {
		ByondValueType::String => message.get_string_bytes_into(&mut bytes)?,
		ByondValueType::Null => {}
		_ => return Err(not_text(message)),
	}
	send(path, LogMessage::new(bytes, format.unwrap_or(true)))
}

/// Like `aneri_log_write`, but builds the line from `template` here, so DM never
/// makes a new string for every log line.
/// Each `{}` in `template` is replaced by the next value, turned into text like `"[value]"`
/// (text macros like `\improper` are dropped). `{{` and `}}` are literal braces.
/// A `{}` with no value left is written as `{}`, and extra values are ignored.
/// The line always gets a UTC timestamp, like `aneri_log_write` with `format` true.
/// An object's `operator""` can run more than once if its text doesn't fit the buffer on the first try.
/// Returns false only if the log file's writer has shut down.
#[byond_fn(variadic)]
pub fn log_write_fmt(
	path: &ByondValue,
	/// Text with `{}` placeholders. Null is an empty template, which writes nothing.
	template: &ByondValue,
	values: &[ByondValue],
) -> ByondResult<bool> {
	// before formatting, which can run DM code
	check_path(path)?;
	let bytes = fill(template, values)?;
	send(path, LogMessage::new(bytes, true))
}

/// Like `aneri_log_write_fmt`, but the line has no timestamp.
/// The text is written as built, with a newline added at the end.
/// An empty result writes nothing.
/// Returns false only if the log file's writer has shut down.
#[byond_fn(variadic)]
pub fn log_write_fmt_no_timestamp(
	path: &ByondValue,
	/// Text with `{}` placeholders. Null is an empty template, which writes nothing.
	template: &ByondValue,
	values: &[ByondValue],
) -> ByondResult<bool> {
	check_path(path)?;
	let mut bytes = fill(template, values)?;
	if !bytes.is_empty() {
		bytes.push(b'\n');
	}
	send(path, LogMessage::new(bytes, false))
}

fn fill(template: &ByondValue, values: &[ByondValue]) -> ByondResult<Vec<u8>> {
	let mut bytes = Vec::new();
	match template.get_type() {
		ByondValueType::String => template.with_string_bytes(|template| {
			bytes.reserve(template.len() + 256);
			format::fill_template(&mut bytes, template, values)
		})??,
		ByondValueType::Null => {}
		_ => return Err(not_text(template)),
	}
	Ok(bytes)
}

/// Finishes writing every queued message, then closes all log files.
/// Waits up to 10 seconds.
/// The next `aneri_log_write` to a path opens it again.
#[byond_fn]
pub fn log_close_all() {
	queue::clear_log_queue();
}
