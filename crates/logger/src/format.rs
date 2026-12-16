// SPDX-License-Identifier: MPL-2.0
use meowtonin::{ByondResult, ByondValue, ByondValueType};

const INLINE_CACHE: usize = 8;

#[derive(Clone, Copy)]
struct Span {
	start: usize,
	end: usize,
}

impl Span {
	// Vec<u8> length can never exceed isize::MAX, so usize::MAX is always unset
	const UNSET: Self = Self {
		start: usize::MAX,
		end: 0,
	};
}

/// The placeholder rules are on `log_write_fmt`.
pub fn fill_template(out: &mut Vec<u8>, template: &[u8], values: &[ByondValue]) -> ByondResult<()> {
	fill_template_with(out, template, values, push_value)
}

fn fill_template_with<T>(
	out: &mut Vec<u8>,
	template: &[u8],
	values: &[T],
	push: impl FnMut(&mut Vec<u8>, &T) -> ByondResult<()>,
) -> ByondResult<()> {
	// a plain scan beat memchr2 here, templates are too short for SIMD to pay off
	let Some(first) = template.iter().position(|&b| b == b'{' || b == b'}') else {
		out.extend_from_slice(template);
		return Ok(());
	};
	out.extend_from_slice(&template[..first]);
	let rest = &template[first..];
	if values.len() <= INLINE_CACHE {
		let mut cache = [Span::UNSET; INLINE_CACHE];
		fill_with_cache(out, rest, values, &mut cache[..values.len()], push)
	} else {
		let mut cache = vec![Span::UNSET; values.len()];
		fill_with_cache(out, rest, values, &mut cache, push)
	}
}

fn fill_with_cache<T>(
	out: &mut Vec<u8>,
	mut rest: &[u8],
	values: &[T],
	cache: &mut [Span],
	mut push: impl FnMut(&mut Vec<u8>, &T) -> ByondResult<()>,
) -> ByondResult<()> {
	let mut next_arg = 0;
	let mut idx = 0;
	loop {
		let brace = rest[idx];
		match (brace, rest.get(idx + 1)) {
			(b'{', Some(b'{')) | (b'}', Some(b'}')) => {
				out.push(brace);
				rest = &rest[idx + 2..];
			}
			(b'{', Some(b'}')) => {
				if write_arg(out, values, cache, next_arg, &mut push)? {
					next_arg += 1;
				} else {
					out.extend_from_slice(b"{}");
				}
				rest = &rest[idx + 2..];
			}
			(b'{', Some(b'0'..=b'9')) => {
				if let Some((arg_idx, tail_len)) = parse_index(&rest[idx + 1..]) {
					let written = match arg_idx {
						Some(arg_idx) => write_arg(out, values, cache, arg_idx, &mut push)?,
						None => false,
					};
					if !written {
						out.extend_from_slice(&rest[idx..idx + 1 + tail_len]);
					}
					rest = &rest[idx + 1 + tail_len..];
				} else {
					out.push(b'{');
					rest = &rest[idx + 1..];
				}
			}
			_ => {
				out.push(brace);
				rest = &rest[idx + 1..];
			}
		}
		let Some(next) = rest.iter().position(|&byte| byte == b'{' || byte == b'}') else {
			break;
		};
		out.extend_from_slice(&rest[..next]);
		idx = next;
	}
	out.extend_from_slice(rest);
	Ok(())
}

// returns (0-based index or None for {0}/overflow, length of `digits}`)
#[inline]
fn parse_index(after_open: &[u8]) -> Option<(Option<usize>, usize)> {
	let mut len = 0;
	let mut num = Some(0usize);
	while let Some(&byte) = after_open.get(len) {
		if !byte.is_ascii_digit() {
			break;
		}
		num = num.and_then(|n| n.checked_mul(10)?.checked_add(usize::from(byte - b'0')));
		len += 1;
	}
	if len > 0 && after_open.get(len) == Some(&b'}') {
		Some((num.and_then(|n| n.checked_sub(1)), len + 1))
	} else {
		None
	}
}

#[inline]
fn write_arg<T>(
	out: &mut Vec<u8>,
	values: &[T],
	cache: &mut [Span],
	arg_idx: usize,
	push: &mut impl FnMut(&mut Vec<u8>, &T) -> ByondResult<()>,
) -> ByondResult<bool> {
	let (Some(value), Some(slot)) = (values.get(arg_idx), cache.get_mut(arg_idx)) else {
		return Ok(false);
	};
	if slot.start == usize::MAX {
		let start = out.len();
		push(out, value)?;
		*slot = Span {
			start,
			end: out.len(),
		};
	} else if slot.start != slot.end {
		out.extend_from_within(slot.start..slot.end);
	}
	Ok(true)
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
	use super::{INLINE_CACHE, fill_template, fill_template_with};
	use meowtonin::ByondValue;

	fn fill(template: &str, values: &[ByondValue]) -> String {
		let mut out = Vec::new();
		fill_template(&mut out, template.as_bytes(), values).unwrap();
		String::from_utf8(out).unwrap()
	}

	fn fill_counting(template: &str, values: &[&str]) -> (String, Vec<usize>) {
		let mut out = Vec::new();
		let mut calls = vec![0; values.len()];
		let indexed: Vec<(usize, &str)> = values.iter().copied().enumerate().collect();
		fill_template_with(
			&mut out,
			template.as_bytes(),
			&indexed,
			|buf, &(i, text)| {
				calls[i] += 1;
				buf.extend_from_slice(text.as_bytes());
				Ok(())
			},
		)
		.unwrap();
		(String::from_utf8(out).unwrap(), calls)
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
		assert_eq!(fill("{{1}} {{{1}}}", &[num(5.0)]), "{1} {5}");
		assert_eq!(fill("a { b } c {", &[num(5.0)]), "a { b } c {");
		assert_eq!(fill("", &[num(5.0)]), "");
	}

	#[test]
	fn count_mismatch() {
		assert_eq!(fill("{} and {}", &[num(1.0)]), "1 and {}");
		assert_eq!(fill("just {}", &[num(1.0), num(2.0)]), "just 1");
	}

	#[test]
	fn numbered_placeholders() {
		assert_eq!(
			fill("{2} before {1}, then {1}", &[num(10.0), num(20.0)]),
			"20 before 10, then 10"
		);
		assert_eq!(fill("{1} {} {}", &[num(1.0), num(2.0)]), "1 1 2");
		assert_eq!(fill("{} {2} {} {}", &[num(1.0), num(2.0)]), "1 2 2 {}");
		assert_eq!(fill("{01}", &[num(7.0)]), "7");
	}

	#[test]
	fn invalid_and_out_of_range_numbered() {
		assert_eq!(fill("{0} {2}", &[num(1.0)]), "{0} {2}");
		assert_eq!(
			fill("{99999999999999999999999999999}", &[num(1.0)]),
			"{99999999999999999999999999999}"
		);
		assert_eq!(fill("{1a} {1 {1{1}} {1}}", &[num(5.0)]), "{1a} {1 {15} 5}");
		assert_eq!(fill("{0}}} {2}}}", &[num(1.0)]), "{0}} {2}}");
	}

	#[test]
	fn formats_each_arg_at_most_once() {
		let (text, calls) = fill_counting("{1} hit {2} ({1})", &["cat", "dog", "unused"]);
		assert_eq!(text, "cat hit dog (cat)");
		assert_eq!(calls, vec![1, 1, 0]);

		let (text, calls) = fill_counting("{} {1} {} {2}", &["a", "b"]);
		assert_eq!(text, "a a b b");
		assert_eq!(calls, vec![1, 1]);

		let (text, calls) = fill_counting("{1}-{1}", &[""]);
		assert_eq!(text, "-");
		assert_eq!(calls, vec![1]);

		// stateful formatting must return the cached first result on repeats
		let mut out = Vec::new();
		let mut tick = 0;
		fill_template_with(&mut out, b"{1} {1} {1}", &[()], |buf, ()| {
			tick += 1;
			buf.extend_from_slice(itoa::Buffer::new().format(tick).as_bytes());
			Ok(())
		})
		.unwrap();
		assert_eq!(String::from_utf8(out).unwrap(), "1 1 1");
		assert_eq!(tick, 1);
	}

	#[test]
	fn heap_cache_past_inline_limit() {
		let count = INLINE_CACHE + 4;
		let owned: Vec<String> = (1..=count).map(|n| format!("v{n}")).collect();
		let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
		let template = format!("{{{count}}} {{1}} {{{count}}} {{}}");
		let (text, calls) = fill_counting(&template, &refs);
		assert_eq!(text, format!("v{count} v1 v{count} v1"));
		assert_eq!(calls[0], 1);
		assert_eq!(calls[count - 1], 1);
		assert!(calls[1..count - 1].iter().all(|&c| c == 0));
	}
}
