//! What wasmtime keeps beside the code of a running plugin, and what the code
//! may reach.

use std::path::Path;
use std::sync::Arc;

use parties_plugin_api::manifest::{Capabilities, Setting};
use wasmtime::component::{HasData, HasSelf, Linker, ResourceTable};
use wasmtime_wasi::cli::{WasiCli, WasiCliView};
use wasmtime_wasi::clocks::{WasiClocks, WasiClocksView};
use wasmtime_wasi::filesystem::{FsPerms, WasiFilesystemCtxView};
use wasmtime_wasi::p3 as wasi3;
use wasmtime_wasi::random::{WasiRandom, WasiRandomView};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
use wasmtime_wasi_http::{WasiHttpCtx, WasiHttpCtxView, WasiHttpView};

use crate::bindings::ServerPart;
use crate::files::{self, FilesView, Folder, Listings};
use crate::held::Holding;
use crate::limits::{MAX_RANDOM_LEN, MAX_RESOURCES, MAX_WEB_FIELDS_LEN, MAX_WEB_RESOURCES};
use crate::log::LogSource;
use crate::memory::{Limiter, Memory};
use crate::network::{self, NetworkView, Reach, WebHooks};
use crate::output::Output;
use crate::posts::Posts;
use crate::run::Shared;
use crate::world::SoundId;

/// One running plugin.
pub(crate) struct Plugin {
    wasi: WasiCtx,
    table: ResourceTable,
    folder: Folder,
    listings: Listings,
    reach: Arc<Reach>,
    web: WasiHttpCtx,
    /// Those of HTTP are larger than others, so that there are fewer of them.
    web_table: ResourceTable,
    pub(crate) web_hooks: WebHooks,
    pub(crate) limiter: Limiter,
    pub(crate) holding: Holding,
    pub(crate) posts: Posts,
    /// The number of the sound that began last.
    pub(crate) last_sound: SoundId,
    pub(crate) capabilities: Capabilities,
    pub(crate) settings: Vec<Setting>,
    pub(crate) shared: Arc<Shared>,
}

impl Plugin {
    /// `path` is the folder that `folder` keeps the books of.
    pub(crate) fn new(
        path: &Path,
        folder: Folder,
        reach: Reach,
        memory: Arc<Memory>,
        capabilities: Capabilities,
        settings: Vec<Setting>,
        shared: Arc<Shared>,
    ) -> wasmtime::Result<Self> {
        let output = |source| Output::new(Arc::clone(&shared.log), source);
        // No environment, no arguments and no input: that is what a new one of
        // these has. It has no network either; the plugin gets ours instead.
        let wasi = WasiCtxBuilder::new()
            .stdout(output(LogSource::Output))
            .stderr(output(LogSource::Error))
            .max_random_size(MAX_RANDOM_LEN)
            .allow_tcp(false)
            .allow_udp(false)
            .allow_ip_name_lookup(false)
            // The plugin has a thread of its own, and the books of its folder
            // rest on nothing happening between two calls of the system.
            .allow_blocking_current_thread(true)
            .preopened_dir(path, "/", FsPerms::ReadWrite)?
            .build();
        let mut table = ResourceTable::new();
        table.set_max_capacity(MAX_RESOURCES);
        let mut web_table = ResourceTable::new();
        web_table.set_max_capacity(MAX_WEB_RESOURCES);
        let mut web = WasiHttpCtx::new();
        web.set_field_size_limit(MAX_WEB_FIELDS_LEN);
        let reach = Arc::new(reach);
        let holding = Holding::default();
        Ok(Self {
            wasi,
            table,
            folder,
            listings: Listings::new(holding.clone()),
            web_hooks: WebHooks::new(Arc::clone(&reach)),
            reach,
            web,
            web_table,
            limiter: Limiter::new(memory),
            holding,
            posts: Posts::default(),
            last_sound: 0,
            capabilities,
            settings,
            shared,
        })
    }

    pub(crate) fn files(&mut self) -> FilesView<'_> {
        FilesView {
            wasi: WasiFilesystemCtxView {
                ctx: self.wasi.filesystem(),
                table: &mut self.table,
            },
            folder: &self.folder,
            listings: &mut self.listings,
        }
    }

    pub(crate) fn network(&mut self) -> NetworkView<'_> {
        NetworkView {
            table: &mut self.table,
            reach: &self.reach,
        }
    }

    pub(crate) fn table(&mut self) -> &mut ResourceTable {
        &mut self.table
    }
}

impl WasiView for Plugin {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl WasiHttpView for Plugin {
    fn http(&mut self) -> WasiHttpCtxView<'_> {
        WasiHttpCtxView {
            hooks: &mut self.web_hooks,
            table: &mut self.web_table,
            ctx: &mut self.web,
        }
    }
}

/// `wasi:io` of WASI 0.2 needs nothing but the table.
struct Io;

impl HasData for Io {
    type Data<'a> = &'a mut ResourceTable;
}

/// Everything a component may import. HTTP is there in WASI 0.3 only: nothing
/// in the standard library of Rust asks for the older one.
pub(crate) fn add_to_linker(linker: &mut Linker<Plugin>) -> wasmtime::Result<()> {
    ServerPart::add_to_linker::<_, HasSelf<_>>(linker, |plugin| plugin)?;
    add_wasi2(linker)?;
    files::add_wasi2_to_linker(linker)?;
    network::add_wasi2_to_linker(linker)?;
    wasi3::cli::add_to_linker(linker)?;
    wasi3::clocks::add_to_linker(linker)?;
    wasi3::random::add_to_linker(linker)?;
    network::add_http_to_linker(linker)?;
    network::add_wasi3_to_linker(linker)?;
    files::add_wasi3_to_linker(linker)
}

/// WASI 0.2 without its files and sockets. wasmtime-wasi adds all of it or nothing.
fn add_wasi2(linker: &mut Linker<Plugin>) -> wasmtime::Result<()> {
    use wasmtime_wasi::p2::bindings::{cli, clocks, io, random};

    io::error::add_to_linker::<_, Io>(linker, Plugin::table)?;
    io::poll::add_to_linker::<_, Io>(linker, Plugin::table)?;
    io::streams::add_to_linker::<_, Io>(linker, Plugin::table)?;

    clocks::wall_clock::add_to_linker::<_, WasiClocks>(linker, Plugin::clocks)?;
    clocks::monotonic_clock::add_to_linker::<_, WasiClocks>(linker, Plugin::clocks)?;

    random::random::add_to_linker::<_, WasiRandom>(linker, Plugin::random)?;
    random::insecure::add_to_linker::<_, WasiRandom>(linker, Plugin::random)?;
    random::insecure_seed::add_to_linker::<_, WasiRandom>(linker, Plugin::random)?;

    cli::environment::add_to_linker::<_, WasiCli>(linker, Plugin::cli)?;
    cli::exit::add_to_linker::<_, WasiCli>(linker, Plugin::cli)?;
    cli::stdin::add_to_linker::<_, WasiCli>(linker, Plugin::cli)?;
    cli::stdout::add_to_linker::<_, WasiCli>(linker, Plugin::cli)?;
    cli::stderr::add_to_linker::<_, WasiCli>(linker, Plugin::cli)?;
    cli::terminal_input::add_to_linker::<_, WasiCli>(linker, Plugin::cli)?;
    cli::terminal_output::add_to_linker::<_, WasiCli>(linker, Plugin::cli)?;
    cli::terminal_stdin::add_to_linker::<_, WasiCli>(linker, Plugin::cli)?;
    cli::terminal_stdout::add_to_linker::<_, WasiCli>(linker, Plugin::cli)?;
    cli::terminal_stderr::add_to_linker::<_, WasiCli>(linker, Plugin::cli)
}
