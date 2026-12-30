//! HTTPS.

use std::io;
use std::sync::{Arc, OnceLock};

use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore};
use tokio_rustls::TlsConnector;
use wasmtime_wasi_http::Error;

use super::wire::{Stream, Wire};
use crate::limits::SECRET_BUFFER;

/// Whom plugins believe who they are: the authorities the system names, and
/// those the host of the server adds.
///
/// They are read when the first plugin needs them. A certificate is checked
/// here and not by the system, which may go to addresses that stand in the
/// certificate, and so to places the plugin itself may not reach.
#[derive(Clone)]
pub(crate) struct Tls {
    added: Arc<[Vec<u8>]>,
    config: Arc<OnceLock<Option<Arc<ClientConfig>>>>,
}

impl Tls {
    pub(crate) fn new(added: Vec<Vec<u8>>) -> Self {
        Self {
            added: added.into(),
            config: Arc::default(),
        }
    }

    pub(super) async fn connect(&self, name: &str, wire: Wire) -> Result<Box<dyn Stream>, Error> {
        let config = self.config.get_or_init(|| self.read()).clone();
        let config = config.ok_or(Error::ConfigurationError)?;
        let name = ServerName::try_from(name.to_owned());
        let name = name.map_err(|_| Error::HttpRequestUriInvalid)?;
        let connector = TlsConnector::from(config);
        let bounded = |session: &mut ClientConnection| {
            session.set_buffer_limit(Some(SECRET_BUFFER));
        };
        let stream = connector.connect_with(name, wire, bounded).await;
        Ok(Box::new(stream.map_err(failed)?))
    }

    fn read(&self) -> Option<Arc<ClientConfig>> {
        let mut roots = RootCertStore::empty();
        // Some of them may be unreadable; the others are as good as before.
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        roots.add_parsable_certificates(
            self.added
                .iter()
                .map(|added| CertificateDer::from_slice(added)),
        );
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .ok()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Some(Arc::new(config))
    }
}

/// Whether it is the certificate or something else.
fn failed(error: io::Error) -> Error {
    let source = error.get_ref();
    let source = source.and_then(|source| source.downcast_ref::<rustls::Error>());
    match source {
        Some(rustls::Error::InvalidCertificate(_)) => Error::TlsCertificateError,
        _ => Error::Tls(error),
    }
}
