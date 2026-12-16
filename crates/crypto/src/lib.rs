// SPDX-License-Identifier: MPL-2.0

pub mod totp;

use ::digest::{FixedOutputReset, Update};
use blake3::Hasher as Blake3;
use md5::{Digest, Md5};
use meowtonin::{ByondValue, byond_fn};
use parking_lot::Mutex;
use sha1::Sha1;
use sha2::{Sha224, Sha256, Sha384, Sha512, Sha512_224, Sha512_256};
use sha3::{Sha3_224, Sha3_256, Sha3_384, Sha3_512};
use std::{fs::File, io::Read, path::Path, sync::LazyLock};
use xxhash_rust::{xxh3::Xxh3, xxh32::Xxh32, xxh64::Xxh64};

macro_rules! impl_hasher {
	($(($name:ident, $hasher:ty, $initializer:expr)),+) => {
		$(
			impl_hasher!($name, $hasher, $initializer);
		)+
	};
	($name:ident, $hasher:ty, $initializer:expr) => {
		static $name: LazyLock<Mutex<$hasher>> = LazyLock::new(|| Mutex::new($initializer));
	};
}

impl_hasher!(
	(BLAKE3, Blake3, Blake3::new()),
	(MD5, Md5, Md5::new()),
	(SHA1, Sha1, Sha1::new()),
	(SHA224, Sha224, Sha224::new()),
	(SHA256, Sha256, Sha256::new()),
	(SHA384, Sha384, Sha384::new()),
	(SHA512, Sha512, Sha512::new()),
	(SHA512_224, Sha512_224, Sha512_224::new()),
	(SHA512_256, Sha512_256, Sha512_256::new()),
	(SHA3_224, Sha3_224, Sha3_224::new()),
	(SHA3_256, Sha3_256, Sha3_256::new()),
	(SHA3_384, Sha3_384, Sha3_384::new()),
	(SHA3_512, Sha3_512, Sha3_512::new()),
	(XXH32, Xxh32, Xxh32::new(0)),
	(XXH64, Xxh64, Xxh64::new(0)),
	(XXH3, Xxh3, Xxh3::new())
);

const FILE_CHUNK_SIZE: usize = 64 * 1024;

struct DigestBytes {
	buf: [u8; 64],
	len: usize,
}

impl DigestBytes {
	fn from_slice(bytes: &[u8]) -> Self {
		let mut buf = [0u8; 64];
		buf[..bytes.len()].copy_from_slice(bytes);
		Self {
			buf,
			len: bytes.len(),
		}
	}

	fn as_bytes(&self) -> &[u8] {
		&self.buf[..self.len]
	}

	fn to_hex_byond(&self) -> ByondValue {
		let bytes = self.as_bytes();
		ByondValue::new_string_with(|writer| {
			writer.resize(bytes.len() * 2, 0);
			faster_hex::hex_encode(bytes, writer.as_mut_bytes()).expect("hex buffer sized to 2x");
		})
	}
}

/// Hashes text and returns the hash as lowercase hex.
/// For `xxh*` and `crc32*` the bytes are little-endian,
/// so the hex is reversed compared to most other tools.
/// Returns null for an unknown algorithm.
#[byond_fn]
pub fn hash(
	/// `md5`, `sha1`, `sha224`, `sha256` (or `sha2`), `sha384`, `sha512`,
	/// `sha512_224`, `sha512_256`,
	/// `sha3_224`, `sha3_256` (or `sha3`), `sha3_384`, `sha3_512`,
	/// `blake3`, `xxh32`, `xxh64`, `xxh3`, `crc32` or `crc32c`.
	algorithm: &str,
	data: &[u8],
) -> Option<ByondValue> {
	hash_data(algorithm, Input::Bytes(data)).map(|digest| digest.to_hex_byond())
}

/// Hashes a file and returns the hash as lowercase hex, like `aneri_hash`.
/// Reads the file in chunks, so big files are fine.
/// Returns null for an unknown algorithm or a file that can't be read.
#[byond_fn]
pub fn hash_file(
	/// Same names as `aneri_hash`.
	algorithm: &str,
	file: &Path,
) -> Option<ByondValue> {
	let file = File::open(file).ok()?;
	hash_data(algorithm, Input::File(file)).map(|digest| digest.to_hex_byond())
}

enum Input<'a> {
	Bytes(&'a [u8]),
	File(File),
}

impl Input<'_> {
	fn feed(self, mut update: impl FnMut(&[u8])) -> Option<()> {
		match self {
			Self::Bytes(bytes) => update(bytes),
			Self::File(mut file) => {
				let mut chunk = vec![0_u8; FILE_CHUNK_SIZE];
				loop {
					let bytes_read = file.read(&mut chunk).ok()?;
					if bytes_read == 0 {
						break;
					}
					update(&chunk[..bytes_read]);
				}
			}
		}
		Some(())
	}
}

fn hash_data(algorithm: &str, input: Input) -> Option<DigestBytes> {
	match (algorithm, input) {
		("blake3", Input::Bytes(bytes)) => {
			Some(DigestBytes::from_slice(blake3::hash(bytes).as_bytes()))
		}
		("blake3", input) => digest_hash(&BLAKE3, input),
		("md5", input) => digest_hash(&MD5, input),
		("sha1", input) => digest_hash(&SHA1, input),
		("sha224", input) => digest_hash(&SHA224, input),
		("sha2" | "sha256", input) => digest_hash(&SHA256, input),
		("sha384", input) => digest_hash(&SHA384, input),
		("sha512", input) => digest_hash(&SHA512, input),
		("sha512_224", input) => digest_hash(&SHA512_224, input),
		("sha512_256", input) => digest_hash(&SHA512_256, input),
		("sha3_224", input) => digest_hash(&SHA3_224, input),
		("sha3" | "sha3_256", input) => digest_hash(&SHA3_256, input),
		("sha3_384", input) => digest_hash(&SHA3_384, input),
		("sha3_512", input) => digest_hash(&SHA3_512, input),
		("xxh32", Input::Bytes(bytes)) => Some(DigestBytes::from_slice(
			&xxhash_rust::xxh32::xxh32(bytes, 0).to_le_bytes(),
		)),
		("xxh32", input) => {
			let mut xxh = XXH32.lock();
			xxh.reset(0);
			input.feed(|chunk| xxh.update(chunk))?;
			Some(DigestBytes::from_slice(&xxh.digest().to_le_bytes()))
		}
		("xxh64", Input::Bytes(bytes)) => Some(DigestBytes::from_slice(
			&xxhash_rust::xxh64::xxh64(bytes, 0).to_le_bytes(),
		)),
		("xxh64", input) => {
			let mut xxh = XXH64.lock();
			xxh.reset(0);
			input.feed(|chunk| xxh.update(chunk))?;
			Some(DigestBytes::from_slice(&xxh.digest().to_le_bytes()))
		}
		("xxh3", Input::Bytes(bytes)) => Some(DigestBytes::from_slice(
			&xxhash_rust::xxh3::xxh3_64(bytes).to_le_bytes(),
		)),
		("xxh3", input) => {
			let mut xxh = XXH3.lock();
			xxh.reset();
			input.feed(|chunk| xxh.update(chunk))?;
			Some(DigestBytes::from_slice(&xxh.digest().to_le_bytes()))
		}
		("crc32", Input::Bytes(bytes)) => Some(DigestBytes::from_slice(
			&crc32fast::hash(bytes).to_le_bytes(),
		)),
		("crc32", input) => {
			let mut crc = crc32fast::Hasher::new();
			input.feed(|chunk| crc.update(chunk))?;
			Some(DigestBytes::from_slice(&crc.finalize().to_le_bytes()))
		}
		("crc32c", Input::Bytes(bytes)) => Some(DigestBytes::from_slice(
			&crc32c::crc32c(bytes).to_le_bytes(),
		)),
		("crc32c", input) => {
			let mut crc = 0_u32;
			input.feed(|chunk| crc = crc32c::crc32c_append(crc, chunk))?;
			Some(DigestBytes::from_slice(&crc.to_le_bytes()))
		}
		_ => None,
	}
}

fn digest_hash<Hasher>(
	lazy_hasher: &'static LazyLock<Mutex<Hasher>>,
	input: Input,
) -> Option<DigestBytes>
where
	Hasher: Update + FixedOutputReset,
{
	let mut hasher = lazy_hasher.lock();
	let fed = input.feed(|chunk| hasher.update(chunk));
	let hash = hasher.finalize_fixed_reset();
	fed.map(|()| DigestBytes::from_slice(&hash))
}

#[cfg(test)]
mod tests {
	use super::{Input, hash_data};
	use std::io::Write;

	#[test]
	fn oneshot_matches_streaming_file() {
		let payload = b"meowtonin zero alloc hashing test payload!";
		let path =
			std::env::temp_dir().join(format!("aneri_crypto_test_{}.bin", std::process::id()));
		std::fs::File::create(&path)
			.unwrap()
			.write_all(payload)
			.unwrap();

		for alg in [
			"blake3", "xxh32", "xxh64", "xxh3", "crc32", "crc32c", "sha256", "sha512",
		] {
			let mem = hash_data(alg, Input::Bytes(payload)).unwrap();
			let file = std::fs::File::open(&path).unwrap();
			let streamed = hash_data(alg, Input::File(file)).unwrap();
			assert_eq!(mem.as_bytes(), streamed.as_bytes(), "mismatch for {alg}");
		}

		let _ = std::fs::remove_file(&path);
		assert!(hash_data("nope", Input::Bytes(payload)).is_none());
	}
}
