//! Record encryption: AES-GCM (128 and 256) and ChaCha20-Poly1305, for TLS 1.3 and TLS 1.2.

use aes_gcm::aead::{self, AeadCore, AeadInOut, Buffer, KeyInit, KeySizeUser};
use aes_gcm::aead::array::typenum::Unsigned;
use aes_gcm::aead::consts::U12;
use rustls::crypto::cipher::{
    self, AeadKey, BorrowedPayload, InboundOpaqueMessage, InboundPlainMessage, Iv, KeyBlockShape, MessageDecrypter, MessageEncrypter, NONCE_LEN,
    OutboundOpaqueMessage, OutboundPlainMessage, PrefixedPayload, Tls12AeadAlgorithm, Tls13AeadAlgorithm, UnsupportedOperationError,
};
use rustls::{ConnectionTrafficSecrets, ContentType, ProtocolVersion};

/// The tag every one of these ciphers appends.
const TAG_LEN: usize = 16;
/// TLS 1.2 GCM: the record carries 8 bytes of its nonce in front (RFC 5288).
const GCM_EXPLICIT_NONCE_LEN: usize = 8;
/// TLS 1.2 GCM: the 4 fixed bytes of the nonce that come from the key block.
const GCM_FIXED_IV_LEN: usize = 4;

/// The most plain text a record may hold. For TLS 1.3 rustls checks it itself.
const MAX_PLAIN_LEN: usize = 16384;

/// The plain text of a decrypted TLS 1.2 record, unless it is too long.
fn tls12_plain(m: InboundOpaqueMessage<'_>) -> Result<InboundPlainMessage<'_>, rustls::Error> {
    if m.payload.len() > MAX_PLAIN_LEN { Err(rustls::Error::PeerSentOversizedRecord) } else { Ok(m.into_plain_message()) }
}

struct EncryptBuffer<'a>(&'a mut PrefixedPayload);

impl AsRef<[u8]> for EncryptBuffer<'_> {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref()
    }
}

impl AsMut<[u8]> for EncryptBuffer<'_> {
    fn as_mut(&mut self) -> &mut [u8] {
        self.0.as_mut()
    }
}

impl Buffer for EncryptBuffer<'_> {
    fn extend_from_slice(&mut self, other: &[u8]) -> aead::Result<()> {
        self.0.extend_from_slice(other);
        Ok(())
    }

    fn truncate(&mut self, len: usize) {
        self.0.truncate(len)
    }
}

struct DecryptBuffer<'a, 'p>(&'a mut BorrowedPayload<'p>);

impl AsRef<[u8]> for DecryptBuffer<'_, '_> {
    fn as_ref(&self) -> &[u8] {
        self.0
    }
}

impl AsMut<[u8]> for DecryptBuffer<'_, '_> {
    fn as_mut(&mut self) -> &mut [u8] {
        self.0
    }
}

impl Buffer for DecryptBuffer<'_, '_> {
    fn extend_from_slice(&mut self, _: &[u8]) -> aead::Result<()> {
        // decrypting in place only shortens the buffer
        Err(aead::Error)
    }

    fn truncate(&mut self, len: usize) {
        self.0.truncate(len)
    }
}

/// A key from the key schedule. Its length is the suite's own (`key_len`,
/// `key_block_shape`), so a cipher that refuses it is a bug in rustls, not bad input.
fn new_cipher<A: KeyInit>(key: &AeadKey) -> A {
    A::new_from_slice(key.as_ref()).expect("the key schedule gives a key of the cipher's length")
}

/// The secrets a suite hands out for kernel TLS; each cipher names its own.
trait TrafficSecrets {
    fn secrets(key: AeadKey, iv: Iv) -> ConnectionTrafficSecrets;
}

impl TrafficSecrets for aes_gcm::Aes128Gcm {
    fn secrets(key: AeadKey, iv: Iv) -> ConnectionTrafficSecrets {
        ConnectionTrafficSecrets::Aes128Gcm { key, iv }
    }
}

impl TrafficSecrets for aes_gcm::Aes256Gcm {
    fn secrets(key: AeadKey, iv: Iv) -> ConnectionTrafficSecrets {
        ConnectionTrafficSecrets::Aes256Gcm { key, iv }
    }
}

impl TrafficSecrets for chacha20poly1305::ChaCha20Poly1305 {
    fn secrets(key: AeadKey, iv: Iv) -> ConnectionTrafficSecrets {
        ConnectionTrafficSecrets::Chacha20Poly1305 { key, iv }
    }
}

// ----- TLS 1.3: the same record format for every cipher -----

struct Tls13Cipher<A>(A, Iv);

impl<A: AeadInOut + AeadCore<NonceSize = U12> + Send + Sync> MessageEncrypter for Tls13Cipher<A> {
    fn encrypt(&mut self, m: OutboundPlainMessage<'_>, seq: u64) -> Result<OutboundOpaqueMessage, rustls::Error> {
        let total_len = self.encrypted_payload_len(m.payload.len());
        let mut payload = PrefixedPayload::with_capacity(total_len);
        payload.extend_from_chunks(&m.payload);
        payload.extend_from_slice(&m.typ.to_array());
        let nonce = cipher::Nonce::new(&self.1, seq).0;
        let aad = cipher::make_tls13_aad(total_len);
        self.0
            .encrypt_in_place(&nonce.into(), &aad, &mut EncryptBuffer(&mut payload))
            .map_err(|_| rustls::Error::EncryptError)
            .map(|()| OutboundOpaqueMessage::new(ContentType::ApplicationData, ProtocolVersion::TLSv1_2, payload))
    }

    fn encrypted_payload_len(&self, payload_len: usize) -> usize {
        payload_len + 1 + TAG_LEN
    }
}

impl<A: AeadInOut + AeadCore<NonceSize = U12> + Send + Sync> MessageDecrypter for Tls13Cipher<A> {
    fn decrypt<'a>(&mut self, mut m: InboundOpaqueMessage<'a>, seq: u64) -> Result<InboundPlainMessage<'a>, rustls::Error> {
        let payload = &mut m.payload;
        if payload.len() < TAG_LEN {
            return Err(rustls::Error::DecryptError);
        }
        let nonce = cipher::Nonce::new(&self.1, seq).0;
        let aad = cipher::make_tls13_aad(payload.len());
        self.0.decrypt_in_place(&nonce.into(), &aad, &mut DecryptBuffer(payload)).map_err(|_| rustls::Error::DecryptError)?;
        m.into_tls13_unpadded_message()
    }
}

/// A TLS 1.3 AEAD of type `A`.
pub struct Tls13Aead<A>(std::marker::PhantomData<fn() -> A>);

pub const TLS13_AES128_GCM: Tls13Aead<aes_gcm::Aes128Gcm> = Tls13Aead(std::marker::PhantomData);
pub const TLS13_AES256_GCM: Tls13Aead<aes_gcm::Aes256Gcm> = Tls13Aead(std::marker::PhantomData);

impl<A> Tls13AeadAlgorithm for Tls13Aead<A>
where
    A: KeyInit + KeySizeUser + AeadInOut + AeadCore<NonceSize = U12> + TrafficSecrets + Send + Sync + 'static,
{
    fn encrypter(&self, key: AeadKey, iv: Iv) -> Box<dyn MessageEncrypter> {
        Box::new(Tls13Cipher(new_cipher::<A>(&key), iv))
    }

    fn decrypter(&self, key: AeadKey, iv: Iv) -> Box<dyn MessageDecrypter> {
        Box::new(Tls13Cipher(new_cipher::<A>(&key), iv))
    }

    fn key_len(&self) -> usize {
        A::key_size()
    }

    fn extract_keys(&self, key: AeadKey, iv: Iv) -> Result<ConnectionTrafficSecrets, UnsupportedOperationError> {
        Ok(A::secrets(key, iv))
    }
}

// ----- ChaCha20-Poly1305: one type for both versions -----

pub struct ChaCha20Poly1305;

impl Tls13AeadAlgorithm for ChaCha20Poly1305 {
    fn encrypter(&self, key: AeadKey, iv: Iv) -> Box<dyn MessageEncrypter> {
        Box::new(Tls13Cipher(new_cipher::<chacha20poly1305::ChaCha20Poly1305>(&key), iv))
    }

    fn decrypter(&self, key: AeadKey, iv: Iv) -> Box<dyn MessageDecrypter> {
        Box::new(Tls13Cipher(new_cipher::<chacha20poly1305::ChaCha20Poly1305>(&key), iv))
    }

    fn key_len(&self) -> usize {
        chacha20poly1305::ChaCha20Poly1305::key_size()
    }

    fn extract_keys(&self, key: AeadKey, iv: Iv) -> Result<ConnectionTrafficSecrets, UnsupportedOperationError> {
        Ok(ConnectionTrafficSecrets::Chacha20Poly1305 { key, iv })
    }
}

impl Tls12AeadAlgorithm for ChaCha20Poly1305 {
    fn encrypter(&self, key: AeadKey, iv: &[u8], _: &[u8]) -> Box<dyn MessageEncrypter> {
        Box::new(Tls12ChaCha(new_cipher(&key), Iv::copy(iv)))
    }

    fn decrypter(&self, key: AeadKey, iv: &[u8]) -> Box<dyn MessageDecrypter> {
        Box::new(Tls12ChaCha(new_cipher(&key), Iv::copy(iv)))
    }

    fn key_block_shape(&self) -> KeyBlockShape {
        // RFC 7905: the whole 12-byte nonce comes from the key block, none is sent
        KeyBlockShape { enc_key_len: 32, fixed_iv_len: NONCE_LEN, explicit_nonce_len: 0 }
    }

    fn extract_keys(&self, key: AeadKey, iv: &[u8], _explicit: &[u8]) -> Result<ConnectionTrafficSecrets, UnsupportedOperationError> {
        let iv: [u8; NONCE_LEN] = iv.try_into().map_err(|_| UnsupportedOperationError)?;
        Ok(ConnectionTrafficSecrets::Chacha20Poly1305 { key, iv: Iv::new(iv) })
    }
}

struct Tls12ChaCha(chacha20poly1305::ChaCha20Poly1305, Iv);

impl MessageEncrypter for Tls12ChaCha {
    fn encrypt(&mut self, m: OutboundPlainMessage<'_>, seq: u64) -> Result<OutboundOpaqueMessage, rustls::Error> {
        let total_len = self.encrypted_payload_len(m.payload.len());
        let mut payload = PrefixedPayload::with_capacity(total_len);
        payload.extend_from_chunks(&m.payload);
        let nonce = cipher::Nonce::new(&self.1, seq).0;
        let aad = cipher::make_tls12_aad(seq, m.typ, m.version, m.payload.len());
        self.0
            .encrypt_in_place(&nonce.into(), &aad, &mut EncryptBuffer(&mut payload))
            .map_err(|_| rustls::Error::EncryptError)
            .map(|()| OutboundOpaqueMessage::new(m.typ, m.version, payload))
    }

    fn encrypted_payload_len(&self, payload_len: usize) -> usize {
        payload_len + TAG_LEN
    }
}

impl MessageDecrypter for Tls12ChaCha {
    fn decrypt<'a>(&mut self, mut m: InboundOpaqueMessage<'a>, seq: u64) -> Result<InboundPlainMessage<'a>, rustls::Error> {
        // a record shorter than its tag is refused, not subtracted below zero
        let Some(plain_len) = m.payload.len().checked_sub(TAG_LEN) else { return Err(rustls::Error::DecryptError) };
        let nonce = cipher::Nonce::new(&self.1, seq).0;
        let aad = cipher::make_tls12_aad(seq, m.typ, m.version, plain_len);
        self.0.decrypt_in_place(&nonce.into(), &aad, &mut DecryptBuffer(&mut m.payload)).map_err(|_| rustls::Error::DecryptError)?;
        tls12_plain(m)
    }
}

// ----- TLS 1.2 AES-GCM (RFC 5288): 4 fixed bytes, 8 sent with each record -----

/// A TLS 1.2 AES-GCM of type `A`.
pub struct Tls12Gcm<A>(std::marker::PhantomData<fn() -> A>);

pub const TLS12_AES128_GCM: Tls12Gcm<aes_gcm::Aes128Gcm> = Tls12Gcm(std::marker::PhantomData);
pub const TLS12_AES256_GCM: Tls12Gcm<aes_gcm::Aes256Gcm> = Tls12Gcm(std::marker::PhantomData);

impl<A> Tls12AeadAlgorithm for Tls12Gcm<A>
where
    A: KeyInit + KeySizeUser + AeadInOut + AeadCore<NonceSize = U12> + TrafficSecrets + Send + Sync + 'static,
{
    fn encrypter(&self, key: AeadKey, write_iv: &[u8], explicit: &[u8]) -> Box<dyn MessageEncrypter> {
        let mut iv = [0u8; NONCE_LEN];
        iv[..GCM_FIXED_IV_LEN].copy_from_slice(write_iv);
        iv[GCM_FIXED_IV_LEN..].copy_from_slice(explicit);
        Box::new(Tls12GcmEncrypter(new_cipher::<A>(&key), Iv::new(iv)))
    }

    fn decrypter(&self, key: AeadKey, iv: &[u8]) -> Box<dyn MessageDecrypter> {
        let mut fixed = [0u8; GCM_FIXED_IV_LEN];
        fixed.copy_from_slice(iv);
        Box::new(Tls12GcmDecrypter(new_cipher::<A>(&key), fixed))
    }

    fn key_block_shape(&self) -> KeyBlockShape {
        KeyBlockShape { enc_key_len: A::key_size(), fixed_iv_len: GCM_FIXED_IV_LEN, explicit_nonce_len: GCM_EXPLICIT_NONCE_LEN }
    }

    fn extract_keys(&self, key: AeadKey, iv: &[u8], explicit: &[u8]) -> Result<ConnectionTrafficSecrets, UnsupportedOperationError> {
        if iv.len() != GCM_FIXED_IV_LEN || explicit.len() != GCM_EXPLICIT_NONCE_LEN {
            return Err(UnsupportedOperationError);
        }
        let mut full = [0u8; NONCE_LEN];
        full[..GCM_FIXED_IV_LEN].copy_from_slice(iv);
        full[GCM_FIXED_IV_LEN..].copy_from_slice(explicit);
        Ok(A::secrets(key, Iv::new(full)))
    }
}

struct Tls12GcmEncrypter<A>(A, Iv);

impl<A: AeadInOut + AeadCore<NonceSize = U12> + Send + Sync> MessageEncrypter for Tls12GcmEncrypter<A> {
    fn encrypt(&mut self, m: OutboundPlainMessage<'_>, seq: u64) -> Result<OutboundOpaqueMessage, rustls::Error> {
        let total_len = self.encrypted_payload_len(m.payload.len());
        let mut payload = PrefixedPayload::with_capacity(total_len);
        let nonce = cipher::Nonce::new(&self.1, seq).0;
        let aad = cipher::make_tls12_aad(seq, m.typ, m.version, m.payload.len());
        payload.extend_from_slice(&nonce[GCM_FIXED_IV_LEN..]);
        payload.extend_from_chunks(&m.payload);
        let tag = self
            .0
            .encrypt_inout_detached(&nonce.into(), &aad, (&mut payload.as_mut()[GCM_EXPLICIT_NONCE_LEN..]).into())
            .map_err(|_| rustls::Error::EncryptError)?;
        payload.extend_from_slice(tag.as_ref());
        Ok(OutboundOpaqueMessage::new(m.typ, m.version, payload))
    }

    fn encrypted_payload_len(&self, payload_len: usize) -> usize {
        payload_len + GCM_EXPLICIT_NONCE_LEN + <A as AeadCore>::TagSize::USIZE
    }
}

struct Tls12GcmDecrypter<A>(A, [u8; GCM_FIXED_IV_LEN]);

impl<A: AeadInOut + AeadCore<NonceSize = U12> + Send + Sync> MessageDecrypter for Tls12GcmDecrypter<A> {
    fn decrypt<'a>(&mut self, mut m: InboundOpaqueMessage<'a>, seq: u64) -> Result<InboundPlainMessage<'a>, rustls::Error> {
        let tag_len = <A as AeadCore>::TagSize::USIZE;
        let Some(plain_len) = m.payload.len().checked_sub(GCM_EXPLICIT_NONCE_LEN + tag_len) else { return Err(rustls::Error::DecryptError) };
        let mut nonce = [0u8; NONCE_LEN];
        nonce[..GCM_FIXED_IV_LEN].copy_from_slice(&self.1);
        nonce[GCM_FIXED_IV_LEN..].copy_from_slice(&m.payload[..GCM_EXPLICIT_NONCE_LEN]);
        let aad = cipher::make_tls12_aad(seq, m.typ, m.version, plain_len);
        let payload = &mut m.payload;
        {
            let body = &mut payload[GCM_EXPLICIT_NONCE_LEN..];
            let (msg, tag) = body.split_at_mut(plain_len);
            let tag = aead::Tag::<A>::try_from(&*tag).map_err(|_| rustls::Error::DecryptError)?;
            self.0.decrypt_inout_detached(&nonce.into(), &aad, msg.into(), &tag).map_err(|_| rustls::Error::DecryptError)?;
        }
        // the plain text sits after the explicit nonce: move it to the front, drop the rest
        payload.rotate_left(GCM_EXPLICIT_NONCE_LEN);
        payload.truncate(plain_len);
        tls12_plain(m)
    }
}
