//! What lets a page have its turn in the window: it begins as the window
//! draws, and ends when all of that is done.

use std::{
    sync::{
        Arc, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, FrameCallback, Timeout},
    },
    components::Stack,
    node::Element,
};

use super::board::{Board, PageBoard};

/// Each of these waits is twice as long as the one before, the first a
/// millisecond: the last is longer than a page ever waits.
const WAITS: u32 = 17;

/// How a board reaches the window that shows it, from any thread.
pub(super) struct Hand {
    /// Of which [`Heart`].
    number: u64,
    frame: FrameCallback,
    waits: Vec<(Duration, Timeout)>,
}

impl Hand {
    /// The board is asked for its turn after this time, or already before.
    /// The toolkit makes a timer only with the length it has for good, and
    /// making one costs a pass of the window. So the longest that is not too
    /// long is taken, and the board asks for the rest of the time then.
    pub fn wakes_after(&self, wait: Duration) {
        if wait.is_zero() {
            return self.frame.start();
        }
        let fits = self.waits.iter().rev().find(|(long, _)| *long <= wait);
        if let Some((_, timer)) = fits.or(self.waits.first()) {
            timer.start();
        }
    }

    pub fn is_of(&self, number: u64) -> bool {
        self.number == number
    }
}

/// Gives the board its [`Hand`] for as long as it is there.
pub(super) struct Heart {
    number: u64,
    board: Arc<Board>,
}

impl Component for Heart {
    type Props = PageBoard;

    fn create(ctx: &mut Ctx) -> Self {
        static NUMBERS: AtomicU64 = AtomicU64::new(0);
        let number = NUMBERS.fetch_add(1, Ordering::Relaxed);
        let board = Arc::clone(ctx.props::<PageBoard>().board());
        let of_board = |act: fn(&Arc<Board>)| {
            let board: Weak<Board> = Arc::downgrade(&board);
            move || {
                if let Some(board) = board.upgrade() {
                    act(&board);
                }
            }
        };
        let of_the_frame: Weak<Board> = Arc::downgrade(&board);
        // It runs out right after the pass in which it was started.
        let drawn = ctx.create_timeout(Duration::ZERO, of_board(Board::ends_turn));
        let frame = ctx.on_frame(move |_| {
            let board = of_the_frame.upgrade();
            let moves = board.is_some_and(|board| board.begins_turn());
            // Started here, it would not run for the next frame: the end of
            // the turn sees to that.
            drawn.start();
            moves
        });
        let waits = (0..WAITS).map(|power| {
            let long = Duration::from_millis(1 << power);
            let timer = ctx.create_timeout(long, of_board(Board::asks_for_turn));
            (long, timer)
        });
        let waits = waits.collect();
        board.is_shown_by(Hand {
            number,
            frame,
            waits,
        });
        Self { number, board }
    }

    fn render(&self, _ctx: &mut Ctx) -> impl Into<Element> {
        Stack::new().size(0.0, 0.0).pointer_events_none()
    }
}

impl Drop for Heart {
    fn drop(&mut self) {
        self.board.is_shown_no_more(self.number);
    }
}
