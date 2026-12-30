//! What wasmtime makes of `crates/parties-plugin-api/wit`.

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
        "parties:plugin/audio.sound": crate::interfaces::Sound,
    },
    exports: { default: async | store },
    additional_derives: [PartialEq],
});
