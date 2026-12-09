//! The cryptography rustls runs on: a `CryptoProvider` built from RustCrypto's crates, all
//! pure Rust (no ring, no aws-lc, nothing in C or C++).
//!
//! It is a client provider only: it agrees keys, encrypts records and checks the
//! server's certificate chain and handshake signature. It cannot sign, so it cannot serve
//! TLS or present a client certificate.
//!
//! - TLS 1.3: AES-128-GCM-SHA256, AES-256-GCM-SHA384, ChaCha20-Poly1305-SHA256.
//! - TLS 1.2: ECDHE with ECDSA or RSA, each with AES-128-GCM, AES-256-GCM and
//!   ChaCha20-Poly1305.
//! - Key exchange: X25519, P-256, P-384.
//! - Signatures checked: ECDSA P-256 and P-384 (SHA-256, SHA-384), RSA PKCS#1 v1.5 and
//!   PSS (SHA-256, SHA-384, SHA-512; keys of 2048 bits or more), Ed25519.
//!
//! Adapted from rustls-rustcrypto (<https://github.com/RustCrypto/rustls-rustcrypto>),
//! Copyright (c) 2023-2026 Steve Fan, ctz, MIT OR Apache-2.0; its notice is in
//! `LICENSE-rustls-rustcrypto` next to this file. Changes: client side only, no `paste`
//! macros, the record lengths are checked before they are subtracted from, the AEAD
//! confidentiality limits of RFC 8446 section 5.5 are set, the key material a suite hands
//! out for kernel TLS names the right cipher, RSA keys under 2048 bits are refused, and
//! TLS 1.2 no longer offers ECDSA P-521, which it could not check.

use std::sync::Arc;

use rustls::crypto::{CipherSuiteCommon, CryptoProvider, GetRandomFailed, KeyExchangeAlgorithm, KeyProvider, SecureRandom};
use rustls::{CipherSuite, SignatureScheme, SupportedCipherSuite, Tls12CipherSuite, Tls13CipherSuite};

mod aead;
mod hash;
mod kx;
#[cfg(test)]
mod tests;
mod verify;
#[cfg(test)]
mod wycheproof;

/// The provider for a rustls client.
pub fn provider() -> CryptoProvider {
    CryptoProvider {
        cipher_suites: ALL_CIPHER_SUITES.to_vec(),
        kx_groups: kx::ALL_KX_GROUPS.to_vec(),
        signature_verification_algorithms: verify::ALGORITHMS,
        secure_random: &Provider,
        key_provider: &Provider,
    }
}

/// The provider with TLS 1.3 only, for the tools' own downloads (updates, packages,
/// the registry), whose hosts all speak it: a server that offers only TLS 1.2 is
/// refused instead of being met with the older protocol. (rustls offers a version
/// only when the provider has a cipher suite for it.)
pub fn provider_tls13() -> CryptoProvider {
    CryptoProvider { cipher_suites: ALL_CIPHER_SUITES.iter().copied().filter(|s| matches!(s, SupportedCipherSuite::Tls13(_))).collect(), ..provider() }
}

#[derive(Debug)]
struct Provider;

impl SecureRandom for Provider {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), GetRandomFailed> {
        getrandom::fill(bytes).map_err(|_| GetRandomFailed)
    }
}

impl KeyProvider for Provider {
    fn load_private_key(&self, _key_der: rustls::pki_types::PrivateKeyDer<'static>) -> Result<Arc<dyn rustls::sign::SigningKey>, rustls::Error> {
        // a client that checks servers only: nothing here signs
        Err(rustls::Error::General("this TLS provider verifies only and cannot load a private key".into()))
    }
}

/// RFC 8446 section 5.5: at most 2^24.5 full records under one AES-GCM key; rustls
/// rounds it down to 2^24, as its own providers do.
const AES_GCM_LIMIT: u64 = 1 << 24;
/// ChaCha20-Poly1305 has no practical limit (2^64 records).
const CHACHA_LIMIT: u64 = u64::MAX;

const TLS12_ECDSA_SCHEMES: &[SignatureScheme] = &[SignatureScheme::ECDSA_NISTP256_SHA256, SignatureScheme::ECDSA_NISTP384_SHA384, SignatureScheme::ED25519];

const TLS12_RSA_SCHEMES: &[SignatureScheme] = &[
    SignatureScheme::RSA_PSS_SHA512,
    SignatureScheme::RSA_PSS_SHA384,
    SignatureScheme::RSA_PSS_SHA256,
    SignatureScheme::RSA_PKCS1_SHA512,
    SignatureScheme::RSA_PKCS1_SHA384,
    SignatureScheme::RSA_PKCS1_SHA256,
];

macro_rules! tls12_suite {
    ($suite:ident, $sign:expr, $hash:expr, $hmac:expr, $aead:expr, $limit:expr) => {
        SupportedCipherSuite::Tls12(&Tls12CipherSuite {
            common: CipherSuiteCommon { suite: CipherSuite::$suite, hash_provider: $hash, confidentiality_limit: $limit },
            kx: KeyExchangeAlgorithm::ECDHE,
            sign: $sign,
            aead_alg: $aead,
            prf_provider: &rustls::crypto::tls12::PrfUsingHmac($hmac),
        })
    };
}

macro_rules! tls13_suite {
    ($suite:ident, $hash:expr, $hmac:expr, $aead:expr, $limit:expr) => {
        SupportedCipherSuite::Tls13(&Tls13CipherSuite {
            common: CipherSuiteCommon { suite: CipherSuite::$suite, hash_provider: $hash, confidentiality_limit: $limit },
            hkdf_provider: &rustls::crypto::tls13::HkdfUsingHmac($hmac),
            aead_alg: $aead,
            quic: None,
        })
    };
}

pub const TLS13_AES_128_GCM_SHA256: SupportedCipherSuite = tls13_suite!(TLS13_AES_128_GCM_SHA256, hash::SHA256, hash::HMAC_SHA256, &aead::TLS13_AES128_GCM, AES_GCM_LIMIT);
pub const TLS13_AES_256_GCM_SHA384: SupportedCipherSuite = tls13_suite!(TLS13_AES_256_GCM_SHA384, hash::SHA384, hash::HMAC_SHA384, &aead::TLS13_AES256_GCM, AES_GCM_LIMIT);
pub const TLS13_CHACHA20_POLY1305_SHA256: SupportedCipherSuite =
    tls13_suite!(TLS13_CHACHA20_POLY1305_SHA256, hash::SHA256, hash::HMAC_SHA256, &aead::ChaCha20Poly1305, CHACHA_LIMIT);

pub const TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256: SupportedCipherSuite =
    tls12_suite!(TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256, TLS12_ECDSA_SCHEMES, hash::SHA256, hash::HMAC_SHA256, &aead::TLS12_AES128_GCM, AES_GCM_LIMIT);
pub const TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384: SupportedCipherSuite =
    tls12_suite!(TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384, TLS12_ECDSA_SCHEMES, hash::SHA384, hash::HMAC_SHA384, &aead::TLS12_AES256_GCM, AES_GCM_LIMIT);
pub const TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256: SupportedCipherSuite =
    tls12_suite!(TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256, TLS12_ECDSA_SCHEMES, hash::SHA256, hash::HMAC_SHA256, &aead::ChaCha20Poly1305, CHACHA_LIMIT);
pub const TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256: SupportedCipherSuite =
    tls12_suite!(TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256, TLS12_RSA_SCHEMES, hash::SHA256, hash::HMAC_SHA256, &aead::TLS12_AES128_GCM, AES_GCM_LIMIT);
pub const TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384: SupportedCipherSuite =
    tls12_suite!(TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384, TLS12_RSA_SCHEMES, hash::SHA384, hash::HMAC_SHA384, &aead::TLS12_AES256_GCM, AES_GCM_LIMIT);
pub const TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256: SupportedCipherSuite =
    tls12_suite!(TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256, TLS12_RSA_SCHEMES, hash::SHA256, hash::HMAC_SHA256, &aead::ChaCha20Poly1305, CHACHA_LIMIT);

/// In order of preference: TLS 1.3 first, then forward-secret TLS 1.2 (AES-GCM before
/// ChaCha20, as the rustls providers order them).
pub static ALL_CIPHER_SUITES: &[SupportedCipherSuite] = &[
    TLS13_AES_256_GCM_SHA384,
    TLS13_AES_128_GCM_SHA256,
    TLS13_CHACHA20_POLY1305_SHA256,
    TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
    TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
    TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
    TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
    TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
    TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256,
];
