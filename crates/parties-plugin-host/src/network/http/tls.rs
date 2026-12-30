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

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::time::Duration;

    use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
    use rustls::pki_types::PrivateKeyDer;
    use rustls::{ServerConfig, ServerConnection, StreamOwned};
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpStream;

    use super::super::course::Course;
    use super::*;
    use crate::network::shortage::tests::{pattern, refuse};
    use crate::network::tests::{listener, reach};

    /// What `a.test` shows, and the authority behind it.
    fn shown() -> (ServerConfig, Vec<u8>) {
        let mut params = CertificateParams::new(Vec::new()).expect("no name");
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let key = KeyPair::generate().expect("a key");
        let authority = CertifiedIssuer::self_signed(params, key).expect("an authority");
        let key = KeyPair::generate().expect("a key");
        let params = CertificateParams::new(vec!["a.test".to_owned()]).expect("a name");
        let certificate = params.signed_by(&key, &authority).expect("a certificate");
        let key = PrivateKeyDer::try_from(key.serialize_der()).expect("a key");
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("versions")
            .with_no_client_auth()
            .with_single_cert(vec![certificate.der().clone()], key);
        (config.expect("they fit"), authority.der().to_vec())
    }

    #[tokio::test]
    async fn a_shortage_of_the_system_breaks_no_record() {
        let (config, authority) = shown();
        let (listener, address) = listener();
        let heard = std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("it came");
            let session = ServerConnection::new(Arc::new(config)).expect("a session");
            let mut heard = Vec::new();
            let mut stream = StreamOwned::new(session, stream);
            stream.read_to_end(&mut heard).map(|_| heard)
        });
        let reach = reach(&[], None);
        let place = reach.place().expect("a place");
        let (course, patience) = (Course::new(), Duration::from_secs(5));
        let stream = TcpStream::connect(address).await.expect("it listens");
        let wire = Wire::new(stream, &reach.traffic, &place, &course, patience);
        refuse(2);
        let stream = Tls::new(vec![authority]).connect("a.test", wire).await;
        let mut stream = stream.expect("it is whom the authority names");
        let said = pattern(100_000);
        for piece in said.chunks(20_000) {
            refuse(2);
            stream.write_all(piece).await.expect("it only has to wait");
        }
        stream.shutdown().await.expect("it says an end");
        drop(stream);
        course.take_left().expect("the connection").close();
        let heard = heard.join().expect("it does not panic");
        assert_eq!(heard.expect("a good end"), said);
    }
}
