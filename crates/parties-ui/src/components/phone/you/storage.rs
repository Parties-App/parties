//! "Storage": what the kept pictures and plugins take, and the button that lets
//! go of them. The page is told to the state, which counts them only while it is
//! in front.

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::Column,
    node::Element,
};

use super::{inside, scrolls};
use crate::{
    commands::Command,
    components::{
        control::{Role, Said},
        phone::{
            buttons::{able, wide_button},
            frame::Frame,
            navigation::Navigation,
            panel::{panel, panels},
            setting_rows::words,
        },
        surface::FILL,
        tokens,
    },
    msg,
    theme::{TextRole, typography::paragraph},
};

pub(super) struct Storage;

impl Component for Storage {
    type Props = Navigation;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let frame = Frame::of(ctx);
        let model = ctx.props::<Navigation>().model().clone();
        let storage = model.storage();
        let kept = |words: Column| words.id("phone-storage-kept").width(FILL).flex(0.0);
        let content = if storage.keeps_files {
            let name = (msg::storage_in_use(), tokens.text);
            let plain = (tokens.control, tokens.text);
            let clear = wide_button(&tokens, plain, None, msg::storage_clear());
            let clear = able(
                clear.id("phone-storage-clear"),
                storage.can_clear,
                model.command(Command::ClearStorage),
            );
            let said = kept(words(&tokens, name, Some(&storage.kept)));
            let said = if storage.is_empty() {
                said.role(Role::Status)
            } else {
                said
            };
            inside(Column::new())
                .child(said)
                .child(clear.called(msg::storage_clear_name()))
        } else {
            let line = msg::phone_pictures_not_kept();
            let line = paragraph(TextRole::Body, tokens.text_secondary, line).width(FILL);
            inside(Column::new()).child(kept(Column::new().child(line)))
        };
        scrolls(&tokens, &frame, panels().child(panel(&tokens, content)))
    }
}
