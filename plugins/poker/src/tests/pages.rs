//! What somebody sees and can press, at tables that people play at by pressing
//! what is drawn. The texts are read as the client writes them.

mod belongs;
mod cards;
mod cost;
mod english;
mod exchange;
mod heard;
mod large;
mod meanwhile;
mod motion;
mod places;
mod press;
mod room;
mod scene;
mod secrets;
mod session;
mod sounds;
mod states;
mod turn;
mod untold;
mod walk;

pub use english::all_texts;
pub use walk::Reader;
