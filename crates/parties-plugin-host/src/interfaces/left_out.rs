//! `voice`: step P9 (docs/architecture/21-plugins.md, section 17). Until then
//! nobody may listen.

use wasmtime::component::{Access, HasSelf, StreamReader};

use crate::bindings::server::parties::plugin::voice::{self, Heard, ListenError};
use crate::plugin::Plugin;
use crate::world::ActivityId;

impl voice::Host for Plugin {}

impl voice::HostWithStore<Plugin> for HasSelf<Plugin> {
    fn listen(
        _store: Access<'_, Plugin, Self>,
        _activity: ActivityId,
    ) -> wasmtime::Result<Result<StreamReader<Heard>, ListenError>> {
        Ok(Err(ListenError::NotAllowed))
    }
}
