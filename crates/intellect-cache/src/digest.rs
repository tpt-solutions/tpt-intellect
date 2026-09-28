//! Deterministic byte-wise hashing used to derive [`crate::key::CacheKey`] values and
//! provenance digests.
//!
//! Digests must be reproducible across processes, platforms and compiler versions, so this
//! module deliberately avoids `std::hash::DefaultHasher` (whose algorithm is not guaranteed
//! stable across Rust releases) and `std::hash::Hasher`'s defaulted `write_*` methods (whose
//! byte order is endianness-dependent). Everything is written explicitly as little-endian
//! bytes and mixed with FNV-1a, a well-specified, dependency-free hash.
//!
//! # Stability contract
//!
//! `Fnv1a`'s output for a given byte sequence is fixed forever: the constants, the mixing
//! order and the little-endian encodings will not change. Anything durable — cache keys,
//! provenance digests — may safely persist values produced by this hasher across releases.

/// The FNV-1a offset basis.
const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// The FNV-1a prime.
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// A streaming FNV-1a 64-bit digest.
///
/// This is a *non-cryptographic* hash: it defends against accidental collisions (the in-memory
/// cache additionally verifies stored requests on lookup), not against adversarial forgery.
/// Persisted cache entries and provenance records are content-checked on load for the same
/// reason.
#[derive(Debug, Clone, Copy, Default)]
pub struct Fnv1a(u64);

impl Fnv1a {
    /// Starts a new digest.
    #[must_use]
    pub fn new() -> Self {
        Self(OFFSET_BASIS)
    }

    /// Mixes raw bytes into the digest.
    pub fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }

    /// Mixes a single byte.
    pub fn write_u8(&mut self, value: u8) {
        self.write(core::slice::from_ref(&value));
    }

    /// Mixes a boolean as one byte (`0` or `1`).
    pub fn write_bool(&mut self, value: bool) {
        self.write_u8(u8::from(value));
    }

    /// Mixes a `u64` in little-endian byte order.
    pub fn write_u64(&mut self, value: u64) {
        self.write(&value.to_le_bytes());
    }

    /// Mixes a `u128` as two little-endian `u64` words, low word first.
    pub fn write_u128(&mut self, value: u128) {
        self.write_u64(value as u64);
        self.write_u64((value >> 64) as u64);
    }

    /// Mixes a length prefix. Every variable-length sequence is prefixed with its length so
    /// that distinct element sequences cannot concatenate to the same byte stream.
    pub fn write_len(&mut self, len: usize) {
        self.write_u64(len as u64);
    }

    /// Mixes a string as a length prefix followed by its UTF-8 bytes.
    pub fn write_str(&mut self, value: &str) {
        self.write_len(value.len());
        self.write(value.as_bytes());
    }

    /// Returns the 64-bit digest.
    #[must_use]
    pub fn finish(self) -> u64 {
        self.0
    }
}

/// Empty sequences still need a length prefix, so the digest of a single empty sequence is
/// distinct from digesting nothing at all.
#[test]
fn empty_sequence_is_distinguishable_from_absence() {
    let with_empty = {
        let mut d = Fnv1a::new();
        d.write_len(0);
        d.finish()
    };
    let without = {
        let d = Fnv1a::new();
        d.finish()
    };
    assert_ne!(with_empty, without);
}

#[test]
fn digest_is_stable_and_order_sensitive() {
    let of = |bytes: &[u8]| {
        let mut d = Fnv1a::new();
        d.write(bytes);
        d.finish()
    };
    assert_eq!(of(b"tpt-intellect"), of(b"tpt-intellect"));
    assert_ne!(of(b"ab"), of(b"ba"));

    let mut le = Fnv1a::new();
    le.write_u64(0x0102_0304_0506_0708);
    // FNV-1a over the little-endian byte sequence 08 07 06 05 04 03 02 01.
    assert_eq!(
        le.finish(),
        of(&[0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01])
    );
}

#[test]
fn u128_writes_two_u64_words_low_first() {
    let mut as_u128 = Fnv1a::new();
    as_u128.write_u128(u128::from(u64::MAX) << 64 | 42);
    let mut as_words = Fnv1a::new();
    as_words.write_u64(42);
    as_words.write_u64(u64::MAX);
    assert_eq!(as_u128.finish(), as_words.finish());
}
