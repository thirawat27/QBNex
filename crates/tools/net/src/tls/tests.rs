//! Known answers for each building block, then full handshakes over memory for every
//! cipher suite and key-exchange group, against a rustls server that runs this provider
//! with a test-only signer. The certificates in `testdata/` are made for these tests only
//! (a CA, and a P-256 and an RSA-2048 server certificate for "localhost").

use std::sync::Arc;

use rustls::crypto::cipher::{AeadKey, InboundOpaqueMessage, Iv, Tls12AeadAlgorithm, Tls13AeadAlgorithm};
use rustls::crypto::tls12::Prf;
use rustls::crypto::tls13::Hkdf;
use rustls::crypto::{CryptoProvider, KeyProvider, SupportedKxGroup};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::sign::{Signer, SigningKey};
use rustls::{ClientConfig, ClientConnection, ContentType, ProtocolVersion, RootCertStore, ServerConfig, ServerConnection, SignatureAlgorithm, SignatureScheme, SupportedCipherSuite};

use super::*;

fn unhex(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

// ----- known answers -----

#[test]
fn hmac_rfc_4231_case_2() {
    let tag = hash::HMAC_SHA256.with_key(b"Jefe").sign(&[b"what do ya want for nothing?"]);
    assert_eq!(tag.as_ref(), unhex("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"));
    let tag = hash::HMAC_SHA384.with_key(b"Jefe").sign(&[b"what do ya ", b"want for nothing?"]);
    assert_eq!(tag.as_ref(), unhex("af45d2e376484031617f78d2b58a6b1b9c7ef464f5a01b47e42ec3736322445e8e2240ca5e69e2c78b3239ecfab21649"));
}

#[test]
fn hashes() {
    assert_eq!(hash::SHA256.hash(b"abc").as_ref(), unhex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    let mut ctx = hash::SHA384.start();
    ctx.update(b"a");
    let fork = ctx.fork();
    ctx.update(b"bc");
    assert_eq!(ctx.fork_finish().as_ref(), unhex("cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7"));
    assert_eq!(fork.finish().as_ref(), hash::SHA384.hash(b"a").as_ref());
}

#[test]
fn hkdf_rfc_5869_case_1() {
    let ikm = [0x0b; 22];
    let salt = unhex("000102030405060708090a0b0c");
    let info = unhex("f0f1f2f3f4f5f6f7f8f9");
    let mut okm = [0u8; 42];
    rustls::crypto::tls13::HkdfUsingHmac(hash::HMAC_SHA256).extract_from_secret(Some(&salt), &ikm).expand_slice(&[&info], &mut okm).unwrap();
    assert_eq!(okm.to_vec(), unhex("3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"));
    // the same input under SHA-384 (worked out with OpenSSL's HKDF)
    let mut okm = [0u8; 48];
    rustls::crypto::tls13::HkdfUsingHmac(hash::HMAC_SHA384).extract_from_secret(Some(&salt), &ikm).expand_slice(&[&info], &mut okm).unwrap();
    assert_eq!(okm.to_vec(), unhex("9b5097a86038b805309076a44b3a9f38063e25b516dcbf369f394cfab43685f748b6457763e4f0204fc5d95d1da3e625"));
}

#[test]
fn tls12_prf() {
    // the TLS 1.2 PRF test vector posted to the IETF TLS list, checked with OpenSSL
    let secret = unhex("9bbe436ba940f017b17652849a71db35");
    let seed = unhex("a0ba9f936cda311827a6f796ffd5198c");
    let mut out = [0u8; 100];
    rustls::crypto::tls12::PrfUsingHmac(hash::HMAC_SHA256).for_secret(&mut out, &secret, b"test label", &seed);
    assert_eq!(
        out.to_vec(),
        unhex(
            "e3f229ba727be17b8d122620557cd453c2aab21d07c3d495329b52d4e61edb5a6b301791e90d35c9c9a46b4e14baf9af0fa022f7077def17abfd3797c0564bab
             4fbc91666e9def9b97fce34f796789baa48082d122ee42c5a72e5a5110fff70187347b66"
        )
    );
    let mut out = [0u8; 48];
    rustls::crypto::tls12::PrfUsingHmac(hash::HMAC_SHA384).for_secret(&mut out, &secret, b"test label", &seed);
    assert_eq!(out.to_vec(), unhex("dd88775cd827187b67a3f7652b5c13f715791cc46e0274a6d3fb16651103defc544cd8afb68369a219bb918b8b21ddb1"));
}

/// Encrypts `plain` with `aad` and checks cipher text and tag against the known answer.
fn aead_answer<A: aes_gcm::aead::AeadInOut + aes_gcm::aead::KeyInit>(key: &str, nonce: &str, aad: &str, plain: &str, cipher: &str, tag: &str) {
    let a = A::new_from_slice(&unhex(key)).unwrap();
    let nonce = aes_gcm::aead::Nonce::<A>::try_from(&unhex(nonce)[..]).unwrap();
    let mut buf = unhex(plain);
    let t = a.encrypt_inout_detached(&nonce, &unhex(aad), buf.as_mut_slice().into()).unwrap();
    assert_eq!(buf, unhex(cipher));
    assert_eq!(t.to_vec(), unhex(tag));
}

#[test]
fn aes_gcm_nist_cases_3_and_15() {
    let iv = "cafebabefacedbaddecaf888";
    let p = "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b391aafd255";
    aead_answer::<aes_gcm::Aes128Gcm>(
        "feffe9928665731c6d6a8f9467308308",
        iv,
        "",
        p,
        "42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa051ba30b396a0aac973d58e091473f5985",
        "4d5c2af327cd64a62cf35abd2ba6fab4",
    );
    aead_answer::<aes_gcm::Aes256Gcm>(
        "feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308",
        iv,
        "",
        p,
        "522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662898015ad",
        "b094dac5d93471bdec1a502270e3cc6c",
    );
}

#[test]
fn chacha20_poly1305_rfc_8439() {
    aead_answer::<chacha20poly1305::ChaCha20Poly1305>(
        "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f",
        "070000004041424344454647",
        "50515253c0c1c2c3c4c5c6c7",
        "4c616469657320616e642047656e746c656d656e206f662074686520636c617373206f66202739393a204966204920636f756c64206f6666657220796f75206f6e6c79206f6e652074697020666f7220746865206675747572652c2073756e73637265656e20776f756c642062652069742e",
        "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b6116",
        "1ae10b594f09e26a7e902ecbd0600691",
    );
}

const SIGNED: &[u8] = include_bytes!("testdata/signed.txt");

/// Signatures made with OpenSSL over `testdata/signed.txt`: each verifies with its own
/// algorithm and fails with a changed message.
#[test]
fn signature_answers() {
    let cases: [(&dyn rustls::pki_types::SignatureVerificationAlgorithm, &[u8], &[u8]); 4] = [
        (verify::ECDSA_P256_SHA256, include_bytes!("testdata/ecdsa.pub.sec1"), include_bytes!("testdata/ecdsa_p256_sha256.sig")),
        (verify::RSA_PSS_SHA256, include_bytes!("testdata/rsa.pub.der"), include_bytes!("testdata/rsa_pss_sha256.sig")),
        (verify::RSA_PKCS1_SHA384, include_bytes!("testdata/rsa.pub.der"), include_bytes!("testdata/rsa_pkcs1_sha384.sig")),
        (verify::ED25519, include_bytes!("testdata/ed25519.pub"), include_bytes!("testdata/ed25519.sig")),
    ];
    for (alg, key, sig) in cases {
        assert!(alg.verify_signature(key, SIGNED, sig).is_ok(), "{alg:?}");
        assert!(alg.verify_signature(key, b"another message", sig).is_err(), "{alg:?}");
        let mut bad = sig.to_vec();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert!(alg.verify_signature(key, SIGNED, &bad).is_err(), "{alg:?}");
    }
    // the wrong hash for the same key and signature
    assert!(verify::RSA_PSS_SHA384.verify_signature(include_bytes!("testdata/rsa.pub.der"), SIGNED, include_bytes!("testdata/rsa_pss_sha256.sig")).is_err());
    assert!(verify::RSA_PKCS1_SHA256.verify_signature(include_bytes!("testdata/rsa.pub.der"), SIGNED, include_bytes!("testdata/rsa_pkcs1_sha384.sig")).is_err());
}

#[test]
fn a_small_rsa_key_is_refused() {
    // a 1024-bit modulus (PKCS#1 RSAPublicKey): n = 2^1023 + 1, e = 65537; refused by its
    // size before any signature is looked at
    let mut n = vec![0u8; 129];
    n[1] = 0x80;
    n[128] = 1;
    let mut der = vec![0x30, 0x81, 0x89, 0x02, 0x81, 0x81];
    der.extend_from_slice(&n);
    der.extend_from_slice(&[0x02, 0x03, 0x01, 0x00, 0x01]);
    assert!(verify::rsa_key(&der).is_err());
    assert!(verify::rsa_key(include_bytes!("testdata/rsa.pub.der")).is_ok());
}

#[test]
fn key_exchange_agrees_and_refuses_bad_shares() {
    for group in kx::ALL_KX_GROUPS {
        let a = group.start().unwrap();
        let b = group.start().unwrap();
        let (a_pub, b_pub) = (a.pub_key().to_vec(), b.pub_key().to_vec());
        assert_ne!(a_pub, b_pub, "{:?}", group.name());
        let s1 = a.complete(&b_pub).unwrap();
        let s2 = b.complete(&a_pub).unwrap();
        assert_eq!(s1.secret_bytes(), s2.secret_bytes(), "{:?}", group.name());
        assert!(group.start().unwrap().complete(&[1, 2, 3]).is_err(), "a short share: {:?}", group.name());
        assert!(group.start().unwrap().complete(&vec![0u8; a_pub.len()]).is_err(), "an all-zero share: {:?}", group.name());
    }
}

/// Records shorter than their tag come back as a decrypt error, never a panic.
#[test]
fn short_records_are_refused() {
    let key = || AeadKey::from([7u8; 32]);
    let mut decrypters: Vec<Box<dyn rustls::crypto::cipher::MessageDecrypter>> = vec![
        Tls13AeadAlgorithm::decrypter(&aead::TLS13_AES256_GCM, key(), Iv::new([0; 12])),
        Tls13AeadAlgorithm::decrypter(&aead::ChaCha20Poly1305, key(), Iv::new([0; 12])),
        Tls12AeadAlgorithm::decrypter(&aead::ChaCha20Poly1305, key(), &[0; 12]),
        Tls12AeadAlgorithm::decrypter(&aead::TLS12_AES256_GCM, key(), &[0; 4]),
    ];
    for d in &mut decrypters {
        for len in [0usize, 1, 15, 23] {
            let mut buf = vec![0u8; len];
            let m = InboundOpaqueMessage::new(ContentType::ApplicationData, ProtocolVersion::TLSv1_2, &mut buf);
            assert!(matches!(d.decrypt(m, 0), Err(rustls::Error::DecryptError)), "length {len}");
        }
    }
}

/// A record holds at most 16384 bytes of plain text (RFC 5246 section 6.2.1, RFC 8446
/// section 5.1); a server that sends more is refused.
#[test]
fn oversized_records_are_refused() {
    use rustls::crypto::cipher::{MessageDecrypter, MessageEncrypter, OutboundPlainMessage};
    let key = || AeadKey::from([7u8; 32]);
    let iv = || Iv::new([0; 12]);
    let mut pairs: Vec<(Box<dyn MessageEncrypter>, Box<dyn MessageDecrypter>)> = vec![
        (Tls13AeadAlgorithm::encrypter(&aead::TLS13_AES256_GCM, key(), iv()), Tls13AeadAlgorithm::decrypter(&aead::TLS13_AES256_GCM, key(), iv())),
        (Tls13AeadAlgorithm::encrypter(&aead::ChaCha20Poly1305, key(), iv()), Tls13AeadAlgorithm::decrypter(&aead::ChaCha20Poly1305, key(), iv())),
        (Tls12AeadAlgorithm::encrypter(&aead::ChaCha20Poly1305, key(), &[0; 12], &[]), Tls12AeadAlgorithm::decrypter(&aead::ChaCha20Poly1305, key(), &[0; 12])),
        (Tls12AeadAlgorithm::encrypter(&aead::TLS12_AES256_GCM, key(), &[0; 4], &[0; 8]), Tls12AeadAlgorithm::decrypter(&aead::TLS12_AES256_GCM, key(), &[0; 4])),
    ];
    for (i, (e, d)) in pairs.iter_mut().enumerate() {
        for (len, fits) in [(16384usize, true), (16385, false)] {
            let plain = vec![1u8; len];
            let sent = e.encrypt(OutboundPlainMessage { typ: ContentType::ApplicationData, version: ProtocolVersion::TLSv1_2, payload: (&plain[..]).into() }, 0).unwrap();
            let mut buf = sent.payload.as_ref().to_vec();
            let got = d.decrypt(InboundOpaqueMessage::new(ContentType::ApplicationData, ProtocolVersion::TLSv1_2, &mut buf), 0);
            match got {
                Ok(m) => assert!(fits && m.payload.len() == len, "cipher {i} took {len} bytes"),
                Err(err) => assert!(!fits && err == rustls::Error::PeerSentOversizedRecord, "cipher {i}, {len} bytes: {err}"),
            }
        }
    }
}

/// No randomness from the system is an error of the connection, not the end of the program.
#[test]
fn a_failing_random_source_is_an_error() {
    use getrandom::rand_core::{TryCryptoRng, TryRng};
    struct Broken;
    impl TryRng for Broken {
        type Error = std::fmt::Error;
        fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
            Err(std::fmt::Error)
        }
        fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
            Err(std::fmt::Error)
        }
        fn try_fill_bytes(&mut self, _: &mut [u8]) -> Result<(), Self::Error> {
            Err(std::fmt::Error)
        }
    }
    impl TryCryptoRng for Broken {}
    assert!(matches!(kx::x25519_secret(&mut Broken), Err(rustls::Error::FailedToGetRandomBytes)));
}

// ----- handshakes -----

static TEST_KEYS: TestKeys = TestKeys;

#[derive(Debug)]
struct TestKeys;

impl KeyProvider for TestKeys {
    fn load_private_key(&self, key: PrivateKeyDer<'static>) -> Result<Arc<dyn SigningKey>, rustls::Error> {
        use p256::pkcs8::DecodePrivateKey;
        let der = key.secret_der();
        if let Ok(k) = p256::ecdsa::SigningKey::from_pkcs8_der(der) {
            return Ok(Arc::new(TestKey::Ecdsa(k)));
        }
        let k = rsa::PrivateKey::from_pkcs8_der(der).map_err(|e| rustls::Error::General(e.to_string()))?;
        Ok(Arc::new(TestKey::Rsa(rsa::pkcs1v15::SigningKey::new(k))))
    }
}

/// A server key for the tests: ECDSA P-256 with SHA-256, or RSA PKCS#1 with SHA-256
/// (TLS 1.2 only; TLS 1.3 wants PSS, which the RSA suites do not need to show).
#[derive(Clone, Debug)]
enum TestKey {
    Ecdsa(p256::ecdsa::SigningKey),
    Rsa(rsa::pkcs1v15::SigningKey<sha2::Sha256>),
}

impl TestKey {
    fn scheme(&self) -> SignatureScheme {
        match self {
            TestKey::Ecdsa(_) => SignatureScheme::ECDSA_NISTP256_SHA256,
            TestKey::Rsa(_) => SignatureScheme::RSA_PKCS1_SHA256,
        }
    }
}

impl SigningKey for TestKey {
    fn choose_scheme(&self, offered: &[SignatureScheme]) -> Option<Box<dyn Signer>> {
        offered.contains(&self.scheme()).then(|| Box::new(self.clone()) as Box<dyn Signer>)
    }

    fn algorithm(&self) -> SignatureAlgorithm {
        match self {
            TestKey::Ecdsa(_) => SignatureAlgorithm::ECDSA,
            TestKey::Rsa(_) => SignatureAlgorithm::RSA,
        }
    }
}

impl Signer for TestKey {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, rustls::Error> {
        use rsa::signature::{SignatureEncoding, Signer as _};
        Ok(match self {
            TestKey::Ecdsa(k) => {
                let sig: p256::ecdsa::Signature = k.sign(message);
                sig.to_der().to_vec()
            }
            TestKey::Rsa(k) => k.sign(message).to_vec(),
        })
    }

    fn scheme(&self) -> SignatureScheme {
        TestKey::scheme(self)
    }
}

fn cert(der: &'static [u8]) -> CertificateDer<'static> {
    CertificateDer::from(der)
}

fn client_config(trust: bool) -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    if trust {
        roots.add(cert(include_bytes!("testdata/ca.cert.der"))).unwrap();
    }
    Arc::new(
        ClientConfig::builder_with_provider(Arc::new(provider()))
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

/// A server that offers only `suite` and `group`, with the RSA or the ECDSA certificate.
fn server_config(suite: SupportedCipherSuite, group: &'static dyn SupportedKxGroup, rsa_cert: bool) -> Arc<ServerConfig> {
    let p = CryptoProvider { cipher_suites: vec![suite], kx_groups: vec![group], key_provider: &TEST_KEYS, ..provider() };
    let (c, k): (&'static [u8], &'static [u8]) = if rsa_cert {
        (include_bytes!("testdata/rsa.cert.der"), include_bytes!("testdata/rsa.key.der"))
    } else {
        (include_bytes!("testdata/ecdsa.cert.der"), include_bytes!("testdata/ecdsa.key.der"))
    };
    let version = match suite {
        SupportedCipherSuite::Tls13(_) => &rustls::version::TLS13,
        SupportedCipherSuite::Tls12(_) => &rustls::version::TLS12,
    };
    Arc::new(
        ServerConfig::builder_with_provider(Arc::new(p))
            .with_protocol_versions(&[version])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert(c)], PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(k)))
            .unwrap(),
    )
}

/// Moves records both ways until neither side has anything to send.
fn pump(client: &mut ClientConnection, server: &mut ServerConnection) -> Result<(), rustls::Error> {
    loop {
        let mut moved = false;
        let mut buf = Vec::new();
        while client.wants_write() {
            client.write_tls(&mut buf).unwrap();
        }
        if !buf.is_empty() {
            moved = true;
            let mut rd = &buf[..];
            while !rd.is_empty() {
                server.read_tls(&mut rd).unwrap();
                server.process_new_packets()?;
            }
        }
        let mut buf = Vec::new();
        while server.wants_write() {
            server.write_tls(&mut buf).unwrap();
        }
        if !buf.is_empty() {
            moved = true;
            let mut rd = &buf[..];
            while !rd.is_empty() {
                client.read_tls(&mut rd).unwrap();
                client.process_new_packets()?;
            }
        }
        if !moved {
            return Ok(());
        }
    }
}

/// A handshake with `suite` and `group`, then a message each way.
fn handshake(suite: SupportedCipherSuite, group: &'static dyn SupportedKxGroup, rsa_cert: bool) {
    use std::io::{Read, Write};
    let what = format!("{:?} {:?} rsa={rsa_cert}", suite.suite(), group.name());
    let mut client = ClientConnection::new(client_config(true), ServerName::try_from("localhost").unwrap()).unwrap();
    let mut server = ServerConnection::new(server_config(suite, group, rsa_cert)).unwrap();
    pump(&mut client, &mut server).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(client.negotiated_cipher_suite().map(|s| s.suite()), Some(suite.suite()), "{what}");
    assert_eq!(client.negotiated_key_exchange_group().map(|g| g.name()), Some(group.name()), "{what}");
    client.writer().write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    // under the 16 KiB rustls holds of received plaintext before it is read
    server.writer().write_all(&vec![b'x'; 12_000]).unwrap();
    pump(&mut client, &mut server).unwrap();
    let mut got = vec![0u8; 18];
    server.reader().read_exact(&mut got).unwrap();
    assert_eq!(got, b"GET / HTTP/1.1\r\n\r\n", "{what}");
    let mut got = vec![0u8; 12_000];
    client.reader().read_exact(&mut got).unwrap();
    assert!(got.iter().all(|&b| b == b'x'), "{what}");
}

#[test]
fn every_tls13_suite() {
    for suite in [TLS13_AES_128_GCM_SHA256, TLS13_AES_256_GCM_SHA384, TLS13_CHACHA20_POLY1305_SHA256] {
        handshake(suite, &kx::X25519, false);
    }
}

#[test]
fn every_tls12_suite() {
    for suite in [TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256, TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384, TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256] {
        handshake(suite, &kx::SecP256R1, false);
    }
    for suite in [TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256, TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384, TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256] {
        handshake(suite, &kx::X25519, true);
    }
}

#[test]
fn every_key_exchange_group() {
    for group in kx::ALL_KX_GROUPS {
        handshake(TLS13_AES_128_GCM_SHA256, *group, false);
        handshake(TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256, *group, false);
    }
}

#[test]
fn an_untrusted_server_is_refused() {
    let mut client = ClientConnection::new(client_config(false), ServerName::try_from("localhost").unwrap()).unwrap();
    let mut server = ServerConnection::new(server_config(TLS13_AES_128_GCM_SHA256, &kx::X25519, false)).unwrap();
    assert!(matches!(pump(&mut client, &mut server), Err(rustls::Error::InvalidCertificate(_))));
    let mut client = ClientConnection::new(client_config(true), ServerName::try_from("example.com").unwrap()).unwrap();
    let mut server = ServerConnection::new(server_config(TLS13_AES_128_GCM_SHA256, &kx::X25519, false)).unwrap();
    assert!(matches!(pump(&mut client, &mut server), Err(rustls::Error::InvalidCertificate(_))), "another name");
}

/// The tools' own provider meets a TLS 1.3 server and refuses one that offers only TLS 1.2.
#[test]
fn the_tls13_provider_refuses_tls12() {
    let config = |trust| {
        let mut roots = RootCertStore::empty();
        if trust {
            roots.add(cert(include_bytes!("testdata/ca.cert.der"))).unwrap();
        }
        Arc::new(ClientConfig::builder_with_provider(Arc::new(provider_tls13())).with_safe_default_protocol_versions().unwrap().with_root_certificates(roots).with_no_client_auth())
    };
    let mut client = ClientConnection::new(config(true), ServerName::try_from("localhost").unwrap()).unwrap();
    let mut server = ServerConnection::new(server_config(TLS13_AES_128_GCM_SHA256, &kx::X25519, false)).unwrap();
    pump(&mut client, &mut server).unwrap();
    assert_eq!(client.protocol_version(), Some(ProtocolVersion::TLSv1_3));
    let mut client = ClientConnection::new(config(true), ServerName::try_from("localhost").unwrap()).unwrap();
    let mut server = ServerConnection::new(server_config(TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256, &kx::X25519, false)).unwrap();
    assert!(pump(&mut client, &mut server).is_err(), "a TLS 1.2 handshake went through");
    assert!(provider_tls13().cipher_suites.iter().all(|s| matches!(s, SupportedCipherSuite::Tls13(_))));
}

#[test]
fn a_changed_record_is_refused() {
    use std::io::Write;
    for suite in [TLS13_AES_256_GCM_SHA384, TLS13_CHACHA20_POLY1305_SHA256, TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256, TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256] {
        let mut client = ClientConnection::new(client_config(true), ServerName::try_from("localhost").unwrap()).unwrap();
        let mut server = ServerConnection::new(server_config(suite, &kx::X25519, false)).unwrap();
        pump(&mut client, &mut server).unwrap();
        server.writer().write_all(b"hello").unwrap();
        let mut buf = Vec::new();
        while server.wants_write() {
            server.write_tls(&mut buf).unwrap();
        }
        let last = buf.len() - 1;
        buf[last] ^= 0x80;
        client.read_tls(&mut &buf[..]).unwrap();
        assert!(client.process_new_packets().is_err(), "{:?}", suite.suite());
    }
}

/// A real request to GitHub, as qb-update and qbit make. Needs the network:
/// `cargo test -p qb-net -- --ignored tls`.
#[test]
#[ignore = "needs the network"]
fn a_real_https_request_to_github() {
    let c = crate::Client::new("qb-net-test");
    let text = c.get_text("https://api.github.com/repos/thirawat27/QBNex", std::time::Duration::from_secs(30), 1 << 20, None).expect("GitHub answers over this provider");
    assert!(text.contains("\"full_name\""), "{text}");
}
