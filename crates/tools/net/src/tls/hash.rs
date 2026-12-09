//! SHA-256 and SHA-384, and HMAC over them, for rustls (the transcript hash, HKDF in TLS
//! 1.3 and the PRF in TLS 1.2 are built on these).

use hmac::{KeyInit, Mac};
use rustls::crypto::{self, hash};
use sha2::digest::{Digest, OutputSizeUser};
use sha2::{Sha256, Sha384};

macro_rules! impl_hash {
    ($name:ident, $hasher:ident, $context:ident, $ty:ty, $algo:expr) => {
        struct $hasher;

        impl hash::Hash for $hasher {
            fn start(&self) -> Box<dyn hash::Context> {
                Box::new($context(<$ty>::new()))
            }

            fn hash(&self, data: &[u8]) -> hash::Output {
                hash::Output::new(&<$ty>::digest(data)[..])
            }

            fn output_len(&self) -> usize {
                <$ty as OutputSizeUser>::output_size()
            }

            fn algorithm(&self) -> hash::HashAlgorithm {
                $algo
            }
        }

        struct $context($ty);

        impl hash::Context for $context {
            fn fork_finish(&self) -> hash::Output {
                hash::Output::new(&self.0.clone().finalize()[..])
            }

            fn fork(&self) -> Box<dyn hash::Context> {
                Box::new($context(self.0.clone()))
            }

            fn finish(self: Box<Self>) -> hash::Output {
                hash::Output::new(&self.0.finalize()[..])
            }

            fn update(&mut self, data: &[u8]) {
                self.0.update(data);
            }
        }

        pub const $name: &dyn hash::Hash = &$hasher;
    };
}

impl_hash!(SHA256, HashSha256, ContextSha256, Sha256, hash::HashAlgorithm::SHA256);
impl_hash!(SHA384, HashSha384, ContextSha384, Sha384, hash::HashAlgorithm::SHA384);

macro_rules! impl_hmac {
    ($name:ident, $hmac:ident, $key:ident, $ty:ty) => {
        struct $hmac;

        impl crypto::hmac::Hmac for $hmac {
            fn with_key(&self, key: &[u8]) -> Box<dyn crypto::hmac::Key> {
                // HMAC takes a key of any length (a long one is hashed first)
                Box::new($key(hmac::Hmac::<$ty>::new_from_slice(key).expect("HMAC accepts a key of any length")))
            }

            fn hash_output_len(&self) -> usize {
                <$ty as OutputSizeUser>::output_size()
            }
        }

        struct $key(hmac::Hmac<$ty>);

        impl crypto::hmac::Key for $key {
            fn sign_concat(&self, first: &[u8], middle: &[&[u8]], last: &[u8]) -> crypto::hmac::Tag {
                let mut ctx = self.0.clone();
                ctx.update(first);
                for m in middle {
                    ctx.update(m);
                }
                ctx.update(last);
                crypto::hmac::Tag::new(&ctx.finalize().into_bytes()[..])
            }

            fn tag_len(&self) -> usize {
                <$ty as OutputSizeUser>::output_size()
            }
        }

        pub const $name: &dyn crypto::hmac::Hmac = &$hmac;
    };
}

impl_hmac!(HMAC_SHA256, HmacSha256, HmacKeySha256, Sha256);
impl_hmac!(HMAC_SHA384, HmacSha384, HmacKeySha384, Sha384);
