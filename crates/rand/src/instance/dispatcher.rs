// SPDX-License-Identifier: MPL-2.0
use rand::{
	SeedableRng,
	rngs::{SmallRng, StdRng},
};

pub(crate) enum RngDispatcher {
	Secure(Box<StdRng>),
	Fast(SmallRng),
}

impl RngDispatcher {
	pub fn secure(seed: Option<u32>) -> Self {
		match seed {
			Some(seed) => Self::Secure(Box::new(StdRng::seed_from_u64(seed as u64))),
			None => Self::Secure(Box::new(rand::make_rng())),
		}
	}

	pub fn fast(seed: Option<u32>) -> Self {
		match seed {
			Some(seed) => Self::Fast(SmallRng::seed_from_u64(seed as u64)),
			None => Self::Fast(rand::make_rng()),
		}
	}
}

macro_rules! dispatch_rng {
	($dispatcher:expr, |$rng:ident| $body:expr) => {
		match $dispatcher {
			$crate::instance::dispatcher::RngDispatcher::Secure($rng) => $body,
			$crate::instance::dispatcher::RngDispatcher::Fast($rng) => $body,
		}
	};
}

pub(crate) use dispatch_rng;
