// SPDX-License-Identifier: MPL-2.0
use crate::{query::Failure, value};
use meowtonin::ByondValue;
use mysql_async::Value;
use rustc_hash::FxHashMap;

const MAX_PLACEHOLDERS: usize = u16::MAX as usize;

struct Column {
	name: String,
	expression: Option<String>,
	placeholders: usize,
}

/// Builds one `INSERT` statement for every row, the same way tgstation's
/// `SSdbcore.MassInsert` does. Returns empty SQL when there are no rows.
pub(crate) fn build(
	table: &str,
	rows: &ByondValue,
	duplicate_key: &ByondValue,
	ignore_errors: bool,
	special_columns: Vec<(String, String)>,
) -> Result<(String, Vec<Value>), Failure> {
	let fail = |err: meowtonin::ByondError| Failure::new(err.to_string());
	if !rows.is_list() {
		return Err(Failure::new("rows must be a list of assoc lists"));
	}
	let raw_rows = rows.read_list().map_err(fail)?;
	let mut columns = Vec::<Column>::new();
	let mut column_indices = FxHashMap::<String, usize>::default();
	let mut rows = Vec::with_capacity(raw_rows.len());
	for row in &raw_rows {
		if !row.is_list() {
			return Err(Failure::new("rows must be a list of assoc lists"));
		}
		let pairs = row.read_assoc_list().map_err(fail)?;
		let mut cells = Vec::with_capacity(pairs.len());
		for [key, val] in pairs {
			if let Ok(index) =
				key.with_str(|name| column_index(&mut columns, &mut column_indices, name))
			{
				cells.push((index, val));
			}
		}
		rows.push(cells);
	}
	if rows.is_empty() {
		return Ok((String::new(), Vec::new()));
	}
	for (name, expression) in special_columns {
		let index = column_index_owned(&mut columns, &mut column_indices, name);
		let placeholders = expression.matches('?').count();
		columns[index].expression = Some(expression);
		columns[index].placeholders = placeholders;
	}

	let per_row = columns
		.iter()
		.map(|column| column.placeholders)
		.sum::<usize>();
	let total = per_row * rows.len();
	if total > MAX_PLACEHOLDERS {
		return Err(Failure::new(format!(
			"this insert needs {total} values ({} rows of {per_row}), but one statement can take \
			 at most {MAX_PLACEHOLDERS}; split the rows",
			rows.len()
		)));
	}

	let row_sql = row_template(&columns);
	let mut sql = String::with_capacity(64 + table.len() + (row_sql.len() + 2) * rows.len());
	sql.push_str(if ignore_errors {
		"INSERT IGNORE INTO "
	} else {
		"INSERT INTO "
	});
	sql.push_str(table);
	sql.push_str(" (");
	for (index, column) in columns.iter().enumerate() {
		if index > 0 {
			sql.push_str(", ");
		}
		push_quoted(&mut sql, &column.name);
	}
	sql.push_str(") VALUES ");
	for index in 0..rows.len() {
		if index > 0 {
			sql.push_str(", ");
		}
		sql.push_str(&row_sql);
	}
	push_duplicate_key(&mut sql, &columns, duplicate_key)?;

	let mut values = Vec::with_capacity(total);
	let mut slots: Vec<Option<&ByondValue>> = vec![None; columns.len()];
	for (row_index, cells) in rows.iter().enumerate() {
		slots.fill(None);
		for (col_index, cell) in cells {
			if slots[*col_index].is_none() {
				slots[*col_index] = Some(cell);
			}
		}
		for (column, slot) in columns.iter().zip(&slots) {
			let count = column.placeholders;
			if count == 0 {
				continue;
			}
			let value = match slot {
				Some(cell) => value::from_byond(cell, || {
					format!("column {} in row {}", column.name, row_index + 1)
				})?,
				None => Value::NULL,
			};
			values.extend(std::iter::repeat_n(value, count));
		}
	}
	Ok((sql, values))
}

fn column_index(
	columns: &mut Vec<Column>,
	indices: &mut FxHashMap<String, usize>,
	name: &str,
) -> usize {
	if let Some(&index) = indices.get(name) {
		return index;
	}
	let index = columns.len();
	let owned = name.to_owned();
	indices.insert(owned.clone(), index);
	columns.push(Column {
		name: owned,
		expression: None,
		placeholders: 1,
	});
	index
}

fn column_index_owned(
	columns: &mut Vec<Column>,
	indices: &mut FxHashMap<String, usize>,
	name: String,
) -> usize {
	if let Some(&index) = indices.get(&name) {
		return index;
	}
	let index = columns.len();
	indices.insert(name.clone(), index);
	columns.push(Column {
		name,
		expression: None,
		placeholders: 1,
	});
	index
}

fn row_template(columns: &[Column]) -> String {
	let mut row = String::with_capacity(columns.len() * 3 + 2);
	row.push('(');
	for (index, column) in columns.iter().enumerate() {
		if index > 0 {
			row.push_str(", ");
		}
		row.push_str(column.expression.as_deref().unwrap_or("?"));
	}
	row.push(')');
	row
}

fn push_quoted(sql: &mut String, name: &str) {
	sql.push('`');
	if !name.contains('`') {
		sql.push_str(name);
	} else {
		for part in name.split('`') {
			sql.push_str(part);
			sql.push_str("``");
		}
		sql.truncate(sql.len() - 2);
	}
	sql.push('`');
}

fn push_duplicate_key(
	sql: &mut String,
	columns: &[Column],
	duplicate_key: &ByondValue,
) -> Result<(), Failure> {
	if duplicate_key.is_string() {
		duplicate_key
			.get_string_into(sql)
			.map_err(|err| Failure::new(err.to_string()))?;
		return Ok(());
	}
	if !duplicate_key.is_true() {
		return Ok(());
	}
	sql.push_str(" ON DUPLICATE KEY UPDATE ");
	for (index, column) in columns.iter().enumerate() {
		if index > 0 {
			sql.push_str(", ");
		}
		push_quoted(sql, &column.name);
		sql.push_str(" = VALUES(");
		push_quoted(sql, &column.name);
		sql.push(')');
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::push_quoted;

	#[test]
	fn quotes_identifiers_with_and_without_backticks() {
		let mut sql = String::new();
		push_quoted(&mut sql, "simple");
		assert_eq!(sql, "`simple`");

		sql.clear();
		push_quoted(&mut sql, "a`b``c");
		assert_eq!(sql, "`a``b````c`");
	}
}
