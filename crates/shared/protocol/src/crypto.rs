use crate::error::{ProtocolError, ProtocolResult};
use aes::Aes128;
use cfb8::{Decryptor, Encryptor};
use cipher::generic_array::GenericArray;
use cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use num_bigint::BigInt;
use rand::rngs::OsRng;
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::fmt;
use x25519_dalek::{PublicKey, StaticSecret};

type HmacSha256 = Hmac<Sha256>;

/// RFC 8410 X.509 SubjectPublicKeyInfo DER header for an X25519 public key.
pub const X25519_SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00,
];

/// Exact byte length of an RFC 8410 X.509 SPKI DER-encoded X25519 public key.
pub const X25519_SPKI_DER_LEN: usize = X25519_SPKI_PREFIX.len() + 32;

/// Fixed 24-byte HKDF-SHA256 salt suffix from MC `26.4.1` `SessionKeyExchange.SALT`.
pub const SESSION_SALT_SUFFIX: [u8; 24] = [
    44, 87, 211, 17, 217, 218, 242, 135, 115, 56, 47, 137, 44, 10, 72, 252, 94, 74, 195, 85, 83,
    60, 154, 144,
];

/// Separator byte (`'+'`) used by MC `26.4.1` `SessionKeys` HMAC digests.
pub const DIGEST_SEPARATOR: u8 = 0x2B;

const BASE32_HEX_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";

/// AES-128-CFB8 stream cipher pair matching Minecraft's TCP transport encryption.
pub struct MinecraftCipher {
    encryptor: Encryptor<Aes128>,
    decryptor: Decryptor<Aes128>,
}

impl MinecraftCipher {
    /// Initializes both directions with the same 16-byte key and IV (legacy RSA login layout).
    pub fn new(shared_secret: &[u8; 16]) -> Self {
        Self::new_with_keys_and_ivs(shared_secret, shared_secret, shared_secret, shared_secret)
    }

    /// Initializes independent encrypt and decrypt AES-128-CFB8 keys and IVs (MC `26.4.1`).
    pub fn new_with_keys_and_ivs(
        enc_key: &[u8; 16],
        enc_iv: &[u8; 16],
        dec_key: &[u8; 16],
        dec_iv: &[u8; 16],
    ) -> Self {
        Self {
            encryptor: Encryptor::<Aes128>::new_from_slices(enc_key, enc_iv)
                .expect("16-byte AES-128 key/IV is always valid"),
            decryptor: Decryptor::<Aes128>::new_from_slices(dec_key, dec_iv)
                .expect("16-byte AES-128 key/IV is always valid"),
        }
    }

    pub fn encrypt_in_place(&mut self, data: &mut [u8]) {
        for byte in data {
            self.encryptor
                .encrypt_block_mut(GenericArray::from_mut_slice(std::slice::from_mut(byte)));
        }
    }

    pub fn decrypt_in_place(&mut self, data: &mut [u8]) {
        for byte in data {
            self.decryptor
                .decrypt_block_mut(GenericArray::from_mut_slice(std::slice::from_mut(byte)));
        }
    }
}

/// Encodes a raw 32-byte X25519 public key into RFC 8410 X.509 SPKI DER (44 bytes).
pub fn encode_x25519_spki_der(raw_public_key: &[u8; 32]) -> [u8; X25519_SPKI_DER_LEN] {
    let mut out = [0u8; X25519_SPKI_DER_LEN];
    out[..X25519_SPKI_PREFIX.len()].copy_from_slice(&X25519_SPKI_PREFIX);
    out[X25519_SPKI_PREFIX.len()..].copy_from_slice(raw_public_key);
    out
}

/// Strictly decodes an RFC 8410 X.509 SPKI DER-encoded X25519 public key into its 32 raw bytes.
pub fn decode_x25519_spki_der(der: &[u8]) -> ProtocolResult<[u8; 32]> {
    if der.len() != X25519_SPKI_DER_LEN {
        return Err(ProtocolError::Auth(format!(
            "invalid X25519 SPKI DER length {} (expected {X25519_SPKI_DER_LEN})",
            der.len()
        )));
    }
    if der[..X25519_SPKI_PREFIX.len()] != X25519_SPKI_PREFIX {
        return Err(ProtocolError::Auth(
            "invalid X25519 SPKI DER header prefix".to_owned(),
        ));
    }
    let mut raw = [0u8; 32];
    raw.copy_from_slice(&der[X25519_SPKI_PREFIX.len()..]);
    Ok(raw)
}

/// Ephemeral X25519 key pair used during the MC `26.4.1` login key exchange.
pub struct SessionKeyPair {
    secret: StaticSecret,
    public: PublicKey,
    spki_der: [u8; X25519_SPKI_DER_LEN],
}

impl SessionKeyPair {
    /// Generates a fresh random X25519 key pair from OS entropy.
    pub fn generate() -> Self {
        let secret = StaticSecret::random_from_rng(OsRng);
        Self::from_static_secret(secret)
    }

    /// Constructs a key pair from a 32-byte X25519 secret scalar (for deterministic tests).
    pub fn from_secret_bytes(bytes: [u8; 32]) -> Self {
        Self::from_static_secret(StaticSecret::from(bytes))
    }

    fn from_static_secret(secret: StaticSecret) -> Self {
        let public = PublicKey::from(&secret);
        let spki_der = encode_x25519_spki_der(public.as_bytes());
        Self {
            secret,
            public,
            spki_der,
        }
    }

    pub fn public_key_raw(&self) -> &[u8; 32] {
        self.public.as_bytes()
    }

    pub fn public_key_der(&self) -> &[u8; X25519_SPKI_DER_LEN] {
        &self.spki_der
    }

    /// Computes the 32-byte X25519 shared secret with a peer's RFC 8410 SPKI DER public key.
    pub fn diffie_hellman(&self, peer_spki_der: &[u8]) -> ProtocolResult<[u8; 32]> {
        let peer_raw = decode_x25519_spki_der(peer_spki_der)?;
        let peer_public = PublicKey::from(peer_raw);
        let shared = self.secret.diffie_hellman(&peer_public).to_bytes();
        if ct_eq_32(&shared, &[0u8; 32]) {
            return Err(ProtocolError::Auth(
                "rejected low-order X25519 peer public key (zero shared secret)".to_owned(),
            ));
        }
        Ok(shared)
    }

    /// Derives MC `26.4.1` `SessionKeys` for the server side (`A = server_name`, `B = client_name`).
    pub fn derive_server_session_keys(
        &self,
        protocol_version: i32,
        common_salt: i64,
        server_name: &str,
        client_name: &str,
        client_spki_der: &[u8],
    ) -> ProtocolResult<SessionKeys> {
        let shared = self.diffie_hellman(client_spki_der)?;
        SessionKeys::derive(
            &shared,
            protocol_version,
            common_salt,
            server_name,
            client_name,
        )
    }

    /// Derives MC `26.4.1` `SessionKeys` for the client side (`A = server_name`, `B = client_name`).
    pub fn derive_client_session_keys(
        &self,
        protocol_version: i32,
        common_salt: i64,
        server_name: &str,
        server_spki_der: &[u8],
        client_name: &str,
    ) -> ProtocolResult<SessionKeys> {
        let shared = self.diffie_hellman(server_spki_der)?;
        SessionKeys::derive(
            &shared,
            protocol_version,
            common_salt,
            server_name,
            client_name,
        )
    }
}

/// Session key material derived via HKDF-SHA256 in MC `26.4.1`.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionKeys {
    pub stream_a_to_b: [u8; 16],
    pub stream_b_to_a: [u8; 16],
    pub auth_signature: [u8; 32],
    pub integrity_signature: [u8; 32],
}

impl fmt::Debug for SessionKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionKeys")
            .field("stream_a_to_b", &"[redacted]")
            .field("stream_b_to_a", &"[redacted]")
            .field("auth_signature", &"[redacted]")
            .field("integrity_signature", &"[redacted]")
            .finish()
    }
}

impl SessionKeys {
    /// Derives all four MC `26.4.1` keys from the X25519 shared secret using HKDF-SHA256.
    pub fn derive(
        shared_secret: &[u8; 32],
        protocol_version: i32,
        common_salt: i64,
        a_name: &str,
        b_name: &str,
    ) -> ProtocolResult<Self> {
        if ct_eq_32(shared_secret, &[0u8; 32]) {
            return Err(ProtocolError::Auth(
                "refusing to derive session keys from zero shared secret".to_owned(),
            ));
        }

        let mut salt = [0u8; 8 + SESSION_SALT_SUFFIX.len()];
        salt[..8].copy_from_slice(&common_salt.to_be_bytes());
        salt[8..].copy_from_slice(&SESSION_SALT_SUFFIX);

        let hk = Hkdf::<Sha256>::new(Some(&salt), shared_secret);
        let conn = format!("a={a_name};b={b_name};protocol={protocol_version}");
        let auth = format!("a={a_name};b={b_name}");

        let mut stream_a_to_b = [0u8; 16];
        let mut stream_b_to_a = [0u8; 16];
        let mut auth_signature = [0u8; 32];
        let mut integrity_signature = [0u8; 32];

        let err = |_| ProtocolError::Auth("HKDF-SHA256 expansion failed".to_owned());
        hk.expand(format!("a_to_b;{conn}").as_bytes(), &mut stream_a_to_b)
            .map_err(err)?;
        hk.expand(format!("b_to_a;{conn}").as_bytes(), &mut stream_b_to_a)
            .map_err(err)?;
        hk.expand(
            format!("authenticate;{auth}").as_bytes(),
            &mut auth_signature,
        )
        .map_err(err)?;
        hk.expand(
            format!("verify;{auth}").as_bytes(),
            &mut integrity_signature,
        )
        .map_err(err)?;

        Ok(Self {
            stream_a_to_b,
            stream_b_to_a,
            auth_signature,
            integrity_signature,
        })
    }

    /// Computes MC `26.4.1` `SessionKeys.computeIntegrityDigest()` (HMAC-SHA256 with `integrity_signature`).
    #[allow(clippy::too_many_arguments)]
    pub fn compute_integrity_digest(
        &self,
        protocol_version: i32,
        salt: i64,
        auth_requested: bool,
        a_name: &str,
        a_spki: &[u8],
        b_name: &str,
        b_spki: &[u8],
    ) -> [u8; 32] {
        let mut mac =
            HmacSha256::new_from_slice(&self.integrity_signature).expect("32-byte HMAC key");
        mac.update(&protocol_version.to_be_bytes());
        mac.update(&[DIGEST_SEPARATOR]);
        mac.update(&salt.to_be_bytes());
        mac.update(&[DIGEST_SEPARATOR]);
        mac.update(&[if auth_requested { 0x01 } else { 0x02 }]);
        mac.update(&[DIGEST_SEPARATOR]);
        mac.update(a_name.as_bytes());
        mac.update(&[DIGEST_SEPARATOR]);
        mac.update(a_spki);
        mac.update(&[DIGEST_SEPARATOR]);
        mac.update(b_name.as_bytes());
        mac.update(&[DIGEST_SEPARATOR]);
        mac.update(b_spki);
        mac.finalize().into_bytes().into()
    }

    /// Computes MC `26.4.1` `SessionKeys.computeKeysAuthenticationDigest()` (40-char uppercase Base32Hex).
    pub fn compute_auth_digest_base32hex(&self, a_spki: &[u8], b_spki: &[u8]) -> String {
        let mut mac = HmacSha256::new_from_slice(&self.auth_signature).expect("32-byte HMAC key");
        mac.update(a_spki);
        mac.update(&[DIGEST_SEPARATOR]);
        mac.update(b_spki);
        let digest: [u8; 32] = mac.finalize().into_bytes().into();
        encode_base32_hex_25(&digest[..25])
    }

    /// Builds the server-side transport cipher (`enc = A->B + s2c_iv`, `dec = B->A + c2s_iv`).
    pub fn cipher_for_server(&self, integrity_digest: &[u8; 32]) -> MinecraftCipher {
        let (s2c_iv, c2s_iv) = java_random_ivs(integrity_digest);
        MinecraftCipher::new_with_keys_and_ivs(
            &self.stream_a_to_b,
            &s2c_iv,
            &self.stream_b_to_a,
            &c2s_iv,
        )
    }

    /// Builds the client-side transport cipher (`enc = B->A + c2s_iv`, `dec = A->B + s2c_iv`).
    pub fn cipher_for_client(&self, integrity_digest: &[u8; 32]) -> MinecraftCipher {
        let (s2c_iv, c2s_iv) = java_random_ivs(integrity_digest);
        MinecraftCipher::new_with_keys_and_ivs(
            &self.stream_b_to_a,
            &c2s_iv,
            &self.stream_a_to_b,
            &s2c_iv,
        )
    }
}

/// Encodes exactly 25 bytes (200 bits) as 40 uppercase RFC 4648 Base32Hex characters without padding.
fn encode_base32_hex_25(bytes: &[u8]) -> String {
    debug_assert_eq!(bytes.len(), 25);
    let mut out = String::with_capacity(40);
    for chunk in bytes.as_chunks::<5>().0 {
        let mut acc = 0u64;
        for &b in chunk {
            acc = (acc << 8) | u64::from(b);
        }
        for shift in (0..8).rev() {
            let idx = ((acc >> (shift * 5)) & 0x1F) as usize;
            out.push(BASE32_HEX_ALPHABET[idx] as char);
        }
    }
    out
}

/// Computes `java.util.Arrays.hashCode(byte[])` using signed 32-bit wrapping arithmetic.
pub fn java_arrays_hash_code(bytes: &[u8]) -> i32 {
    let mut result: i32 = 1;
    for &b in bytes {
        result = result.wrapping_mul(31).wrapping_add(i32::from(b as i8));
    }
    result
}

/// Derives MC `26.4.1` `(server_to_client_iv, client_to_server_iv)` via `java.util.Random`.
///
/// Mirrors `new Random((long) Arrays.hashCode(integrityDigest))` calling `nextBytes(new byte[16])` twice.
pub fn java_random_ivs(integrity_digest: &[u8; 32]) -> ([u8; 16], [u8; 16]) {
    const MULTIPLIER: u64 = 0x5DEECE66D;
    const ADDEND: u64 = 0xB;
    const MASK: u64 = (1u64 << 48) - 1;

    let seed_arg = i64::from(java_arrays_hash_code(integrity_digest)) as u64;
    let mut seed = (seed_arg ^ MULTIPLIER) & MASK;

    let mut next_int = || -> i32 {
        seed = (seed.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND)) & MASK;
        (seed >> 16) as i32
    };

    let mut next_bytes_16 = || -> [u8; 16] {
        let mut out = [0u8; 16];
        for chunk in out.as_chunks_mut::<4>().0 {
            let rnd = next_int() as u32;
            *chunk = rnd.to_le_bytes();
        }
        out
    };

    let s2c_iv = next_bytes_16();
    let c2s_iv = next_bytes_16();
    (s2c_iv, c2s_iv)
}

/// Constant-time equality check for 32-byte MAC/signature digests.
pub fn ct_eq_32(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= core::hint::black_box(a[i] ^ b[i]);
    }
    core::hint::black_box(diff) == 0
}

/// Computes Mojang's legacy signed two's-complement SHA-1 hex digest (pre-`26.4.1`).
pub fn mojang_server_hash(server_id: &str, shared_secret: &[u8], public_key_der: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(server_id.as_bytes());
    hasher.update(shared_secret);
    hasher.update(public_key_der);
    let digest = hasher.finalize();
    let bigint = BigInt::from_signed_bytes_be(&digest);
    format!("{bigint:x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mojang_sha1_signed_hex_matches_wiki_vectors() {
        assert_eq!(
            mojang_server_hash("Notch", b"", b""),
            "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48"
        );
        assert_eq!(
            mojang_server_hash("jeb_", b"", b""),
            "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1"
        );
        assert_eq!(
            mojang_server_hash("simon", b"", b""),
            "88e16a1019277b15d58faf0541e11910eb756f6"
        );
    }

    #[test]
    fn aes_128_cfb8_stream_roundtrip() {
        let key = [0x42u8; 16];
        let mut alice = MinecraftCipher::new(&key);
        let mut bob = MinecraftCipher::new(&key);

        let plaintext = b"Solara-Rust encrypted chunk stream test payload!";
        let mut wire = plaintext.to_vec();
        alice.encrypt_in_place(&mut wire[..7]);
        alice.encrypt_in_place(&mut wire[7..19]);
        alice.encrypt_in_place(&mut wire[19..]);
        assert_ne!(&wire[..], &plaintext[..]);

        bob.decrypt_in_place(&mut wire[..3]);
        bob.decrypt_in_place(&mut wire[3..]);
        assert_eq!(&wire[..], &plaintext[..]);
    }

    #[test]
    fn x25519_spki_der_roundtrip_and_strict_validation() {
        let kp = SessionKeyPair::generate();
        let der = kp.public_key_der();
        assert_eq!(der.len(), 44);
        assert_eq!(&der[..12], &X25519_SPKI_PREFIX);
        assert_eq!(
            decode_x25519_spki_der(der).expect("valid spki"),
            *kp.public_key_raw()
        );

        assert!(decode_x25519_spki_der(&der[..43]).is_err());
        let mut bad_prefix = *der;
        bad_prefix[11] = 0x01;
        assert!(decode_x25519_spki_der(&bad_prefix).is_err());
        let mut extra = der.to_vec();
        extra.push(0x00);
        assert!(decode_x25519_spki_der(&extra).is_err());

        // RFC 7748 all-zero low-order point rejected during DH
        let zero_spki = encode_x25519_spki_der(&[0u8; 32]);
        assert!(kp.diffie_hellman(&zero_spki).is_err());
    }

    #[test]
    fn server_and_client_session_keys_and_ciphers_match() {
        let server = SessionKeyPair::generate();
        let client = SessionKeyPair::generate();
        let salt = 0x0123_4567_89AB_CDEF_i64;
        let proto = crate::PROTOCOL_VERSION;

        let s_keys = server
            .derive_server_session_keys(proto, salt, "server", "Steve", client.public_key_der())
            .expect("server keys");
        let c_keys = client
            .derive_client_session_keys(proto, salt, "server", server.public_key_der(), "Steve")
            .expect("client keys");
        assert_eq!(s_keys, c_keys);

        let s_digest = s_keys.compute_integrity_digest(
            proto,
            salt,
            true,
            "server",
            server.public_key_der(),
            "Steve",
            client.public_key_der(),
        );
        let c_digest = c_keys.compute_integrity_digest(
            proto,
            salt,
            true,
            "server",
            server.public_key_der(),
            "Steve",
            client.public_key_der(),
        );
        assert!(ct_eq_32(&s_digest, &c_digest));
        let mut tampered = c_digest;
        tampered[31] ^= 1;
        assert!(!ct_eq_32(&s_digest, &tampered));

        let s_auth =
            s_keys.compute_auth_digest_base32hex(server.public_key_der(), client.public_key_der());
        let c_auth =
            c_keys.compute_auth_digest_base32hex(server.public_key_der(), client.public_key_der());
        assert_eq!(s_auth, c_auth);
        assert_eq!(s_auth.len(), 40);
        assert!(
            s_auth
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'A'..=b'V').contains(&b))
        );

        let mut s_cipher = s_keys.cipher_for_server(&s_digest);
        let mut c_cipher = c_keys.cipher_for_client(&c_digest);

        let mut s2c = b"server-to-client-26.4.1".to_vec();
        s_cipher.encrypt_in_place(&mut s2c);
        c_cipher.decrypt_in_place(&mut s2c);
        assert_eq!(s2c, b"server-to-client-26.4.1");

        let mut c2s = b"client-to-server-26.4.1".to_vec();
        c_cipher.encrypt_in_place(&mut c2s);
        s_cipher.decrypt_in_place(&mut c2s);
        assert_eq!(c2s, b"client-to-server-26.4.1");
    }

    #[test]
    fn java_25_random_and_arrays_hashcode_vectors() {
        let sample = [0u8, 0xFF, 0x7F, 0x80, 42];
        assert_eq!(java_arrays_hash_code(&sample), 28_717_481);

        // Verify java.util.Random(123456789L) LCG sequence directly matches Java 25 jshell output
        const MULTIPLIER: u64 = 0x5DEECE66D;
        const ADDEND: u64 = 0xB;
        const MASK: u64 = (1u64 << 48) - 1;
        let mut seed = (123_456_789u64 ^ MULTIPLIER) & MASK;
        let mut next_16 = || -> [u8; 16] {
            let mut out = [0u8; 16];
            for chunk in out.as_chunks_mut::<4>().0 {
                seed = (seed.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND)) & MASK;
                *chunk = ((seed >> 16) as i32 as u32).to_le_bytes();
            }
            out
        };
        assert_eq!(
            next_16(),
            [
                0xab, 0x66, 0xfe, 0xa9, 0x01, 0xb5, 0x68, 0xc3, 0xc7, 0xca, 0xfa, 0x74, 0xb0, 0x22,
                0x3f, 0x41
            ]
        );
        assert_eq!(
            next_16(),
            [
                0xa4, 0x3b, 0xf8, 0x63, 0x24, 0xdf, 0x72, 0x37, 0x9a, 0x01, 0xb2, 0xe4, 0x8f, 0xe9,
                0xec, 0x6c
            ]
        );
    }

    #[test]
    fn matches_java_25_mc_26_4_1_session_keys_byte_for_byte() {
        fn unhex<const N: usize>(s: &str) -> [u8; N] {
            assert_eq!(s.len(), N * 2);
            let mut out = [0u8; N];
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).expect("hex byte");
            }
            out
        }

        let server = SessionKeyPair::from_secret_bytes(unhex(
            "1112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f30",
        ));
        let client = SessionKeyPair::from_secret_bytes(unhex(
            "a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebfc0",
        ));

        assert_eq!(
            server.public_key_der(),
            &unhex::<44>(
                "302a300506032b656e0321004d27bcee3135c4944b28d27dd809b07be10c35160d20131caa7e85575498d07c"
            )
        );
        assert_eq!(
            client.public_key_der(),
            &unhex::<44>(
                "302a300506032b656e032100ad438bfae31f6c093d61d4339255ea798092c9fadd07b97827f4b0ae9dee7c1c"
            )
        );

        let shared = server
            .diffie_hellman(client.public_key_der())
            .expect("x25519 dh");
        assert_eq!(
            shared,
            unhex::<32>("96a4415419bf3c5bccf4d43f0cda7f4ea6c1725b549b9cb70736914f27756437")
        );

        let proto = 779;
        let salt = -1_234_567_890_123_456_789_i64;
        let keys = server
            .derive_server_session_keys(
                proto,
                salt,
                "server",
                "SolaraTester",
                client.public_key_der(),
            )
            .expect("derive session keys");
        assert_eq!(
            keys.stream_a_to_b,
            unhex::<16>("e021a820a3bff78cb2528b93c78aa062")
        );
        assert_eq!(
            keys.stream_b_to_a,
            unhex::<16>("36cbce3b64954dae38c17f36af094fe5")
        );
        assert_eq!(
            keys.auth_signature,
            unhex::<32>("7e3e7052b0e7768928efd4ff5ae3ea28bd33c0739eaef89a751046d7f43feda5")
        );
        assert_eq!(
            keys.integrity_signature,
            unhex::<32>("70e2284fce247b591c162373068e2cdd93722b261d3eaedd1d0e0403647ee3e9")
        );

        let integ_digest = keys.compute_integrity_digest(
            proto,
            salt,
            true,
            "server",
            server.public_key_der(),
            "SolaraTester",
            client.public_key_der(),
        );
        assert_eq!(
            integ_digest,
            unhex::<32>("f5d63b702c5c1f354be593fba1821de52e4de369e16bfa3f163017401e543ef2")
        );
        assert_eq!(
            keys.compute_auth_digest_base32hex(server.public_key_der(), client.public_key_der()),
            "EVF52AS5965BLLF33RRCR62KQUR1U7UKRSTTLOV7"
        );

        assert_eq!(java_arrays_hash_code(&integ_digest), -200_268_823);
        let (s2c_iv, c2s_iv) = java_random_ivs(&integ_digest);
        assert_eq!(s2c_iv, unhex::<16>("c4f4057012f7b4b9676b8471896a37fe"));
        assert_eq!(c2s_iv, unhex::<16>("6e727a56c1d41f4a4fe8ecd4f15502f3"));

        let mut s_cipher = keys.cipher_for_server(&integ_digest);
        let mut wire = b"Hello MC 26.4.1!".to_vec();
        s_cipher.encrypt_in_place(&mut wire);
        assert_eq!(wire, unhex::<16>("b16876f1f8d1848cc5ef848b65d5fee8"));

        let mut c_cipher = keys.cipher_for_client(&integ_digest);
        c_cipher.decrypt_in_place(&mut wire);
        assert_eq!(wire, b"Hello MC 26.4.1!");
    }
}
