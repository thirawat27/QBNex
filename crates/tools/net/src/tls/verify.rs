//! Checking signatures: the certificate chain (through webpki) and the server's handshake
//! signature.

use rsa::signature::Verifier;
use rsa::signature::hazmat::PrehashVerifier;
use rsa::traits::PublicKeyParts;
use rustls::SignatureScheme;
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::pki_types::{AlgorithmIdentifier, InvalidSignature, SignatureVerificationAlgorithm, alg_id};
use sha2::Digest;

macro_rules! ecdsa_verifier {
    ($name:ident, $ty:ident, $key_alg:expr, $sig_alg:expr, $curve:ident, $hash:ty) => {
        #[derive(Debug)]
        struct $ty;

        impl SignatureVerificationAlgorithm for $ty {
            fn public_key_alg_id(&self) -> AlgorithmIdentifier {
                $key_alg
            }

            fn signature_alg_id(&self) -> AlgorithmIdentifier {
                $sig_alg
            }

            fn verify_signature(&self, public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<(), InvalidSignature> {
                let signature = $curve::ecdsa::DerSignature::try_from(signature).map_err(|_| InvalidSignature)?;
                let key = $curve::ecdsa::VerifyingKey::from_sec1_bytes(public_key).map_err(|_| InvalidSignature)?;
                let digest = <$hash>::digest(message);
                key.verify_prehash(&digest, &signature).map_err(|_| InvalidSignature)
            }
        }

        pub const $name: &dyn SignatureVerificationAlgorithm = &$ty;
    };
}

ecdsa_verifier!(ECDSA_P256_SHA256, EcdsaP256Sha256, alg_id::ECDSA_P256, alg_id::ECDSA_SHA256, p256, sha2::Sha256);
ecdsa_verifier!(ECDSA_P256_SHA384, EcdsaP256Sha384, alg_id::ECDSA_P256, alg_id::ECDSA_SHA384, p256, sha2::Sha384);
ecdsa_verifier!(ECDSA_P384_SHA256, EcdsaP384Sha256, alg_id::ECDSA_P384, alg_id::ECDSA_SHA256, p384, sha2::Sha256);
ecdsa_verifier!(ECDSA_P384_SHA384, EcdsaP384Sha384, alg_id::ECDSA_P384, alg_id::ECDSA_SHA384, p384, sha2::Sha384);

#[derive(Debug)]
struct Ed25519Verifier;

impl SignatureVerificationAlgorithm for Ed25519Verifier {
    fn public_key_alg_id(&self) -> AlgorithmIdentifier {
        alg_id::ED25519
    }

    fn signature_alg_id(&self) -> AlgorithmIdentifier {
        alg_id::ED25519
    }

    fn verify_signature(&self, public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<(), InvalidSignature> {
        let key: &[u8; 32] = public_key.try_into().map_err(|_| InvalidSignature)?;
        let signature = ed25519_dalek::Signature::from_slice(signature).map_err(|_| InvalidSignature)?;
        // strict: no small-order keys, no malleable signatures
        ed25519_dalek::VerifyingKey::from_bytes(key).map_err(|_| InvalidSignature)?.verify_strict(message, &signature).map_err(|_| InvalidSignature)
    }
}

pub const ED25519: &dyn SignatureVerificationAlgorithm = &Ed25519Verifier;

/// The smallest RSA key accepted, as webpki's own providers: 2048 bits.
const RSA_MIN_BITS: usize = 2048;

/// An RSA public key (PKCS#1 DER) of at least `RSA_MIN_BITS`.
pub(super) fn rsa_key(public_key: &[u8]) -> Result<rsa::PublicKey, InvalidSignature> {
    use rsa::pkcs1::DecodeRsaPublicKey;
    let key = rsa::PublicKey::from_pkcs1_der(public_key).map_err(|_| InvalidSignature)?;
    if key.size() * 8 < RSA_MIN_BITS {
        return Err(InvalidSignature);
    }
    Ok(key)
}

macro_rules! rsa_verifier {
    ($name:ident, $ty:ident, $sig_alg:expr, $scheme:ident, $hash:ty) => {
        #[derive(Debug)]
        struct $ty;

        impl SignatureVerificationAlgorithm for $ty {
            fn public_key_alg_id(&self) -> AlgorithmIdentifier {
                alg_id::RSA_ENCRYPTION
            }

            fn signature_alg_id(&self) -> AlgorithmIdentifier {
                $sig_alg
            }

            fn verify_signature(&self, public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<(), InvalidSignature> {
                let key = rsa_key(public_key)?;
                let signature = rsa::$scheme::Signature::try_from(signature).map_err(|_| InvalidSignature)?;
                rsa::$scheme::VerifyingKey::<$hash>::new(key).verify(message, &signature).map_err(|_| InvalidSignature)
            }
        }

        pub const $name: &dyn SignatureVerificationAlgorithm = &$ty;
    };
}

rsa_verifier!(RSA_PKCS1_SHA256, RsaPkcs1Sha256, alg_id::RSA_PKCS1_SHA256, pkcs1v15, sha2::Sha256);
rsa_verifier!(RSA_PKCS1_SHA384, RsaPkcs1Sha384, alg_id::RSA_PKCS1_SHA384, pkcs1v15, sha2::Sha384);
rsa_verifier!(RSA_PKCS1_SHA512, RsaPkcs1Sha512, alg_id::RSA_PKCS1_SHA512, pkcs1v15, sha2::Sha512);
rsa_verifier!(RSA_PSS_SHA256, RsaPssSha256, alg_id::RSA_PSS_SHA256, pss, sha2::Sha256);
rsa_verifier!(RSA_PSS_SHA384, RsaPssSha384, alg_id::RSA_PSS_SHA384, pss, sha2::Sha384);
rsa_verifier!(RSA_PSS_SHA512, RsaPssSha512, alg_id::RSA_PSS_SHA512, pss, sha2::Sha512);

pub static ALGORITHMS: WebPkiSupportedAlgorithms = WebPkiSupportedAlgorithms {
    all: &[
        ECDSA_P256_SHA256,
        ECDSA_P256_SHA384,
        ECDSA_P384_SHA256,
        ECDSA_P384_SHA384,
        ED25519,
        RSA_PKCS1_SHA256,
        RSA_PKCS1_SHA384,
        RSA_PKCS1_SHA512,
        RSA_PSS_SHA256,
        RSA_PSS_SHA384,
        RSA_PSS_SHA512,
    ],
    mapping: &[
        (SignatureScheme::ECDSA_NISTP384_SHA384, &[ECDSA_P384_SHA384, ECDSA_P256_SHA384]),
        (SignatureScheme::ECDSA_NISTP256_SHA256, &[ECDSA_P256_SHA256, ECDSA_P384_SHA256]),
        (SignatureScheme::ED25519, &[ED25519]),
        (SignatureScheme::RSA_PSS_SHA512, &[RSA_PSS_SHA512]),
        (SignatureScheme::RSA_PSS_SHA384, &[RSA_PSS_SHA384]),
        (SignatureScheme::RSA_PSS_SHA256, &[RSA_PSS_SHA256]),
        (SignatureScheme::RSA_PKCS1_SHA512, &[RSA_PKCS1_SHA512]),
        (SignatureScheme::RSA_PKCS1_SHA384, &[RSA_PKCS1_SHA384]),
        (SignatureScheme::RSA_PKCS1_SHA256, &[RSA_PKCS1_SHA256]),
    ],
};
