// SPDX-License-Identifier: MPL-2.0
use crate::query::{Failure, Outcome, Output, UNCACHED_SQL_LEN};
use mysql_async::{Pool, Statement, Transaction, TxOpts, Value, prelude::Queryable};

const MAX_PACKET_SIZE: usize = 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
	Null,
	Int,
	Double,
	Text,
}

pub(crate) async fn run_pooled(pool: Pool, sql: String, sets: Vec<Vec<Value>>) -> Outcome {
	let mut transaction = pool.start_transaction(TxOpts::default()).await?;
	match run(&mut transaction, sql, sets).await {
		Ok(output) => {
			transaction.commit().await?;
			Ok(output)
		}
		Err(failure) => {
			let _ = transaction.rollback().await;
			Err(failure)
		}
	}
}

pub(crate) async fn run(
	transaction: &mut Transaction<'_>,
	sql: String,
	sets: Vec<Vec<Value>>,
) -> Outcome {
	if sql.is_empty() {
		return Ok(Output::default());
	}
	let uncached = sql.len() > UNCACHED_SQL_LEN;
	let stmt = transaction.prep(sql).await?;
	let outcome = execute(transaction, &stmt, sets).await;
	if uncached {
		transaction.close(stmt).await?;
	}
	outcome
}

async fn execute(
	transaction: &mut Transaction<'_>,
	stmt: &Statement,
	mut sets: Vec<Vec<Value>>,
) -> Outcome {
	let placeholders = usize::from(stmt.num_params());
	if placeholders == 0 {
		return Err(Failure::new(
			"a batch needs at least one placeholder in the statement",
		));
	}
	if let Some((index, set)) = sets
		.iter()
		.enumerate()
		.find(|(_, set)| set.len() != placeholders)
	{
		return Err(Failure::new(format!(
			"argument set {} has {} values, but the statement has {placeholders} placeholders",
			index + 1,
			set.len()
		)));
	}
	match_types(&mut sets, placeholders);
	let mut affected = 0;
	for packet in packets(sets, placeholders) {
		transaction.exec_batch(stmt, packet).await?;
		affected += transaction.affected_rows();
	}
	Ok(Output {
		affected,
		last_insert_id: transaction.last_insert_id().filter(|id| *id != 0),
		..Output::default()
	})
}

fn match_types(sets: &mut [Vec<Value>], placeholders: usize) {
	if sets.is_empty() {
		return;
	}
	let mut bounds = vec![(Kind::Text, Kind::Null); placeholders];
	for set in sets.iter() {
		for (bound, value) in bounds.iter_mut().zip(set) {
			let k = kind(value);
			if k < bound.0 {
				bound.0 = k;
			}
			if k > bound.1 {
				bound.1 = k;
			}
		}
	}
	for (index, (narrowest, widest)) in bounds.into_iter().enumerate() {
		if widest <= Kind::Int || narrowest == widest {
			continue;
		}
		for set in sets.iter_mut() {
			let value = std::mem::replace(&mut set[index], Value::NULL);
			set[index] = convert(value, widest);
		}
	}
}

fn kind(value: &Value) -> Kind {
	match value {
		Value::NULL => Kind::Null,
		Value::Int(_) | Value::UInt(_) => Kind::Int,
		Value::Float(_) | Value::Double(_) => Kind::Double,
		Value::Bytes(_) | Value::Date(..) | Value::Time(..) => Kind::Text,
	}
}

fn convert(value: Value, kind: Kind) -> Value {
	match (kind, value) {
		(Kind::Double, Value::Int(num)) => Value::Double(num as f64),
		(Kind::Text, Value::Int(num)) => Value::Bytes(num.to_string().into_bytes()),
		(Kind::Text, Value::Double(num)) => Value::Bytes(num.to_string().into_bytes()),
		(_, value) => value,
	}
}

fn set_packet_size(set: &[Value]) -> usize {
	set.iter()
		.map(|value| value.bin_len() as usize + 1)
		.sum::<usize>()
}

fn packets(sets: Vec<Vec<Value>>, placeholders: usize) -> Vec<Vec<Vec<Value>>> {
	if sets.is_empty() {
		return Vec::new();
	}
	let header = 7 + 2 * placeholders;
	let total: usize = sets.iter().map(|set| set_packet_size(set)).sum();
	if header + total <= MAX_PACKET_SIZE {
		return vec![sets];
	}
	let mut packets = Vec::new();
	let mut packet = Vec::new();
	let mut size = header;
	for set in sets {
		let set_size = set_packet_size(&set);
		if !packet.is_empty() && size + set_size > MAX_PACKET_SIZE {
			packets.push(std::mem::take(&mut packet));
			size = header;
		}
		size += set_size;
		packet.push(set);
	}
	if !packet.is_empty() {
		packets.push(packet);
	}
	packets
}

#[cfg(test)]
mod tests {
	use super::{match_types, packets};
	use mysql_async::Value;

	#[test]
	fn widens_mixed_columns_and_leaves_uniform_alone() {
		let mut sets = vec![
			vec![Value::Int(1), Value::Int(2), Value::Int(3)],
			vec![
				Value::Int(4),
				Value::Double(2.5),
				Value::Bytes(b"hi".to_vec()),
			],
			vec![Value::NULL, Value::NULL, Value::Double(1.5)],
		];
		match_types(&mut sets, 3);
		assert_eq!(sets[0], vec![
			Value::Int(1),
			Value::Double(2.0),
			Value::Bytes(b"3".to_vec())
		]);
		assert_eq!(sets[1], vec![
			Value::Int(4),
			Value::Double(2.5),
			Value::Bytes(b"hi".to_vec()),
		]);
		assert_eq!(sets[2], vec![
			Value::NULL,
			Value::NULL,
			Value::Bytes(b"1.5".to_vec())
		]);
	}

	#[test]
	fn single_packet_fast_path() {
		let sets = vec![vec![Value::Int(1)], vec![Value::Int(2)]];
		let grouped = packets(sets, 1);
		assert_eq!(grouped.len(), 1);
		assert_eq!(grouped[0].len(), 2);
	}
}
