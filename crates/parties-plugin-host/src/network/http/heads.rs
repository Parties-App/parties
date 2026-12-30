//! What stands before the bodies: the first line of a request, and headers.
//! wasmtime-wasi-http bounds the headers a plugin makes and nothing else.

use http::header::TRANSFER_ENCODING;
use http::{HeaderMap, HeaderValue, Response};
use http_body::Body as _;
use hyper::body::Incoming;
use wasmtime::component::{Linker, Resource};
use wasmtime_wasi_http::p3::Request;
use wasmtime_wasi_http::p3::bindings::http::types::{HostRequest, Method};
use wasmtime_wasi_http::{Error, WasiHttpView};

use super::guest;
use crate::limits::{MAX_WEB_HOST_LEN, MAX_WEB_METHOD_LEN, MAX_WEB_PATH_LEN, WEB_BUFFER};
use crate::plugin::Plugin;

/// The interface its functions are replaced in.
const TYPES: &str = "wasi:http/types@0.3.0";

/// Gives a component `wasi:http`. A request keeps what it is told in the memory
/// of the host, so whatever is too long is not a method, a host or a path.
pub(crate) fn add_to_linker(linker: &mut Linker<Plugin>) -> wasmtime::Result<()> {
    wasmtime_wasi_http::p3::add_to_linker(linker)?;
    linker.allow_shadowing(true);
    let mut types = linker.instance(TYPES)?;
    types.func_wrap(
        "[method]request.set-method",
        |mut store, (request, method): (Resource<Request>, Method)| {
            if matches!(&method, Method::Other(name) if name.len() > MAX_WEB_METHOD_LEN) {
                return Ok((Err(()),));
            }
            Ok((store.data_mut().http().set_method(request, method)?,))
        },
    )?;
    types.func_wrap(
        "[method]request.set-path-with-query",
        |mut store, (request, path): (Resource<Request>, Option<String>)| {
            if is_longer(path.as_deref(), MAX_WEB_PATH_LEN) {
                return Ok((Err(()),));
            }
            Ok((store.data_mut().http().set_path_with_query(request, path)?,))
        },
    )?;
    types.func_wrap(
        "[method]request.set-authority",
        |mut store, (request, host): (Resource<Request>, Option<String>)| {
            if is_longer(host.as_deref(), MAX_WEB_HOST_LEN) {
                return Ok((Err(()),));
            }
            Ok((store.data_mut().http().set_authority(request, host)?,))
        },
    )?;
    guest::add_to_linker(&mut types)?;
    linker.allow_shadowing(false);
    Ok(())
}

fn is_longer(text: Option<&str>, most: usize) -> bool {
    text.is_some_and(|text| text.len() > most)
}

/// Takes the headers of an answer out of the buffer they were read into, which
/// would be there for as long as the plugin keeps them.
pub(super) fn keep_alone(headers: &mut HeaderMap) -> Result<(), Error> {
    let len: usize = headers
        .iter()
        .map(|(name, value)| name.as_str().len() + value.len())
        .sum();
    // One that comes in a single piece can be longer than the buffer.
    if len > WEB_BUFFER {
        return Err(Error::HttpResponseHeaderSectionSize(None));
    }
    for value in headers.values_mut() {
        let alone = HeaderValue::from_bytes(value.as_bytes());
        *value = alone.map_err(|_| Error::HttpProtocolError)?;
    }
    Ok(())
}

/// Whether it is known where the answer ends while the connection goes on.
pub(super) fn says_its_length(answer: &Response<Incoming>) -> bool {
    let is_known = answer.body().size_hint().exact().is_some();
    is_known || answer.headers().contains_key(TRANSFER_ENCODING)
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use http::header::LOCATION;

    use super::*;

    #[test]
    fn the_headers_of_an_answer_let_go_of_what_they_were_read_from() {
        let read = Bytes::from(vec![b'x'; WEB_BUFFER]);
        let lies_in_it =
            |value: &HeaderValue| read.as_ptr_range().contains(&value.as_bytes().as_ptr());
        let place = HeaderValue::from_maybe_shared(read.slice(..10)).expect("a value");
        assert!(lies_in_it(&place));
        let mut headers = HeaderMap::new();
        headers.insert(LOCATION, place);
        keep_alone(&mut headers).expect("they are short");
        assert_eq!(headers[LOCATION], "x".repeat(10));
        assert!(!lies_in_it(&headers[LOCATION]));

        let long = HeaderValue::from_maybe_shared(read.clone()).expect("a value");
        headers.insert(LOCATION, long);
        let refused = keep_alone(&mut headers).expect_err("they are long");
        assert!(matches!(refused, Error::HttpResponseHeaderSectionSize(_)));
    }
}
