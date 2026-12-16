// SPDX-License-Identifier: MPL-2.0
use crate::{
	query::{Failure, Outcome, Output},
	value,
};
use aneri_core::{main_thread, runtime};
use meowtonin::{ByondResult, ByondValue};
use parking_lot::{Condvar, Mutex};
use rustc_hash::FxHashMap;
use std::{
	fmt,
	sync::{
		LazyLock,
		atomic::{AtomicUsize, Ordering},
	},
	time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QueryId {
	Pool(u64),
	Transaction(u64),
}

impl QueryId {
	pub fn parse(text: &str) -> Option<Self> {
		if let Some(rest) = text.strip_prefix('t') {
			rest.parse().ok().map(Self::Transaction)
		} else {
			text.parse().ok().map(Self::Pool)
		}
	}
}

impl fmt::Display for QueryId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Pool(id) => write!(f, "{id}"),
			Self::Transaction(id) => write!(f, "t{id}"),
		}
	}
}

static FORGOTTEN_IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
static DONE: LazyLock<Mutex<FxHashMap<QueryId, Outcome>>> = LazyLock::new(Mutex::default);
static READY: Condvar = Condvar::new();

pub(crate) fn forgotten_in_flight() -> usize {
	FORGOTTEN_IN_FLIGHT.load(Ordering::Relaxed)
}

/// Reports a query's result to DM once, or an error if dropped inside the
/// runtime without reporting.
pub(crate) struct Report {
	id: Option<QueryId>,
}

impl Report {
	pub fn new(id: QueryId) -> Self {
		Self { id: Some(id) }
	}

	pub fn send(mut self, outcome: Outcome) {
		if let Some(id) = self.id.take() {
			publish(id, outcome);
		}
	}

	pub fn send_later(mut self, outcome: Outcome) {
		if let Some(id) = self.id.take() {
			runtime::handle().spawn(async move {
				publish(id, outcome);
			});
		}
	}
}

impl Drop for Report {
	fn drop(&mut self) {
		let Some(id) = self.id.take() else {
			return;
		};
		if tokio::runtime::Handle::try_current().is_err() {
			return;
		}
		let failure = Failure::new("the query stopped without a result");
		publish(id, Err(failure));
	}
}

fn publish(id: QueryId, outcome: Outcome) {
	DONE.lock().insert(id, outcome);
	READY.notify_all();
	main_thread::queue(move || {
		let outcome = DONE.lock().remove(&id);
		if let Some(outcome) = outcome {
			finish(id, outcome);
		}
	});
}

/// Removes and returns a finished result, waiting up to `wait` for it to arrive.
pub(crate) fn take(id: &str, wait: Duration) -> Option<Outcome> {
	let id = QueryId::parse(id)?;
	let mut done = DONE.lock();
	if wait.is_zero() {
		return done.remove(&id);
	}
	let deadline = Instant::now() + wait;
	while !done.contains_key(&id) {
		if READY.wait_until(&mut done, deadline).timed_out() {
			break;
		}
	}
	done.remove(&id)
}

pub(crate) fn clear() {
	*DONE.lock() = FxHashMap::default();
}

/// Counts a fire-and-forget query for as long as it exists.
pub(crate) struct Forgotten(());

impl Forgotten {
	pub fn new() -> Self {
		FORGOTTEN_IN_FLIGHT.fetch_add(1, Ordering::Relaxed);
		Self(())
	}
}

impl Drop for Forgotten {
	fn drop(&mut self) {
		FORGOTTEN_IN_FLIGHT.fetch_sub(1, Ordering::Relaxed);
	}
}

fn finish(id: QueryId, outcome: Outcome) {
	let [columns, rows, affected, last_insert_id, error, error_code] = outcome_values(outcome);
	let _ = meowtonin::call_global::<ByondValue>("__aneri_sql_finish", [
		ByondValue::from_display(id),
		columns,
		rows,
		affected,
		last_insert_id,
		error,
		error_code,
	]);
}

/// `[columns, rows, affected, last_insert_id, error, error_code]`
pub(crate) fn outcome_values(outcome: Outcome) -> [ByondValue; 6] {
	match outcome {
		Ok(output) => output_values(output).unwrap_or_else(|err| {
			failure_values(Failure::new(format!(
				"failed to turn the result into DM values: {err}"
			)))
		}),
		Err(failure) => failure_values(failure),
	}
}

fn output_values(output: Output) -> ByondResult<[ByondValue; 6]> {
	let affected = ByondValue::new_num(output.affected as f32);
	let last_insert_id = output
		.last_insert_id
		.map_or(ByondValue::NULL, |id| ByondValue::new_num(id as f32));
	if output.columns.is_empty() {
		return Ok([
			ByondValue::NULL,
			ByondValue::NULL,
			affected,
			last_insert_id,
			ByondValue::NULL,
			ByondValue::NULL,
		]);
	}
	let columns = ByondValue::new_list()?;
	columns.write_list(
		output
			.columns
			.iter()
			.map(|column| ByondValue::new_string(column.name.as_str())),
	)?;
	let mut rows = Vec::with_capacity(output.rows.len());
	let mut cells = Vec::with_capacity(output.columns.len());
	for row in output.rows {
		cells.clear();
		for (cell, column) in row.into_iter().zip(&output.columns) {
			cells.push(value::to_byond(cell, column.kind)?);
		}
		let list = ByondValue::new_list()?;
		list.write_list(cells.drain(..))?;
		rows.push(list);
	}
	let row_list = ByondValue::new_list()?;
	row_list.write_list(rows)?;
	Ok([
		columns,
		row_list,
		affected,
		last_insert_id,
		ByondValue::NULL,
		ByondValue::NULL,
	])
}

fn failure_values(failure: Failure) -> [ByondValue; 6] {
	[
		ByondValue::NULL,
		ByondValue::NULL,
		ByondValue::NULL,
		ByondValue::NULL,
		ByondValue::new_string_owned(failure.message),
		failure.code.map_or(ByondValue::NULL, ByondValue::new_num),
	]
}

#[cfg(test)]
mod tests {
	use super::QueryId;

	#[test]
	fn query_id_roundtrips() {
		for id in [
			QueryId::Pool(0),
			QueryId::Pool(42),
			QueryId::Transaction(99),
		] {
			assert_eq!(QueryId::parse(&id.to_string()), Some(id));
		}
		assert_eq!(QueryId::parse(""), None);
		assert_eq!(QueryId::parse("t"), None);
		assert_eq!(QueryId::parse("x12"), None);
	}
}
