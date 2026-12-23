//! Key exchange: X25519, P-256 and P-384 (ephemeral, a new key for each connection).

use getrandom::SysRng;
use getrandom::rand_core::{TryCryptoRng, TryRng};
use p256::elliptic_curve::Generate;
use rustls::crypto::{ActiveKeyExchange, SharedSecret, SupportedKxGroup};
use rustls::{NamedGroup, PeerMisbehaved};
use std::convert::Infallible;

fn bad_share() -> rustls::Error {
    rustls::Error::from(PeerMisbehaved::InvalidKeyShare)
}

/// `rng` for a crate that takes only a source that cannot fail: a failure is noted in
/// `failed`, and what was made with it must not be used.
struct Noted<'a, R> {
    rng: &'a mut R,
    failed: bool,
}

impl<R: TryCryptoRng> Noted<'_, R> {
    fn note<T: Default>(&mut self, got: Result<T, R::Error>) -> Result<T, Infallible> {
        self.failed |= got.is_err();
        Ok(got.unwrap_or_default())
    }
}

impl<R: TryCryptoRng> TryRng for Noted<'_, R> {
    type Error = Infallible;
    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        let got = self.rng.try_next_u32();
        self.note(got)
    }
    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        let got = self.rng.try_next_u64();
        self.note(got)
    }
    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Infallible> {
        let got = self.rng.try_fill_bytes(dst);
        self.note(got)
    }
}

impl<R: TryCryptoRng> TryCryptoRng for Noted<'_, R> {}

/// A new X25519 key from `rng`.
pub(super) fn x25519_secret<R: TryCryptoRng>(rng: &mut R) -> Result<x25519_dalek::EphemeralSecret, rustls::Error> {
    let mut rng = Noted { rng, failed: false };
    let secret = x25519_dalek::EphemeralSecret::random_from_rng(&mut rng);
    if rng.failed { Err(rustls::Error::FailedToGetRandomBytes) } else { Ok(secret) }
}

#[derive(Debug)]
pub struct X25519;

impl SupportedKxGroup for X25519 {
    fn name(&self) -> NamedGroup {
        NamedGroup::X25519
    }

    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, rustls::Error> {
        let priv_key = x25519_secret(&mut SysRng)?;
        let pub_key = x25519_dalek::PublicKey::from(&priv_key);
        Ok(Box::new(X25519Exchange { priv_key, pub_key }))
    }
}

struct X25519Exchange {
    priv_key: x25519_dalek::EphemeralSecret,
    pub_key: x25519_dalek::PublicKey,
}

impl ActiveKeyExchange for X25519Exchange {
    fn complete(self: Box<Self>, peer: &[u8]) -> Result<SharedSecret, rustls::Error> {
        let peer: [u8; 32] = peer.try_into().map_err(|_| bad_share())?;
        let shared = self.priv_key.diffie_hellman(&peer.into());
        // RFC 8446 section 7.4.2: an all-zero X25519 result (a low-order point) is refused
        if !shared.was_contributory() {
            return Err(bad_share());
        }
        Ok(SharedSecret::from(shared.as_bytes().as_slice()))
    }

    fn pub_key(&self) -> &[u8] {
        self.pub_key.as_bytes()
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519
    }
}

macro_rules! nist_group {
    ($name:ident, $exchange:ident, $group:expr, $curve:ident) => {
        #[derive(Debug)]
        pub struct $name;

        impl SupportedKxGroup for $name {
            fn name(&self) -> NamedGroup {
                $group
            }

            fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, rustls::Error> {
                let priv_key = $curve::ecdh::EphemeralSecret::try_generate_from_rng(&mut SysRng).map_err(|_| rustls::Error::FailedToGetRandomBytes)?;
                let pub_key = $curve::PublicKey::from(&priv_key).to_sec1_bytes();
                Ok(Box::new($exchange { priv_key, pub_key }))
            }
        }

        struct $exchange {
            priv_key: $curve::ecdh::EphemeralSecret,
            pub_key: Box<[u8]>,
        }

        impl ActiveKeyExchange for $exchange {
            fn complete(self: Box<Self>, peer: &[u8]) -> Result<SharedSecret, rustls::Error> {
                // from_sec1_bytes refuses the point at infinity and points off the curve
                let theirs = $curve::PublicKey::from_sec1_bytes(peer).map_err(|_| bad_share())?;
                Ok(SharedSecret::from(self.priv_key.diffie_hellman(&theirs).raw_secret_bytes().as_slice()))
            }

            fn pub_key(&self) -> &[u8] {
                &self.pub_key
            }

            fn group(&self) -> NamedGroup {
                $group
            }
        }
    };
}

nist_group!(SecP256R1, SecP256R1Exchange, NamedGroup::secp256r1, p256);
nist_group!(SecP384R1, SecP384R1Exchange, NamedGroup::secp384r1, p384);

/// In order of preference: X25519 is the fastest and the one most servers pick.
pub const ALL_KX_GROUPS: &[&dyn SupportedKxGroup] = &[&X25519, &SecP256R1, &SecP384R1];
