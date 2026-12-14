// SPDX-License-Identifier: MPL-2.0
use crate::{counter::THREAD_COUNTER, message::LogMessage};
use crossbeam_channel::Sender;
use parking_lot::Mutex;
use rustc_hash::{FxBuildHasher, FxHashMap};
use std::{
	path::{Path, PathBuf},
	sync::LazyLock,
	time::Duration,
};

/// A log message sender
/// A None value indicates the end of the queue.
pub(crate) type MessageQueue = Sender<LogMessage>;
/// A map of log file paths to their respective queues.
pub(crate) type LogQueues = FxHashMap<PathBuf, MessageQueue>;

const DEFAULT_CAPACITY: usize = 16;
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(10);

static MESSAGE_QUEUE: LazyLock<Mutex<LogQueues>> = LazyLock::new(|| {
	Mutex::new(FxHashMap::with_capacity_and_hasher(
		DEFAULT_CAPACITY,
		FxBuildHasher,
	))
});

/// Clear the log message queue for a given path.
/// Any existing log messages will still be written to the log file.
pub fn clear_log_queue() {
	let mut queue = MESSAGE_QUEUE.lock();
	if queue.capacity() > DEFAULT_CAPACITY {
		// Don't use clear(), so we reclaim memory.
		*queue = FxHashMap::with_capacity_and_hasher(DEFAULT_CAPACITY, FxBuildHasher);
	} else {
		// If we're at the default capacity, it's a waste of time to reallocate.
		queue.clear();
	}
	if !THREAD_COUNTER.read().wait(SHUTDOWN_TIMEOUT) {
		crate::counter::reset_thread_counter();
		panic!("failed to shut down logger threads in time");
	}
}

/// Returns false only if the writer for that path has shut down.
pub(crate) fn send(path: &Path, message: LogMessage) -> bool {
	let mut queues = MESSAGE_QUEUE.lock();
	// sending under the lock skips a sender clone. can't block: the channel is unbounded
	if let Some(queue) = queues.get(path) {
		return queue.send(message).is_ok();
	}
	let queue = initialize_queue(path);
	let sent = queue.send(message).is_ok();
	queues.insert(path.to_path_buf(), queue);
	sent
}

fn initialize_queue(path: &Path) -> MessageQueue {
	if let Some(parent) = path.parent().filter(|path| !path.is_dir()) {
		std::fs::create_dir_all(parent).expect("failed to create log directory");
	}
	let (tx, rx) = crossbeam_channel::unbounded::<LogMessage>();
	crate::writer::spawn_log_thread(path.to_path_buf(), rx);
	tx
}
