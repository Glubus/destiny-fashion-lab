//! Encryption at rest of the Bungie tokens: XChaCha20-Poly1305 with a random
//! 192-bit nonce per value. A sealed value is `v1.` followed by the
//! unpadded URL-safe base64 of `nonce || ciphertext || tag`. The prefix
//! names the format, so another one can follow without guessing.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, Generate, KeyInit, Payload},
};

use crate::settings::TokenKey;

const PREFIX: &str = "v1.";
const NONCE_LEN: usize = 24;

/// Seals and opens values with one key. Holds the key schedule, so its
/// `Debug` is left out on purpose.
pub struct Sealer {
    cipher: XChaCha20Poly1305,
}

impl Sealer {
    #[must_use]
    pub fn new(key: &TokenKey) -> Self {
        Self {
            cipher: XChaCha20Poly1305::new(key.as_bytes().into()),
        }
    }

    /// `plaintext` sealed under a fresh nonce. `context` is authenticated
    /// but not stored: opening needs the same one, which ties a value to
    /// the column and the session it was written for.
    ///
    /// # Errors
    /// Only when the value is too large for the cipher.
    pub fn seal(&self, context: &str, plaintext: &str) -> Result<String, chacha20poly1305::Error> {
        let nonce = XNonce::generate();
        let ciphertext = self.cipher.encrypt(
            &nonce,
            Payload {
                msg: plaintext.as_bytes(),
                aad: context.as_bytes(),
            },
        )?;
        let mut sealed = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(&ciphertext);
        Ok(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(sealed)))
    }

    /// The value `sealed` holds, or `None` for anything that was not
    /// produced by [`Sealer::seal`] with this key and `context`: plaintext,
    /// another format, another key, a modified or moved value.
    #[must_use]
    pub fn open(&self, context: &str, sealed: &str) -> Option<String> {
        let raw = URL_SAFE_NO_PAD.decode(sealed.strip_prefix(PREFIX)?).ok()?;
        let (nonce, ciphertext) = raw.split_at_checked(NONCE_LEN)?;
        let plaintext = self
            .cipher
            .decrypt(
                nonce.try_into().ok()?,
                Payload {
                    msg: ciphertext,
                    aad: context.as_bytes(),
                },
            )
            .ok()?;
        String::from_utf8(plaintext).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sealer(byte: u8) -> Sealer {
        Sealer::new(
            &TokenKey::parse(&base64::engine::general_purpose::STANDARD.encode([byte; 32]))
                .expect("key"),
        )
    }

    #[test]
    fn a_value_round_trips_and_is_not_stored_as_is() {
        let sealer = sealer(1);
        let sealed = sealer
            .seal("access|abc", "bungie-access-token")
            .expect("seal");
        assert!(sealed.starts_with("v1."));
        assert!(!sealed.contains("bungie-access-token"));
        assert_eq!(
            sealer.open("access|abc", &sealed).as_deref(),
            Some("bungie-access-token")
        );
    }

    #[test]
    fn the_nonce_is_fresh_for_every_value() {
        let sealer = sealer(1);
        assert_ne!(
            sealer.seal("c", "same").expect("seal"),
            sealer.seal("c", "same").expect("seal")
        );
    }

    #[test]
    fn anything_but_the_original_does_not_open() {
        let sealer = sealer(1);
        let sealed = sealer.seal("access|abc", "token").expect("seal");
        // Wrong context: the value was moved to another column or session.
        assert_eq!(sealer.open("refresh|abc", &sealed), None);
        assert_eq!(sealer.open("access|abd", &sealed), None);
        // Another key.
        assert_eq!(self::sealer(2).open("access|abc", &sealed), None);
        // A flipped bit, a truncation, plaintext, an empty value.
        let mut bytes = sealed.into_bytes();
        let last = bytes.len() - 2;
        bytes[last] = if bytes[last] == b'A' { b'B' } else { b'A' };
        let tampered = String::from_utf8(bytes).expect("ascii");
        assert_eq!(sealer.open("access|abc", &tampered), None);
        assert_eq!(sealer.open("access|abc", "v1.AAAA"), None);
        assert_eq!(sealer.open("access|abc", "plain-access-token"), None);
        assert_eq!(sealer.open("access|abc", ""), None);
    }
}
