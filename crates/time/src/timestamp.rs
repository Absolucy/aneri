// SPDX-License-Identifier: MPL-2.0
use chrono::{FixedOffset, Local, Offset, Utc};
use meowtonin::{ByondValue, byond_fn};
use std::{
	cell::Cell,
	time::{Instant, SystemTime, UNIX_EPOCH},
};
use time::{OffsetDateTime, format_description::BorrowedFormatItem};

/*
 * so this weird shit is in fact quite a bit faster than the usual format!()
 * approach. i benchmarked it on my Ryzen 9 5900X (i686-pc-windows-msvc
 * target, to better represent actual use) this function took around 80ns on
 * average, while the usual format!() approach takes nearly 200ns on
 * average - both excluding the SystemTime::now().duration_since(UNIX_EPOCH)
 * stuff, mind you.
 *
 * all this for a microscopic improvement over the much easier
 * `format!("{:.6}", duration.as_secs_f64())`
 * but this is a very hot proc, due to logging stuff, so if it counts
 * anywhere, it'll be here, i guess?
 */
/// Seconds since 1970 in UTC, with microseconds, like `1763500000.123456`.
/// It's text because a DM number can't hold that many digits.
#[byond_fn]
pub fn unix_timestamp() -> ByondValue {
	let duration = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
	let secs = duration.as_secs();
	let mut micros = duration.subsec_micros();

	let mut buffer = [b'0'; 17];
	let mut pos = if secs == 0 {
		1
	} else {
		let mut s = secs;
		let mut p = 0;
		while s > 0 {
			unsafe { std::hint::assert_unchecked(p < 10) };
			buffer[9 - p] = (s % 10) as u8 + b'0';
			s /= 10;
			p += 1;
		}
		if p < 10 {
			buffer.copy_within(10 - p..10, 0);
		}
		p
	};

	buffer[pos] = b'.';
	pos += 1;

	for i in (0..6).rev() {
		buffer[pos + i] = (micros % 10) as u8 + b'0';
		micros /= 10;
	}
	pos += 6;

	ByondValue::new_string(&buffer[..pos])
}

static TIMESTAMP_FORMATTER: &[BorrowedFormatItem] = time::macros::format_description!(
	"[year]-[month]-[day] [hour]:[minute]:[second].[subsecond digits:3]"
);

/// The current UTC time, like `2026-11-19 14:03:27.512`.
/// Same format as the timestamps in `aneri_log_write`.
#[byond_fn]
pub fn human_readable_timestamp() -> ByondValue {
	ByondValue::new_string_with(|writer| {
		OffsetDateTime::now_utc()
			.format_into(writer, TIMESTAMP_FORMATTER)
			.unwrap_or_else(|_| unreachable!("invalid formatter?"));
	})
}

#[gnu2_tls::gnu2_tls]
static LOCAL_OFFSET: Cell<Option<(FixedOffset, Instant)>> = const { Cell::new(None) };

// stupid bullshit to work around a chrono bug that causes it to reload /etc/localtime constantly
fn local_offset() -> FixedOffset {
	LOCAL_OFFSET.with(|cache| {
		if let Some((offset, at)) = cache.get()
			&& at.elapsed().as_secs() < 60
		{
			return offset;
		}
		let offset = Local::now().offset().fix();
		cache.set(Some((offset, Instant::now())));
		offset
	})
}

/// The current time, formatted with a strftime-style string,
/// like `%Y-%m-%d %H:%M`.
/// Returns null if `offset` is out of range.
/// Runtimes on an unknown `%` code.
#[byond_fn]
pub fn format_timestamp(
	/// The codes are listed in the `chrono` crate's `strftime` docs.
	format: &str,
	/// Hours from UTC, like -5.
	/// Null uses the server's own time zone.
	offset: Option<i32>,
) -> Option<ByondValue> {
	let timezone = match offset {
		Some(offset) => FixedOffset::east_opt(offset * 3600)?,
		None => local_offset(),
	};
	Some(ByondValue::from_display(
		Utc::now().with_timezone(&timezone).format(format),
	))
}
