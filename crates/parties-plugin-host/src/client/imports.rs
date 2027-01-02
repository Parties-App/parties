//! What a client part can ask of its client: `send`, `wake-after`, `cue` and
//! the time.
//!
//! The time a page spends here is its own. wasmtime looks at none of it, so
//! each function looks at the slice when it begins and when it is done. By then
//! wasmtime has read the arguments, which it may do for 2 MiB of them: so what
//! is asked for here are places in the memory of the page and no copies.

use std::time::Instant;

use tokio::task::yield_now;
use wasmtime::component::{ComponentNamedList, Lift, Linker, LinkerInstance, Lower};
use wasmtime::component::{WasmList, WasmStr};
use wasmtime::{AsContextMut, StoreContextMut};

use super::calls::Calls;
use crate::bindings::client::parties::plugin::ui;
use crate::bindings::types;

type Store<'a> = StoreContextMut<'a, Calls>;

/// Gives a client part all it can ask for.
pub(super) fn add_to_linker(linker: &mut Linker<Calls>) -> wasmtime::Result<()> {
    // Both have nothing but types.
    types::add_to_linker::<_, Calls>(linker, |calls| calls)?;
    ui::add_to_linker::<_, Calls>(linker, |calls| calls)?;
    let client = &mut linker.instance("parties:plugin/client@1.0.0")?;
    add(client, "send", send)?;
    add(client, "wake-after", wake_after)?;
    add(client, "cue", cue)?;
    let time = &mut linker.instance("parties:plugin/time@1.0.0")?;
    add(time, "now", now)
}

/// Adds a function in which the page has no more time than in its own code.
fn add<Given, Answer>(
    instance: &mut LinkerInstance<'_, Calls>,
    name: &str,
    function: fn(&mut Store<'_>, Given) -> wasmtime::Result<Answer>,
) -> wasmtime::Result<()>
where
    Given: ComponentNamedList + Lift + Send + 'static,
    Answer: ComponentNamedList + Lower + Send + 'static,
{
    instance.func_wrap_async(name, move |mut store, given: Given| {
        Box::new(async move {
            look(&mut store).await?;
            let answer = function(&mut store, given)?;
            look(&mut store).await?;
            Ok(answer)
        })
    })
}

/// Gives the thread back if the slice is over, or ends the call that had its
/// last one: what wasmtime does where it looks by itself.
pub(super) async fn look(store: &mut impl AsContextMut<Data = Calls>) -> wasmtime::Result<()> {
    let mut store = store.as_context_mut();
    if store.data().slice.is_over() {
        store.data_mut().count_slice()?;
        yield_now().await;
        // Or this slice would be counted again where the code goes on.
        store.set_epoch_deadline(1);
    }
    Ok(())
}

fn send(store: &mut Store<'_>, (data,): (WasmList<u8>,)) -> wasmtime::Result<(bool,)> {
    let data = data.as_le_slice(&*store);
    Ok((store.data().send(data),))
}

fn wake_after(store: &mut Store<'_>, (ms,): (u32,)) -> wasmtime::Result<()> {
    store.data_mut().wake_after(ms);
    Ok(())
}

/// A name can only be read as a whole, and that is not done for one that is not
/// heard.
fn cue(store: &mut Store<'_>, (name,): (WasmStr,)) -> wasmtime::Result<(bool,)> {
    if !store.data().may_cue(Instant::now()) {
        return Ok((false,));
    }
    let name = name.to_str(&*store)?;
    Ok((store.data().cue(&name),))
}

fn now(store: &mut Store<'_>, (): ()) -> wasmtime::Result<(u64,)> {
    Ok((store.data().now(),))
}
