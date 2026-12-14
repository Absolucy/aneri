// SPDX-License-Identifier: MPL-2.0
use meowtonin::{ByondResult, ByondValue, ByondValueType};

/// The placeholder rules are on `log_write_fmt`.
pub(crate) fn fill_template(
	out: &mut Vec<u8>,
	template: &[u8],
	values: &[ByondValue],
) -> ByondResult<()> {
	let mut rest = template;
	let mut values = values.iter();
	// a plain scan beat memchr2 here, templates are too short for SIMD to pay off
	while let Some(idx) = rest.iter().position(|&byte| byte == b'{' || byte == b'}') {
		out.extend_from_slice(&rest[..idx]);
		let brace = rest[idx];
		match (brace, rest.get(idx + 1)) {
			(b'{', Some(b'{')) | (b'}', Some(b'}')) => {
				out.push(brace);
				rest = &rest[idx + 2..];
			}
			(b'{', Some(b'}')) => {
				match values.next() {
					Some(value) => push_value(out, value)?,
					None => out.extend_from_slice(b"{}"),
				}
				rest = &rest[idx + 2..];
			}
			_ => {
				out.push(brace);
				rest = &rest[idx + 1..];
			}
		}
	}
	out.extend_from_slice(rest);
	Ok(())
}

fn push_value(out: &mut Vec<u8>, value: &ByondValue) -> ByondResult<()> {
	match value.get_type() {
		ByondValueType::Null => Ok(()),
		ByondValueType::Number => match value.get_number()? {
			num if num.fract() == 0.0 && num.abs() <= 16_777_216.0 => {
				out.extend_from_slice(itoa::Buffer::new().format(num as i32).as_bytes());
				Ok(())
			}
			_ => value.get_string_bytes_into(out),
		},
		// note: this can run operator"" overrides more than once, if the text outgrows the buffer.
		_ => value.get_string_bytes_into(out),
	}
}

#[cfg(test)]
mod tests {
	use super::fill_template;
	use meowtonin::ByondValue;

	fn fill(template: &str, values: &[ByondValue]) -> String {
		let mut out = Vec::new();
		fill_template(&mut out, template.as_bytes(), values).unwrap();
		String::from_utf8(out).unwrap()
	}

	// numbers and null never call into BYOND, so these run without it
	fn num(num: f32) -> ByondValue {
		ByondValue::new_num(num)
	}

	#[test]
	fn whole_numbers() {
		assert_eq!(fill("{} {}", &[num(-0.0), num(16_777_216.0)]), "0 16777216");
		assert_eq!(fill("{}{}", &[ByondValue::NULL, num(-7.0)]), "-7");
	}

	#[test]
	fn braces() {
		assert_eq!(fill("{{}} {{{}}}", &[num(5.0)]), "{} {5}");
		assert_eq!(fill("a { b } c {", &[num(5.0)]), "a { b } c {");
		assert_eq!(fill("", &[num(5.0)]), "");
	}

	#[test]
	fn count_mismatch() {
		assert_eq!(fill("{} and {}", &[num(1.0)]), "1 and {}");
		assert_eq!(fill("just {}", &[num(1.0), num(2.0)]), "just 1");
	}
}
