//! What wasmtime makes of `crates/parties-plugin-api/wit`.

/// What both sides name: members, texts, times.
mod common {
    wasmtime::component::bindgen!({
        path: "../parties-plugin-api/wit",
        inline: "package parties:both; world both { import parties:plugin/types@1.0.0; }",
        additional_derives: [PartialEq],
    });
}

pub use common::parties::plugin::types;

#[cfg(feature = "server")]
pub(crate) mod server {
    wasmtime::component::bindgen!({
        path: "../parties-plugin-api/wit",
        world: "parties:plugin/server-part",
        imports: {
            "parties:plugin/audio.play": store | trappable,
            "parties:plugin/voice.listen": store | trappable,
            "parties:plugin/audio.[method]sound.id": trappable,
            "parties:plugin/audio.[method]sound.pause": trappable,
            "parties:plugin/audio.[method]sound.resume": trappable,
            "parties:plugin/audio.[method]sound.position": trappable,
            default: async | trappable,
        },
        with: {
            "parties:plugin/types": super::types,
            "parties:plugin/audio.sound": crate::interfaces::Sound,
        },
        exports: { default: async | store },
        additional_derives: [PartialEq],
    });
}

/// Its imports are given by `src/client/imports.rs`: a function made here would
/// copy its arguments before it can say no, and could not end the slice.
#[cfg(feature = "client")]
pub(crate) mod client {
    wasmtime::component::bindgen!({
        path: "../parties-plugin-api/wit",
        world: "parties:plugin/client-part",
        with: { "parties:plugin/types": super::types },
        exports: { default: async },
    });
}
