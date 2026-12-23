use crate::secret_store::SecretStore;
use nomibot_core::CoreError;
use security_framework::base::Error;
use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

const ITEM_NOT_FOUND: i32 = -25300;

pub struct KeychainSecretStore {
    service: String,
    known: Mutex<HashMap<String, Option<String>>>,
}

impl KeychainSecretStore {
    pub fn for_data_dir(data_dir: &Path) -> Self {
        Self {
            service: format!("NomiBot ({})", data_dir.display()),
            known: Mutex::default(),
        }
    }

    fn known(&self) -> MutexGuard<'_, HashMap<String, Option<String>>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn read_item(&self, key: &str) -> Option<String> {
        match get_generic_password(&self.service, key) {
            Ok(bytes) => String::from_utf8(bytes).ok(),
            Err(err) if err.code() == ITEM_NOT_FOUND => None,
            Err(err) => {
                tracing::warn!("Could not read {key} from the Keychain: {err}");
                None
            }
        }
    }
}

fn keychain_error(action: &str, err: Error) -> CoreError {
    CoreError::runtime(format!("Could not {action} the key in your Keychain: {err}"), true)
}

impl SecretStore for KeychainSecretStore {
    fn read(&self, key: &str) -> Option<String> {
        self.known()
            .entry(key.to_owned())
            .or_insert_with(|| self.read_item(key))
            .clone()
    }

    fn write(&self, key: &str, value: &str) -> Result<(), CoreError> {
        let mut known = self.known();
        set_generic_password(&self.service, key, value.as_bytes()).map_err(|e| keychain_error("save", e))?;
        known.insert(key.to_owned(), Some(value.to_owned()));
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), CoreError> {
        let mut known = self.known();
        match delete_generic_password(&self.service, key) {
            Err(err) if err.code() != ITEM_NOT_FOUND => Err(keychain_error("delete", err)),
            _ => {
                known.insert(key.to_owned(), None);
                Ok(())
            }
        }
    }
}
