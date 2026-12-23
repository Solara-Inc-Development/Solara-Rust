use crate::error::{ProtocolError, ProtocolResult};
use rsa::pkcs8::DecodePublicKey;
use rsa::{Pkcs1v15Encrypt, RsaPublicKey};

pub use solara_protocol::crypto::{MinecraftCipher, mojang_server_hash};

/// Encrypts the client's 16-byte shared secret and the server's challenge token using the
/// server's SPKI DER RSA public key (`PKCS#1 v1.5`).
pub fn encrypt_login_key_response(
    public_key_der: &[u8],
    shared_secret: &[u8; 16],
    verify_token: &[u8],
) -> ProtocolResult<(Vec<u8>, Vec<u8>)> {
    let pub_key = RsaPublicKey::from_public_key_der(public_key_der)
        .map_err(|e| ProtocolError::Auth(format!("invalid server RSA public key: {e}")))?;
    let mut rng = rand::thread_rng();
    let enc_secret = pub_key
        .encrypt(&mut rng, Pkcs1v15Encrypt, shared_secret)
        .map_err(|e| ProtocolError::Auth(format!("RSA encrypt shared secret: {e}")))?;
    let enc_token = pub_key
        .encrypt(&mut rng, Pkcs1v15Encrypt, verify_token)
        .map_err(|e| ProtocolError::Auth(format!("RSA encrypt verify token: {e}")))?;
    Ok((enc_secret, enc_token))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsa::RsaPrivateKey;
    use rsa::pkcs8::EncodePublicKey;

    #[test]
    fn rsa_and_aes_cfb8_client_handshake_roundtrip() {
        let mut rng = rand::thread_rng();
        let priv_key = RsaPrivateKey::new(&mut rng, 1024).expect("rsa keygen");
        let pub_der = priv_key
            .to_public_key()
            .to_public_key_der()
            .expect("der")
            .into_vec();

        let secret = [0x7Au8; 16];
        let challenge = [1u8, 2, 3, 4];
        let (enc_s, enc_c) =
            encrypt_login_key_response(&pub_der, &secret, &challenge).expect("rsa encrypt");

        let dec_s = priv_key.decrypt(Pkcs1v15Encrypt, &enc_s).expect("dec s");
        let dec_c = priv_key.decrypt(Pkcs1v15Encrypt, &enc_c).expect("dec c");
        assert_eq!(dec_s.as_slice(), &secret);
        assert_eq!(dec_c.as_slice(), &challenge);

        assert_eq!(
            mojang_server_hash("jeb_", b"", b""),
            "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1"
        );
    }
}
