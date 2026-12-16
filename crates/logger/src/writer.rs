// SPDX-License-Identifier: MPL-2.0
use crate::message::LogMessage;
use crossbeam_channel::Receiver;
use std::{
	borrow::Cow,
	fs::OpenOptions,
	io::{BufWriter, Write},
	path::PathBuf,
};
use thread_counter::Ticket;
use thread_priority::{ThreadBuilderExt, ThreadPriority};
use time::{OffsetDateTime, format_description::BorrowedFormatItem};

/// Default stack size for logger threads (128 KiB)
pub const DEFAULT_STACK_SIZE: usize = 128 * 1024;

static TIMESTAMP_FORMATTER: &[BorrowedFormatItem] = time::macros::format_description!(
	"[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:3]"
);

fn log_thread(path: PathBuf, rx: Receiver<LogMessage>, _ticket: Ticket) {
	let mut file = OpenOptions::new()
		.append(true)
		.create(true)
		.open(&path)
		.map(BufWriter::new)
		.unwrap_or_else(|err| panic!("failed to open log file at {}: {err:?}", path.display()));
	while let Ok(log) = rx.recv() {
		write_message(&mut file, &log);
		while let Ok(log) = rx.try_recv() {
			write_message(&mut file, &log);
		}
		let _ = file.flush();
	}
	file.into_inner()
		.expect("failed to collapse")
		.sync_all()
		.expect("failed to sync log file");
}

/// `Byond_ToString` hands over text macros like `\improper` as raw byte pairs,
/// so drop them instead of letting them turn into U+FFFD.
fn log_text(bytes: &[u8]) -> Cow<'_, str> {
	if let Ok(text) = std::str::from_utf8(bytes) {
		return Cow::Borrowed(text);
	}
	let mut stripped = Vec::with_capacity(bytes.len());
	let mut rest = bytes;
	while let Some(idx) = rest.iter().position(|&byte| byte == 0xFF) {
		stripped.extend_from_slice(&rest[..idx]);
		match rest.get(idx + 1) {
			// the only pairs BYOND stores as macros: FF FF, or FF and a byte below '.'
			Some(&code) if code == 0xFF || (0x01..0x2E).contains(&code) => rest = &rest[idx + 2..],
			_ => {
				stripped.push(0xFF);
				rest = &rest[idx + 1..];
			}
		}
	}
	stripped.extend_from_slice(rest);
	Cow::Owned(String::from_utf8_lossy(&stripped).into_owned())
}

fn write_message(file: &mut impl Write, log: &LogMessage) {
	let message = log_text(&log.message);
	if let Some(timestamp) = log.timestamp {
		let mut lines = message.lines();
		if let Some(first) = lines.next() {
			let _ = file.write_all(b"[");
			let _ = OffsetDateTime::from(timestamp).format_into(file, TIMESTAMP_FORMATTER);
			let _ = file.write_all(b"] ");
			let _ = file.write_all(first.as_bytes());
			let _ = file.write_all(b"\n");
			for line in lines {
				let _ = file.write_all(b" - ");
				let _ = file.write_all(line.as_bytes());
				let _ = file.write_all(b"\n");
			}
		}
	} else {
		let _ = file.write_all(message.as_bytes());
	}
}

/// Spawns a thread that writes log messages to the specified path.
/// This thread will stop whenever the sender is dropped, after synchronizing
/// the opened log file.
pub(crate) fn spawn_log_thread(path: PathBuf, rx: Receiver<LogMessage>) {
	let ticket = crate::counter::take_thread_ticket();
	// Spawned with min priority in order to avoid potential performance impact
	// to the actual server.
	std::thread::Builder::new()
		.name(format!("aneri logger [{}]", path.display()))
		.stack_size(DEFAULT_STACK_SIZE)
		.spawn_with_priority(ThreadPriority::Min, move |_| log_thread(path, rx, ticket))
		.expect("failed to spawn logger thread");
}

#[cfg(test)]
mod tests {
	use super::log_text;
	use std::borrow::Cow;

	#[test]
	fn valid_text_is_borrowed() {
		assert!(matches!(
			log_text("hi ✨".as_bytes()),
			Cow::Borrowed("hi ✨")
		));
	}

	#[test]
	fn strips_macro_pairs() {
		assert_eq!(log_text(b"\xFF\x01APC and \xFF\xFFx"), "APC and x");
	}

	#[test]
	fn other_bad_bytes_go_lossy() {
		assert_eq!(log_text(b"a\xFFA b\xFF"), "a\u{FFFD}A b\u{FFFD}");
	}
}
