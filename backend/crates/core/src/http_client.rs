use std::time::Duration;

use reqwest::Client;
use rustls::{ClientConfig, RootCertStore};

/// For asking other services. It doesn't follow redirects: none of them should send us elsewhere.
///
/// The provider is deprecated in rustls because it has no post-quantum key exchange. The one that
/// does needs CMake to build.
#[allow(deprecated)]
pub fn http_client(timeout: Duration) -> anyhow::Result<Client> {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let tls = ClientConfig::builder_with_provider(rustls::crypto::ring::default_provider().into())
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let client = Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .build()?;
    Ok(client)
}
