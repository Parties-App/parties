//! What somebody sees and can press, at tables that people play at by pressing
//! what is drawn. The texts are read as the client writes them.

mod belongs;
mod cost;
mod english;
mod heard;
mod motion;
mod places;
mod room;
mod secrets;
mod session;
mod states;
mod turn;
mod walk;

pub use english::all_texts;
pub use walk::Reader;
