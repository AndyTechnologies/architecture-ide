//! The per-instance bearer credential.
//!
//! One token per prepared server: 32 bytes from the operating system CSPRNG,
//! lower-case hexadecimal (64 characters, URL-safe by construction), compared in
//! constant time, held only in process memory and invalidated when the server stops.
//! `LOCAL-SERVER-SECURITY.md` §3 records what it is for and, just as importantly,
//! what it is not:
//!
//! * It stops *other local clients* and *other pages* from driving the server
//!   casually (`T1`, `T4`, `T5`).
//! * It is **not** authentication of a user, because there are no accounts, and it
//!   cannot defend against a compromised renderer that can read the value the host
//!   injects (`§3.1`).
//! * It never appears in a log, an error message or a URL. [`ServerToken`]'s `Debug`
//!   is redacted and there is deliberately no `Display`; the only way to read the
//!   credential is [`ServerToken::credential`], which the host calls once to inject
//!   it into its own WebView.
//!
//! Hex rather than base64 is deliberate: it needs no dependency (the domain already
//! hand-writes the same table), it is URL-safe without padding, and it keeps the
//! value at a fixed 64 characters, which is what the constant-time comparison
//! requires.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Entropy of the credential, in bytes. 256 bits, so guessing is not a threat model.
const TOKEN_BYTES: usize = 32;

/// Length of the hexadecimal credential.
const TOKEN_HEX_LENGTH: usize = TOKEN_BYTES * 2;

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// The operating system CSPRNG did not produce bytes.
///
/// The dependency's error type is deliberately not exposed: the token's contract is
/// "unpredictable bytes or a refusal", not which OS call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenError;

impl fmt::Display for TokenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the operating system CSPRNG did not produce a bearer token")
    }
}

impl std::error::Error for TokenError {}

/// The bearer credential of one prepared server instance.
///
/// Cloning shares the same credential and the same validity flag, so invalidating the
/// token the server holds invalidates every clone an endpoint handed out.
#[derive(Clone)]
pub struct ServerToken {
    inner: Arc<TokenState>,
}

struct TokenState {
    credential: String,
    valid: AtomicBool,
}

impl ServerToken {
    /// Generate a fresh credential from the OS CSPRNG.
    pub fn generate() -> Result<Self, TokenError> {
        let mut bytes = [0u8; TOKEN_BYTES];
        getrandom::fill(&mut bytes).map_err(|_| TokenError)?;
        let credential = encode_hex(&bytes);
        // The raw bytes are not needed after the encoding; clearing them keeps the
        // credential only in the form this type actually compares.
        bytes.fill(0);
        debug_assert_eq!(credential.len(), TOKEN_HEX_LENGTH);

        Ok(Self {
            inner: Arc::new(TokenState {
                credential,
                valid: AtomicBool::new(true),
            }),
        })
    }

    /// The credential, for the host to inject into its own WebView, or `None` once
    /// the server has stopped.
    ///
    /// This is not a logging API: the value must not be written to a log, a file, a
    /// URL or the DOM (`LOCAL-SERVER-SECURITY.md` S-14).
    pub fn credential(&self) -> Option<&str> {
        self.is_valid().then_some(self.inner.credential.as_str())
    }

    /// The full `Bearer <credential>` metadata value, or `None` once stopped.
    pub fn bearer(&self) -> Option<String> {
        self.credential()
            .map(|credential| format!("Bearer {credential}"))
    }

    /// Verify an `authorization` metadata value.
    ///
    /// Accepted form: the `Bearer` scheme (case-insensitive) followed by exactly the
    /// credential. Missing, malformed, wrong-scheme and wrong-value inputs all take
    /// the same path and return `false`.
    pub fn verify_bearer(&self, authorization: Option<&str>) -> bool {
        let Some(authorization) = authorization else {
            return false;
        };
        let Some((scheme, credential)) = authorization.split_once(' ') else {
            return false;
        };
        if !scheme.eq_ignore_ascii_case("bearer") {
            return false;
        }
        self.verify_credential(credential)
    }

    /// Verify a bare credential, in constant time.
    pub fn verify_credential(&self, presented: &str) -> bool {
        if !self.is_valid() {
            return false;
        }
        constant_time_eq(self.inner.credential.as_bytes(), presented.as_bytes())
    }

    /// Whether the credential still authenticates anything.
    pub fn is_valid(&self) -> bool {
        self.inner.valid.load(Ordering::Acquire)
    }

    /// Stop accepting the credential. Called when the server stops.
    pub fn invalidate(&self) {
        self.inner.valid.store(false, Ordering::Release);
    }
}

impl fmt::Debug for ServerToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // No length, no prefix, no hash of the value: anything derived from the
        // credential is a leak surface.
        formatter.write_str("ServerToken(<redacted>)")
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(HEX_DIGITS[usize::from(byte >> 4)] as char);
        encoded.push(HEX_DIGITS[usize::from(byte & 0x0f)] as char);
    }
    encoded
}

/// Compare two byte strings without an early exit on the first difference.
///
/// The comparison itself always visits every byte of the shorter-equal length; only
/// the length check can return early, and the credential's length is public. The
/// accumulator is passed through [`std::hint::black_box`] so the optimiser cannot
/// turn the fold into a branchy comparison.
fn constant_time_eq(expected: &[u8], presented: &[u8]) -> bool {
    if expected.len() != presented.len() {
        return false;
    }

    let mut difference = 0u8;
    for (expected, presented) in expected.iter().zip(presented) {
        difference |= expected ^ presented;
    }

    std::hint::black_box(difference) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn credential_of(token: &ServerToken) -> String {
        token
            .credential()
            .expect("a fresh token has a credential")
            .to_string()
    }

    /// The credential is 32 CSPRNG bytes rendered as lower-case hex, and two
    /// instances do not share a value.
    #[test]
    fn a_token_is_64_hex_characters_and_unique_per_instance() {
        let first = ServerToken::generate().expect("the OS CSPRNG answers");
        let second = ServerToken::generate().expect("the OS CSPRNG answers");

        let credential = credential_of(&first);
        assert_eq!(credential.len(), 64);
        assert_eq!(credential.len(), TOKEN_HEX_LENGTH);
        assert!(
            credential
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "the credential is lower-case hex: {credential}"
        );
        assert_ne!(credential, credential_of(&second));
    }

    /// The right credential verifies and nothing else does: wrong value, wrong
    /// length, wrong scheme, missing header and empty header.
    #[test]
    fn only_the_exact_bearer_credential_verifies() {
        let token = ServerToken::generate().expect("the OS CSPRNG answers");
        let credential = credential_of(&token);
        let bearer = format!("Bearer {credential}");

        assert!(token.verify_bearer(Some(&bearer)));
        assert!(
            token.verify_bearer(Some(&format!("bearer {credential}"))),
            "the scheme is case-insensitive"
        );
        assert!(!token.verify_bearer(None));
        assert!(!token.verify_bearer(Some("")));
        assert!(
            !token.verify_bearer(Some(&credential)),
            "the scheme is required"
        );
        assert!(!token.verify_bearer(Some(&format!("Basic {credential}"))));

        let mut mutated = credential.clone().into_bytes();
        let last = mutated.last_mut().expect("a non-empty credential");
        *last = if *last == b'0' { b'1' } else { b'0' };
        let mutated = String::from_utf8(mutated).expect("hex is ASCII");
        assert!(
            !token.verify_bearer(Some(&format!("Bearer {mutated}"))),
            "one differing byte is not the credential"
        );
        assert!(
            !token.verify_bearer(Some(&format!("Bearer {}", &credential[..63]))),
            "a shorter value is not the credential"
        );
        assert!(!token.verify_credential(""));
    }

    /// The credential is never rendered by `Debug`, which is the formatting a log
    /// line or an error message would use.
    #[test]
    fn the_credential_never_appears_in_debug_output() {
        let token = ServerToken::generate().expect("the OS CSPRNG answers");
        let credential = credential_of(&token);

        let rendered = format!("{token:?}");
        assert_eq!(rendered, "ServerToken(<redacted>)");
        assert!(!rendered.contains(&credential));
        assert!(!rendered.contains(&credential[..8]));
    }

    /// Stopping invalidates the credential in every clone, and an invalidated token
    /// has no credential left to hand out.
    #[test]
    fn invalidation_is_shared_and_final() {
        let token = ServerToken::generate().expect("the OS CSPRNG answers");
        let clone = token.clone();
        let bearer = token.bearer().expect("a fresh token has a bearer value");

        assert!(token.is_valid());
        assert!(clone.verify_bearer(Some(&bearer)));

        clone.invalidate();

        assert!(!token.is_valid());
        assert_eq!(token.credential(), None);
        assert_eq!(token.bearer(), None);
        assert!(!token.verify_bearer(Some(&bearer)));
    }
}
