use russh::keys::{ssh_key::LineEnding, Algorithm, PrivateKey};
use std::io;
use winreg::{RegKey, HKCU};
use zeroize::Zeroizing;

const REGISTRY: &str = r"Software\SSH Switch";

#[derive(Clone)]
pub struct Credentials {
    pub username: String,
    pub hash: String,
}

impl Credentials {
    pub fn new(username: &str, password: &str) -> Result<Self, String> {
        if username.is_empty()
            || username.len() > 64
            || !username
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err("Use 1-64 letters, numbers, dots, underscores or hyphens.".into());
        }
        // NIST SP 800-63B-4: a single-factor password needs at least 15 characters.
        if password.chars().count() < 15 || password.len() > 1024 {
            return Err("Use a password of at least 15 characters (maximum 1024 bytes).".into());
        }
        Ok(Self {
            username: username.into(),
            hash: password_auth::generate_hash(password),
        })
    }

    pub fn verify(&self, username: &str, password: &str) -> bool {
        if password.len() > 1024 {
            return false;
        }
        // Verify even for unknown usernames, to avoid username-dependent hash timing.
        let matches = password_auth::verify_password(password, &self.hash).is_ok();
        matches && self.username == username
    }
}

fn key() -> io::Result<RegKey> {
    HKCU.create_subkey(REGISTRY).map(|(key, _)| key)
}

pub fn load_credentials() -> io::Result<Option<Credentials>> {
    let key = key()?;
    match key.get_value::<String, _>("Credentials") {
        Ok(value) => value
            .split_once('\n')
            .map(|(username, hash)| {
                Some(Credentials {
                    username: username.into(),
                    hash: hash.into(),
                })
            })
            .ok_or_else(|| io::Error::other("Invalid stored credentials; enter a new password.")),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

pub fn save_credentials(credentials: &Credentials) -> io::Result<()> {
    key()?.set_value(
        "Credentials",
        &format!("{}\n{}", credentials.username, credentials.hash),
    )
}

// The host identity and password verifier are not ordinary files in the SFTP
// namespace. The registry belongs to the current Windows user.
pub fn host_key() -> Result<PrivateKey, String> {
    let key = key().map_err(|err| err.to_string())?;
    match key.get_value::<String, _>("HostKey") {
        Ok(value) => {
            let value = Zeroizing::new(value);
            PrivateKey::from_openssh(value.as_bytes()).map_err(|err| err.to_string())
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            let private = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)
                .map_err(|err| err.to_string())?;
            let encoded = private
                .to_openssh(LineEnding::LF)
                .map_err(|err| err.to_string())?;
            key.set_value("HostKey", &encoded.as_str())
                .map_err(|err| err.to_string())?;
            Ok(private)
        }
        Err(err) => Err(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_are_independent_and_verified() {
        let a = Credentials::new("files", "correct horse battery staple").unwrap();
        let b = Credentials::new("files", "correct horse battery staple").unwrap();
        assert_ne!(a.hash, b.hash);
        assert!(a.verify("files", "correct horse battery staple"));
        assert!(!a.verify("other", "correct horse battery staple"));
        assert!(!a.verify("files", "wrong"));
        assert!(Credentials::new("files", "short").is_err());
        assert!(Credentials::new("bad@name", "correct horse battery staple").is_err());
    }
}
