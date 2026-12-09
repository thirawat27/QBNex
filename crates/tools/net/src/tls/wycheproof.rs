//! Wycheproof's test vectors (<https://github.com/C2SP/wycheproof>, Apache-2.0; see
//! `testdata/wycheproof/NOTICE`) against what this provider checks: the handshake and
//! certificate signatures (malformed DER, wrong curves, malleable and edge-case
//! signatures), the peer's key share (points off the curve, low-order X25519 keys), and
//! the AEADs the records are sealed with. The files keep only the fields used here.
//! A case marked "acceptable" may go either way and is not checked.

use aes_gcm::aead::{AeadInOut, KeyInit, Nonce, Tag};
use rustls::crypto::SupportedKxGroup;
use rustls::pki_types::SignatureVerificationAlgorithm;
use serde_json::Value;

use super::{kx, verify};

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn field<'a>(v: &'a Value, name: &str) -> &'a str {
    v[name].as_str().unwrap_or_else(|| panic!("no {name} in {v}"))
}

/// Every (group, test, valid) with a definite answer.
fn cases(v: &Value) -> Vec<(&Value, &Value, bool)> {
    let mut out = Vec::new();
    for g in v["groups"].as_array().unwrap() {
        for t in g["tests"].as_array().unwrap() {
            match field(t, "result") {
                "valid" => out.push((g, t, true)),
                "invalid" => out.push((g, t, false)),
                _ => {}
            }
        }
    }
    out
}

/// Runs `check` on every definite case and lists the test ids whose answer was wrong.
fn run(json: &str, check: impl Fn(&Value, &Value) -> bool) {
    let v: Value = serde_json::from_str(json).unwrap();
    let all = cases(&v);
    let wrong: Vec<u64> = all.iter().filter(|(g, t, valid)| check(g, t) != *valid).map(|(_, t, _)| t["id"].as_u64().unwrap()).collect();
    assert!(all.len() > 50, "{}: only {} cases", field(&v, "algorithm"), all.len());
    assert!(wrong.is_empty(), "{}: wrong answer for test ids {wrong:?}", field(&v, "algorithm"));
}

fn signatures(json: &str, alg: &dyn SignatureVerificationAlgorithm) {
    run(json, |g, t| alg.verify_signature(&unhex(field(g, "key")), &unhex(field(t, "msg")), &unhex(field(t, "sig"))).is_ok());
}

#[test]
fn ecdsa_p256_sha256() {
    signatures(include_str!("testdata/wycheproof/ecdsa_secp256r1_sha256_test.json"), verify::ECDSA_P256_SHA256);
}

#[test]
fn ecdsa_p384_sha384() {
    signatures(include_str!("testdata/wycheproof/ecdsa_secp384r1_sha384_test.json"), verify::ECDSA_P384_SHA384);
}

#[test]
fn ed25519() {
    signatures(include_str!("testdata/wycheproof/ed25519_test.json"), verify::ED25519);
}

#[test]
fn rsa_pkcs1_2048_sha256() {
    signatures(include_str!("testdata/wycheproof/rsa_signature_2048_sha256_test.json"), verify::RSA_PKCS1_SHA256);
}

#[test]
fn rsa_pss_2048_sha256() {
    signatures(include_str!("testdata/wycheproof/rsa_pss_2048_sha256_mgf1_32_test.json"), verify::RSA_PSS_SHA256);
}

/// A key share is taken exactly when the vector's public key is a valid one (the
/// private key is this side's own, made fresh for each exchange).
fn shares(json: &str, group: &dyn SupportedKxGroup) {
    run(json, |_, t| group.start().unwrap().complete(&unhex(field(t, "public"))).is_ok());
}

#[test]
fn ecdh_p256_shares() {
    shares(include_str!("testdata/wycheproof/ecdh_secp256r1_ecpoint_test.json"), &kx::SecP256R1);
}

#[test]
fn ecdh_p384_shares() {
    shares(include_str!("testdata/wycheproof/ecdh_secp384r1_ecpoint_test.json"), &kx::SecP384R1);
}

/// X25519 takes any 32 bytes, except a low-order point, whose shared secret is zero
/// whatever the private key (RFC 8446 section 7.4.2); Wycheproof marks those
/// "acceptable", so they are checked here by their flag.
#[test]
fn x25519_shares() {
    let v: Value = serde_json::from_str(include_str!("testdata/wycheproof/x25519_test.json")).unwrap();
    let (mut zero, mut other) = (0, 0);
    for g in v["groups"].as_array().unwrap() {
        for t in g["tests"].as_array().unwrap() {
            let low_order = t["flags"].as_array().unwrap().iter().any(|f| f == "ZeroSharedSecret");
            let taken = kx::X25519.start().unwrap().complete(&unhex(field(t, "public"))).is_ok();
            if low_order {
                assert!(!taken, "test {}: a low-order point was taken", t["id"]);
                zero += 1;
            } else if field(t, "result") == "valid" {
                assert!(taken, "test {}: a valid share was refused", t["id"]);
                other += 1;
            }
        }
    }
    assert!(zero > 5 && other > 50, "{zero} low-order, {other} valid");
}

/// Opens `ct || tag`; for a valid case also seals `msg` and compares.
fn aead<A: AeadInOut + KeyInit>(json: &str, key_bits: u64) {
    run(json, |g, t| {
        if g["ivSize"] != 96 || g["tagSize"] != 128 || g["keySize"] != key_bits {
            // a size the TLS suites never use: answered as the vector says, so it is not counted wrong
            return field(t, "result") == "valid";
        }
        let a = A::new_from_slice(&unhex(field(t, "key"))).unwrap();
        let nonce = Nonce::<A>::try_from(&unhex(field(t, "iv"))[..]).unwrap();
        let aad = unhex(field(t, "aad"));
        let mut buf = unhex(field(t, "ct"));
        let Ok(tag) = Tag::<A>::try_from(&unhex(field(t, "tag"))[..]) else { return false };
        if a.decrypt_inout_detached(&nonce, &aad, buf.as_mut_slice().into(), &tag).is_err() || buf != unhex(field(t, "msg")) {
            return false;
        }
        let mut sealed = unhex(field(t, "msg"));
        let t2 = a.encrypt_inout_detached(&nonce, &aad, sealed.as_mut_slice().into()).unwrap();
        sealed == unhex(field(t, "ct")) && t2[..] == unhex(field(t, "tag"))[..]
    });
}

#[test]
fn aes_128_gcm() {
    aead::<aes_gcm::Aes128Gcm>(include_str!("testdata/wycheproof/aes_gcm_test.json"), 128);
}

#[test]
fn aes_256_gcm() {
    aead::<aes_gcm::Aes256Gcm>(include_str!("testdata/wycheproof/aes_gcm_test.json"), 256);
}

#[test]
fn chacha20_poly1305() {
    aead::<chacha20poly1305::ChaCha20Poly1305>(include_str!("testdata/wycheproof/chacha20_poly1305_test.json"), 256);
}
