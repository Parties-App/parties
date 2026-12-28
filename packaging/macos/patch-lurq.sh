#!/bin/sh
# Mends lurq 0.90.0 for macOS, in the copy cargo has unpacked. Run once
# before a build on a Mac; a second run changes nothing. It goes with the
# lurq that has all of it by itself. It ends with an error, and says why,
# where that copy is of another version or has other lines.
#
# 1. A window nobody can see (behind another one, or closed to the menu bar)
#    gets no picture to draw into. The frame that could not be shown was
#    asked for again at once, a thousand times a second: a whole core for
#    nothing. Such a window asks for its frame when it shows again, or once
#    for a call through MCP, which may be for a picture of it.
# 2. A window besides the main one that shows a video (a stream in a window of
#    its own) turned the loop without a pause while a frame of it waited to
#    be drawn: a whole core again. It asks for the frame once and sleeps
#    until the frame is due, as the main window does.
#
# Cargo does not notice a changed copy: a target folder that has lurq built
# already needs `cargo clean -p lurq`.
set -eu

fail() {
    echo "patch-lurq.sh: $1" >&2
    exit 1
}

# mended LINES TEXT: the mended file has TEXT in that many lines.
mended() {
    [ "$(grep -cF "$2" "$shell.new")" = "$1" ] || fail "not mended, $shell has other lines: $2"
}

cd "$(dirname "$0")/../.."
cargo fetch --locked
for lurq in "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/lurq-0.90.0/src/app; do
    shell=$lurq/winit_shell.rs
    [ -f "$shell" ] || fail "there is no $shell: which lurq does Cargo.lock name?"
    # From the file as it came, whatever an older script made of it.
    [ -f "$shell.orig" ] || cp "$shell" "$shell.orig"
    sed -e 's/if self\.tree\.needs_redraw() && self\.tree\.ready_for_frame() {/if self.tree.needs_redraw() \&\& self.tree.ready_for_frame() \&\& !self.frames.hidden() {/' \
        -e 's/if tree\.needs_redraw() && tree\.ready_for_frame() {/if (tree.needs_redraw() || tree.has_continuous_redraw_video()) \&\& tree.ready_for_frame() \&\& !self.frames.hidden() {/' \
        -e 's/\.is_some_and(|secondary| secondary\.tree()\.has_continuous_redraw_video() && /&!secondary_window.frames.pending() \&\& !secondary_window.frames.hidden() \&\& /' \
        -e 's/^\( *self\.present_mcp_input(event_loop);\)$/\1 if self.main.tree.needs_redraw() { self.main.request_redraw(); }/' \
        "$shell.orig" > "$shell.new"
    # The main window and the others.
    mended 2 'ready_for_frame() && !self.frames.hidden() {'
    mended 1 'secondary_window.frames.pending() && !secondary'
    mended 1 'present_mcp_input(event_loop); if'
    cmp -s "$shell" "$shell.new" || cat "$shell.new" > "$shell"
    rm "$shell.new"
done
