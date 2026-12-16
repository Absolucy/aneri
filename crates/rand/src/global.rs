// SPDX-License-Identifier: MPL-2.0
pub mod number;
pub mod pick;
pub mod prob;
pub mod string;

use rand::{
	SeedableRng,
	rngs::{SmallRng, StdRng},
};
use std::cell::RefCell;

// #[byond_fn] only runs on BYOND's main thread, so thread-local storage avoids atomic locks
thread_local! {
	static FAST: RefCell<SmallRng> = RefCell::new(SmallRng::from_rng(&mut rand::rng()));
	static SECURE: RefCell<StdRng> = RefCell::new(StdRng::from_rng(&mut rand::rng()));
}

pub(crate) fn reseed_global_rng() {
	FAST.with_borrow_mut(|rng| *rng = SmallRng::from_rng(&mut rand::rng()));
	SECURE.with_borrow_mut(|rng| *rng = StdRng::from_rng(&mut rand::rng()));
}

#[inline]
pub(crate) fn with_fast<R>(f: impl FnOnce(&mut SmallRng) -> R) -> R {
	FAST.with_borrow_mut(f)
}

#[inline]
pub(crate) fn with_secure<R>(f: impl FnOnce(&mut StdRng) -> R) -> R {
	SECURE.with_borrow_mut(f)
}

macro_rules! with_global {
	($secure:expr, |$rng:ident| $body:expr) => {
		if $secure.unwrap_or(false) {
			$crate::global::with_secure(|$rng| $body)
		} else {
			$crate::global::with_fast(|$rng| $body)
		}
	};
}

pub(crate) use with_global;
