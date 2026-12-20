//! The editor and CLI share a login Keychain item. Read its value only
//! when a cache miss actually requires a Mistral request.
use anyhow::{Context, Result, bail, ensure};
use security_framework::{
    item::{ItemClass, ItemSearchOptions},
    passwords,
};
use std::{env, ffi::OsString};
use zeroize::Zeroizing;

const ACCOUNT: &str = "Mistral API key";
const ITEM_NOT_FOUND: i32 = -25300; // errSecItemNotFound
pub const STORE: Store<'static> = Store("design.emanuellikes.glide.cleanspeech.mistral");
#[derive(Clone, Copy)]
pub struct Store<'a>(pub(crate) &'a str);

fn validate(value: &[u8]) -> Result<()> {
    ensure!(
        !value.is_empty() && value.iter().all(u8::is_ascii_graphic),
        "Enter one Mistral key without spaces or line breaks."
    );
    Ok(())
}

impl Store<'_> {
    pub fn present(&self) -> Result<bool> {
        match ItemSearchOptions::new()
            .class(ItemClass::generic_password())
            .service(self.0)
            .account(ACCOUNT)
            .load_attributes(true)
            .search()
        {
            Ok(items) => Ok(!items.is_empty()),
            Err(e) if e.code() == ITEM_NOT_FOUND => Ok(false),
            Err(e) => Err(e).context("Could not check macOS Keychain"),
        }
    }

    pub fn save(&self, input: &str) -> Result<()> {
        let value = input.trim().as_bytes();
        validate(value)?;
        passwords::set_generic_password(self.0, ACCOUNT, value)
            .context("Could not save the Mistral key in macOS Keychain")
    }

    pub fn remove(&self) -> Result<()> {
        match passwords::delete_generic_password(self.0, ACCOUNT) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
            Err(e) => Err(e).context("Could not remove the saved Mistral key"),
        }
    }

    fn resolve(&self, override_key: Option<OsString>) -> Result<Zeroizing<Vec<u8>>> {
        let bytes = if let Some(value) = override_key {
            use std::os::unix::ffi::OsStringExt;
            let bytes = Zeroizing::new(value.into_vec());
            validate(&bytes).context("Invalid MISTRAL_API_KEY environment variable")?;
            bytes
        } else {
            match passwords::get_generic_password(self.0, ACCOUNT) {
                Ok(value) => Zeroizing::new(value),
                Err(e) if e.code() == ITEM_NOT_FOUND => {
                    bail!("Add a Mistral API key in Settings or set MISTRAL_API_KEY.")
                }
                Err(e) => {
                    return Err(e).context("Could not read the Mistral key from macOS Keychain");
                }
            }
        };
        validate(&bytes)?;
        Ok(bytes)
    }
}

pub fn key() -> Result<Zeroizing<Vec<u8>>> {
    STORE.resolve(env::var_os("MISTRAL_API_KEY"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_never_fall_back_or_echo_invalid_input() {
        let store = Store("unused");
        for value in ["", "dummy value", "dummy\r\nHeader: injected", "dummy☃"] {
            let error = store.resolve(Some(value.into())).err().unwrap();
            assert!(!format!("{error:#}").contains("dummy"));
        }
        assert!(store.resolve(Some("example".into())).unwrap().as_slice() == b"example");
    }

    #[test]
    #[ignore = "uses a disposable macOS Keychain item"]
    fn keychain_round_trip() {
        let service = format!("{}.test.{}", STORE.0, std::process::id());
        let s = Store(&service);
        assert!(!s.present().unwrap());
        assert!(s.resolve(None).is_err());
        s.save("  test-one\n").unwrap();
        assert!(s.present().unwrap());
        assert!(s.resolve(None).unwrap().as_slice() == b"test-one");
        assert!(s.save("bad\nkey").is_err());
        assert!(s.resolve(None).unwrap().as_slice() == b"test-one");
        s.save("test-two").unwrap();
        assert!(s.resolve(Some("override".into())).unwrap().as_slice() == b"override");
        assert!(s.resolve(None).unwrap().as_slice() == b"test-two");
        s.remove().unwrap();
        assert!(!s.present().unwrap());
    }
}
