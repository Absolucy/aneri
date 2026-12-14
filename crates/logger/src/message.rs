// SPDX-License-Identifier: MPL-2.0
use time::OffsetDateTime;

/// A log message and a timestamp of when it was logged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LogMessage {
	/// The time the message was logged.
	pub timestamp: OffsetDateTime,
	/// Raw BYOND text, decoded on the writer thread to keep it off the main thread.
	pub message: Vec<u8>,
	/// Whether to format the message or not.
	pub format: bool,
}

impl LogMessage {
	/// Creates a new log message at the current in time.
	pub fn new(message: Vec<u8>, format: bool) -> Self {
		let timestamp = OffsetDateTime::now_utc();
		Self {
			timestamp,
			message,
			format,
		}
	}
}
