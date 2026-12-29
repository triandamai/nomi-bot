//! Signs shared crews and checks signatures on imported ones.

use crate::secret_store::SecretStore;
use nomibot_core::{CoreError, CrewPackage, SignedCrewPackage, MAX_CREW_PACKAGE_BYTES};
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use sha2::{Digest, Sha256};

const KEY_NAME: &str = "NOMI_CREW_SIGNING_KEY";

pub fn package_digest(manifest: &str) -> String {
    hex::encode(Sha256::digest(manifest.as_bytes()))
}

fn signed_text(manifest: &str) -> Vec<u8> {
    // The prefix keeps this signature from being valid for anything else.
    [b"nomi.crew.v1\n", manifest.as_bytes()].concat()
}

fn load_key(secrets: &dyn SecretStore) -> Option<Ed25519KeyPair> {
    let bytes = hex::decode(secrets.read(KEY_NAME)?).ok()?;
    Ed25519KeyPair::from_pkcs8(&bytes).ok()
}

/// This host's public key, if it has published before.
pub fn publisher_id(secrets: &dyn SecretStore) -> Option<String> {
    load_key(secrets).map(|key| hex::encode(key.public_key()))
}

/// Like `publisher_id`, but creates the signing key on first use.
pub fn ensure_publisher_id(secrets: &dyn SecretStore) -> Result<String, CoreError> {
    let failed = || {
        CoreError::runtime(
            "Could not save a signing key. Unlock your keychain and try again.",
            false,
        )
    };
    if secrets.read(KEY_NAME).is_none() {
        let key = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
            .map_err(|_| failed())?;
        secrets.write(KEY_NAME, &hex::encode(key.as_ref()));
    }
    publisher_id(secrets).ok_or_else(failed)
}

pub fn sign_crew(
    package: &CrewPackage,
    secrets: &dyn SecretStore,
) -> Result<SignedCrewPackage, CoreError> {
    let key = load_key(secrets)
        .ok_or_else(|| CoreError::runtime("The signing key is not available.", false))?;
    let manifest = serde_json::to_string(package)
        .map_err(|_| CoreError::runtime("Could not write the package.", false))?;
    Ok(SignedCrewPackage {
        digest: package_digest(&manifest),
        publisher: hex::encode(key.public_key()),
        signature: hex::encode(key.sign(&signed_text(&manifest))),
        manifest,
    })
}

/// Checks that a package is intact, signed by its publisher, and safe to preview.
pub fn verify_crew(
    text: &str,
    app_version: &str,
) -> Result<(SignedCrewPackage, CrewPackage), CoreError> {
    let refuse = |message: &str| CoreError::validation(Some("package"), message);
    // Escaping can double the manifest inside the outer file.
    if text.len() > MAX_CREW_PACKAGE_BYTES * 2 + 4096 {
        return Err(refuse("This package is too large."));
    }
    let signed: SignedCrewPackage =
        serde_json::from_str(text).map_err(|_| refuse("This is not a crew package."))?;
    let changed = "This package was changed after it was signed. Ask for a new copy.";
    if package_digest(&signed.manifest) != signed.digest {
        return Err(refuse(changed));
    }
    let (Ok(public_key), Ok(signature)) = (
        hex::decode(&signed.publisher),
        hex::decode(&signed.signature),
    ) else {
        return Err(refuse(changed));
    };
    UnparsedPublicKey::new(&ED25519, public_key)
        .verify(&signed_text(&signed.manifest), &signature)
        .map_err(|_| refuse(changed))?;
    let package = CrewPackage::parse(&signed.manifest, app_version)?;
    if package.publisher != signed.publisher {
        return Err(refuse(changed));
    }
    Ok((signed, package))
}
