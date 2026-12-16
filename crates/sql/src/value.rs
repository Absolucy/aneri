// SPDX-License-Identifier: MPL-2.0
use crate::query::{ColumnKind, Failure};
use meowtonin::{ByondResult, ByondValue, StringWriter};
use mysql_async::Value;
use std::fmt::{self, Write};

pub(crate) fn to_byond(value: Value, kind: ColumnKind) -> ByondResult<ByondValue> {
	Ok(match value {
		Value::NULL => ByondValue::NULL,
		Value::Int(num) => ByondValue::new_num(num as f32),
		Value::UInt(num) => ByondValue::new_num(num as f32),
		Value::Float(num) => ByondValue::new_num(num),
		Value::Double(num) => ByondValue::new_num(num as f32),
		Value::Date(year, month, day, hour, minute, second, micros) => {
			ByondValue::new_string_with(|writer| {
				let _ = write!(writer, "{year:04}-{month:02}-{day:02}");
				if !matches!(kind, ColumnKind::Date) {
					let _ = write!(writer, " {hour:02}:{minute:02}:{second:02}");
					push_fraction(writer, micros);
				}
			})
		}
		Value::Time(negative, days, hours, minutes, seconds, micros) => {
			let sign = if negative { "-" } else { "" };
			let hours = days * 24 + u32::from(hours);
			ByondValue::new_string_with(|writer| {
				let _ = write!(writer, "{sign}{hours:02}:{minutes:02}:{seconds:02}");
				push_fraction(writer, micros);
			})
		}
		Value::Bytes(bytes) => bytes_to_byond(bytes, kind)?,
	})
}

fn push_fraction(writer: &mut StringWriter<'_>, micros: u32) {
	if micros != 0 {
		let _ = write!(writer, ".{micros:06}");
	}
}

fn bytes_to_byond(bytes: Vec<u8>, kind: ColumnKind) -> ByondResult<ByondValue> {
	match kind {
		ColumnKind::Bytes => {
			let list = ByondValue::new_list()?;
			list.write_list(bytes.into_iter().map(ByondValue::new_num))?;
			Ok(list)
		}
		ColumnKind::Decimal => match std::str::from_utf8(&bytes)
			.ok()
			.and_then(|text| text.parse::<f64>().ok())
		{
			Some(num) => Ok(ByondValue::new_num(num as f32)),
			None => Ok(text(bytes)),
		},
		ColumnKind::Bit => Ok(ByondValue::new_num(
			bytes
				.iter()
				.fold(0_u64, |acc, byte| (acc << 8) | u64::from(*byte)) as f32,
		)),
		ColumnKind::Text | ColumnKind::Date => Ok(text(bytes)),
	}
}

fn text(bytes: Vec<u8>) -> ByondValue {
	match String::from_utf8(bytes) {
		Ok(text) => ByondValue::new_string_owned(text),
		Err(err) => ByondValue::new_string(String::from_utf8_lossy(err.as_bytes()).as_bytes()),
	}
}

/// Turns one DM argument into a value the database can take.
pub(crate) fn from_byond(
	value: &ByondValue,
	what: impl FnOnce() -> String,
) -> Result<Value, Failure> {
	if value.is_null() {
		return Ok(Value::NULL);
	}
	if value.is_number() {
		let num = value
			.get_number()
			.map_err(|err| Failure::new(err.to_string()))?;
		return Ok(number(num));
	}
	if value.is_string() {
		let text = value
			.get_string()
			.map_err(|err| Failure::new(err.to_string()))?;
		return Ok(Value::Bytes(text.into_bytes()));
	}
	Err(Failure::new(format!(
		"{} is a {}, only null, text and numbers can be sent to the database",
		what(),
		value.get_type().name()
	)))
}

struct StackText {
	buf: [u8; 64],
	len: usize,
}

impl StackText {
	fn new() -> Self {
		Self {
			buf: [0; 64],
			len: 0,
		}
	}

	fn as_str(&self) -> &str {
		std::str::from_utf8(&self.buf[..self.len]).unwrap_or_default()
	}
}

impl Write for StackText {
	fn write_str(&mut self, s: &str) -> fmt::Result {
		let bytes = s.as_bytes();
		if self.buf.len() - self.len < bytes.len() {
			return Err(fmt::Error);
		}
		self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
		self.len += bytes.len();
		Ok(())
	}
}

fn number(num: f32) -> Value {
	if num.fract() == 0.0 {
		return Value::Int(num as i64);
	}
	let mut buf = StackText::new();
	let parsed = if write!(buf, "{num}").is_ok() {
		buf.as_str().parse().ok()
	} else {
		None
	};
	Value::Double(parsed.unwrap_or_else(|| f64::from(num)))
}

#[cfg(test)]
mod tests {
	use super::number;
	use mysql_async::Value;

	#[test]
	fn number_converts_ints_and_floats_without_noise() {
		assert_eq!(number(42.0), Value::Int(42));
		assert_eq!(number(-7.0), Value::Int(-7));
		assert_eq!(number(0.1_f32), Value::Double(0.1_f64));
		assert_eq!(number(-123.45_f32), Value::Double(-123.45_f64));
	}
}
