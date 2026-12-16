// SPDX-License-Identifier: MPL-2.0
use crate::{query::Failure, value};
use meowtonin::{ByondValue, ByondValueType};
use mysql_async::Value;
use mysql_common::named_params::ParsedNamedParams;
use std::borrow::Cow;

/// Turns `:name` placeholders into `?` and puts the arguments in the order
/// the statement needs them.
pub(crate) fn bind(sql: String, arguments: &ByondValue) -> Result<(String, Vec<Value>), Failure> {
	let parsed = ParsedNamedParams::parse(sql.as_bytes())
		.map_err(|_| Failure::new("the query mixes ? and :name placeholders, use only one kind"))?;
	if parsed.params().is_empty() {
		let values = positional(arguments)?;
		return Ok((sql, values));
	}
	let values = named(parsed.params(), arguments)?;
	let query = String::from_utf8_lossy(parsed.query()).into_owned();
	Ok((query, values))
}

pub(crate) fn bind_sets(
	sql: String,
	argument_sets: &ByondValue,
) -> Result<(String, Vec<Vec<Value>>), Failure> {
	if !argument_sets.is_list() {
		return Err(Failure::new("argument sets must be a list of lists"));
	}
	let sets = argument_sets
		.read_list()
		.map_err(|err| Failure::new(err.to_string()))?;
	if sets.is_empty() {
		return Ok((String::new(), Vec::new()));
	}
	let parsed = ParsedNamedParams::parse(sql.as_bytes())
		.map_err(|_| Failure::new("the query mixes ? and :name placeholders, use only one kind"))?;
	let mut values = Vec::with_capacity(sets.len());
	for (index, arguments) in sets.iter().enumerate() {
		let row = if parsed.params().is_empty() {
			positional(arguments)
		} else {
			named(parsed.params(), arguments)
		}
		.map_err(|failure| {
			Failure::new(format!("argument set {}: {}", index + 1, failure.message))
		})?;
		values.push(row);
	}
	let query = if parsed.params().is_empty() {
		None
	} else {
		Some(String::from_utf8_lossy(parsed.query()).into_owned())
	};
	Ok((query.unwrap_or(sql), values))
}

const ASSOC_ERROR: &str =
	"the query uses ? placeholders, so arguments must be a plain list, not an assoc list";

fn positional(arguments: &ByondValue) -> Result<Vec<Value>, Failure> {
	if arguments.is_null() {
		return Ok(Vec::new());
	}
	if !arguments.is_list() {
		return Err(Failure::new("arguments must be a list"));
	}
	match arguments.get_type() {
		ByondValueType::Alist => Err(Failure::new(ASSOC_ERROR)),
		kind if ByondValueType::VARS_TYPES.contains(&kind) => Err(Failure::new(ASSOC_ERROR)),
		// read once: check assoc-ness and extract items from the same FFI call
		ByondValueType::List => {
			let pairs = arguments
				.read_assoc_list()
				.map_err(|err| Failure::new(err.to_string()))?;
			if meowtonin::misc::is_likely_assoc(&pairs) {
				return Err(Failure::new(ASSOC_ERROR));
			}
			let mut values = Vec::with_capacity(pairs.len());
			for (index, [item, _]) in pairs.iter().enumerate() {
				values.push(value::from_byond(item, || {
					format!("argument {}", index + 1)
				})?);
			}
			Ok(values)
		}
		_ => {
			let items = arguments
				.read_list()
				.map_err(|err| Failure::new(err.to_string()))?;
			let mut values = Vec::with_capacity(items.len());
			for (index, item) in items.iter().enumerate() {
				values.push(value::from_byond(item, || {
					format!("argument {}", index + 1)
				})?);
			}
			Ok(values)
		}
	}
}

fn named(names: &[Cow<'_, [u8]>], arguments: &ByondValue) -> Result<Vec<Value>, Failure> {
	let pairs = if arguments.is_list() {
		arguments
			.read_assoc_list()
			.map_err(|err| Failure::new(err.to_string()))?
	} else {
		Vec::new()
	};
	let mut resolved: Vec<Option<Value>> = vec![None; names.len()];
	for [key, argument] in &pairs {
		if !key.is_string() {
			continue;
		}
		let result: Result<(), Failure> = match key.with_str(|key_str| {
			let key_bytes = key_str.as_bytes();
			let mut converted: Option<Value> = None;
			for (pos, name) in names.iter().enumerate() {
				if resolved[pos].is_none() && name.as_ref() == key_bytes {
					let val = match &converted {
						Some(existing) => existing.clone(),
						None => {
							let val =
								value::from_byond(argument, || format!("argument :{key_str}"))?;
							converted = Some(val.clone());
							val
						}
					};
					resolved[pos] = Some(val);
				}
			}
			Ok(())
		}) {
			Ok(inner) => inner,
			Err(_) => Ok(()),
		};
		result?;
	}
	let mut values = Vec::with_capacity(names.len());
	for (slot, name) in resolved.into_iter().zip(names) {
		match slot {
			Some(val) => values.push(val),
			None => {
				let name = String::from_utf8_lossy(name);
				return Err(Failure::new(format!("no value for :{name}")));
			}
		}
	}
	Ok(values)
}
