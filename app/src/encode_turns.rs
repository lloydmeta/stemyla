//! Whose turn it is among the encodes of an extension: which waiting encode
//! starts, and in which worker.  It holds no browser object, so its tests
//! run natively.  [`crate::encodes`] does the work.
//!
//! The encodes start in the order of the calls.  The first one runs in the
//! first worker, which the Save menu uses too.  Where [`most_at_once`] allows
//! two, the next one runs in a second worker, the helper.  An encode starts
//! there only once the helper listens.  So a helper that does not start ends
//! no encode: the waiting ones run in the first worker, one at a time.

use std::collections::VecDeque;

/// The most encodes at once.  Two need a main pointer that is fine, as a
/// mouse or a trackpad.  A phone or a tablet has a coarse one, and its tab
/// has less memory (MEM-4).  `None` is a browser that cannot tell.
pub fn most_at_once(fine_pointer: Option<bool>) -> usize {
    if fine_pointer == Some(true) { 2 } else { 1 }
}

/// The worker of an encode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    First,
    Helper,
}

/// The helper worker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Helper {
    #[default]
    None,
    Starting,
    Listens,
    /// It ended by itself, or a reset ended it.  No other one starts until
    /// no encode waits or runs ([`Turns::frees_helper`]).
    Ended,
}

struct Waits<T> {
    order: T,
    /// The file that it writes.
    name: String,
    alone: bool,
}

/// The encode in the first worker.
struct Runs {
    name: String,
    alone: bool,
}

/// The encodes that wait, and what runs.
pub struct Turns<T> {
    waiting: VecDeque<Waits<T>>,
    first: Option<Runs>,
    /// The file of the encode in the helper.
    in_helper: Option<String>,
    helper: Helper,
}

impl<T> Default for Turns<T> {
    fn default() -> Self {
        Self {
            waiting: VecDeque::new(),
            first: None,
            in_helper: None,
            helper: Helper::None,
        }
    }
}

impl<T> Turns<T> {
    /// Adds `order`, which writes the file `name`, after the ones that wait.
    /// `alone`: no other encode runs beside it, as for an encode that holds
    /// much memory (MEM-4).
    pub fn push(&mut self, order: T, name: &str, alone: bool) {
        self.waiting.push_back(Waits {
            order,
            name: name.into(),
            alone,
        });
    }

    /// Takes the first order that waits, if it can start now, and the worker
    /// that it runs in.  Two encodes into one file never run at once: the
    /// later one replaces the file of the earlier one.
    pub fn start(&mut self, most: usize) -> Option<(Place, T)> {
        let next = self.waiting.front()?;
        let beside_helper = |name: &String| most > 1 && !next.alone && *name != next.name;
        let place = if self.first.is_none() && self.in_helper.as_ref().is_none_or(beside_helper) {
            Place::First
        } else if self.may_share(most) && self.helper == Helper::Listens && self.in_helper.is_none()
        {
            Place::Helper
        } else {
            return None;
        };
        let Waits { order, name, alone } = self.waiting.pop_front()?;
        match place {
            Place::First => self.first = Some(Runs { name, alone }),
            Place::Helper => self.in_helper = Some(name),
        }
        Some((place, order))
    }

    /// Whether the first order that waits may run beside the one in the first
    /// worker.
    fn may_share(&self, most: usize) -> bool {
        let (Some(runs), Some(next)) = (&self.first, self.waiting.front()) else {
            return false;
        };
        most > 1 && !runs.alone && !next.alone && runs.name != next.name
    }

    /// Whether the caller must start the helper now.  It then calls
    /// [`Self::helper_listens`] or [`Self::helper_ended`].
    pub fn wants_helper(&mut self, most: usize) -> bool {
        let wants = self.helper == Helper::None && self.may_share(most);
        if wants {
            self.helper = Helper::Starting;
        }
        wants
    }

    /// The helper listens: it can take an order.
    pub fn helper_listens(&mut self) {
        if self.helper == Helper::Starting {
            self.helper = Helper::Listens;
        }
    }

    /// The helper takes no order any more.
    pub fn helper_ended(&mut self) {
        if self.helper != Helper::None {
            self.helper = Helper::Ended;
        }
    }

    /// The encode in `place` ended, well or not.
    pub fn ended(&mut self, place: Place) {
        match place {
            Place::First => self.first = None,
            Place::Helper => self.in_helper = None,
        }
    }

    /// No encode waits or runs.
    pub fn is_idle(&self) -> bool {
        self.waiting.is_empty() && self.first.is_none() && self.in_helper.is_none()
    }

    /// Whether the caller must end the helper now: no encode waits or runs.
    /// So its memory is free after the encodes, and it stays for a caller
    /// that asks for the next encode when one ends.
    pub fn frees_helper(&mut self) -> bool {
        self.is_idle() && std::mem::take(&mut self.helper) != Helper::None
    }
}

#[cfg(test)]
mod tests {
    use super::Place::{First, Helper};
    use super::*;

    /// Turns with the orders 0 to `n`, which can share.
    fn turns(n: usize) -> Turns<usize> {
        let mut turns = Turns::default();
        for order in 0..n {
            turns.push(order, &order.to_string(), false);
        }
        turns
    }

    /// Two run at once only with a fine main pointer.  A coarse one, and a
    /// browser that cannot tell, give one.
    #[test]
    fn two_encodes_run_at_once_only_with_a_fine_pointer() {
        let most = [Some(true), Some(false), None].map(most_at_once);
        assert_eq!(most, [2, 1, 1]);
    }

    /// The main pointer can change while an encode runs in the helper.
    #[test]
    fn no_encode_starts_beside_the_helper_once_one_runs_at_a_time() {
        let mut turns = turns(3);
        turns.start(2);
        turns.wants_helper(2);
        turns.helper_listens();
        assert_eq!(turns.start(2), Some((Helper, 1)));
        turns.ended(First);
        assert_eq!(turns.start(1), None, "the helper encodes");
        turns.ended(Helper);
        assert_eq!(turns.start(1), Some((First, 2)));
    }

    #[test]
    fn at_most_two_encodes_run_and_they_start_in_order() {
        let mut turns = turns(5);
        assert_eq!(turns.start(2), Some((First, 0)));
        assert_eq!(turns.start(2), None, "no helper listens");
        assert!(turns.wants_helper(2));
        assert!(!turns.wants_helper(2), "one helper starts");
        assert_eq!(turns.start(2), None, "the helper starts");
        turns.helper_listens();
        assert_eq!(turns.start(2), Some((Helper, 1)));
        assert_eq!(turns.start(2), None, "two run");
        turns.ended(Helper);
        assert_eq!(turns.start(2), Some((Helper, 2)));
        turns.ended(First);
        assert_eq!(turns.start(2), Some((First, 3)));
        assert_eq!(turns.start(2), None, "two run");
        turns.ended(First);
        assert_eq!(turns.start(2), Some((First, 4)));
        assert_eq!(turns.start(2), None, "none waits");
    }

    #[test]
    fn one_encode_at_a_time_starts_no_helper() {
        let mut turns = turns(2);
        assert_eq!(turns.start(1), Some((First, 0)));
        assert!(!turns.wants_helper(1));
        assert_eq!(turns.start(1), None);
        turns.ended(First);
        assert_eq!(turns.start(1), Some((First, 1)));
    }

    /// No other encode runs beside one that must run alone, whichever starts
    /// first, and the order of the calls holds.
    #[test]
    fn an_encode_that_must_be_alone_shares_with_none() {
        let mut turns = turns(2);
        turns.push(2, "2", true);
        turns.push(3, "3", false);
        assert_eq!(turns.start(2), Some((First, 0)));
        assert!(turns.wants_helper(2));
        turns.helper_listens();
        assert_eq!(turns.start(2), Some((Helper, 1)));
        turns.ended(First);
        assert_eq!(turns.start(2), None, "the helper still encodes");
        turns.ended(Helper);
        assert_eq!(turns.start(2), Some((First, 2)));
        assert_eq!(turns.start(2), None, "2 runs alone");
        turns.ended(First);
        assert_eq!(turns.start(2), Some((First, 3)));
    }

    #[test]
    fn an_encode_that_must_be_alone_starts_no_helper() {
        for (first, second) in [(true, false), (false, true)] {
            let mut turns = Turns::default();
            turns.push(0, "0", first);
            turns.push(1, "1", second);
            assert_eq!(turns.start(2), Some((First, 0)));
            assert!(!turns.wants_helper(2), "{first} then {second}");
        }
    }

    /// A helper that does not start, or that stops, takes no order, and no
    /// other one starts for these encodes.  The first worker runs the rest.
    #[test]
    fn a_helper_that_ends_blocks_no_encode() {
        for listens in [false, true] {
            let mut turns = turns(3);
            assert_eq!(turns.start(2), Some((First, 0)));
            assert!(turns.wants_helper(2));
            if listens {
                turns.helper_listens();
                assert_eq!(turns.start(2), Some((Helper, 1)));
            }
            turns.helper_ended();
            if listens {
                turns.ended(Helper);
            }
            turns.helper_listens();
            assert_eq!(turns.start(2), None, "it is not there");
            assert!(!turns.wants_helper(2), "no second one");
            turns.ended(First);
            let next = if listens { 2 } else { 1 };
            assert_eq!(turns.start(2), Some((First, next)));
        }
    }

    /// The second encode into a file waits for the first one, in each worker.
    #[test]
    fn two_encodes_into_one_file_do_not_share() {
        let mut turns = Turns::default();
        for (order, name) in ["a", "a", "b", "b", "c"].into_iter().enumerate() {
            turns.push(order, name, false);
        }
        assert_eq!(turns.start(2), Some((First, 0)));
        assert!(!turns.wants_helper(2), "1 waits for the file of 0");
        assert_eq!(turns.start(2), None);
        turns.ended(First);
        assert_eq!(turns.start(2), Some((First, 1)));
        assert!(turns.wants_helper(2));
        turns.helper_listens();
        assert_eq!(turns.start(2), Some((Helper, 2)));
        turns.ended(First);
        assert_eq!(turns.start(2), None, "3 waits for the file of 2");
        turns.ended(Helper);
        assert_eq!(turns.start(2), Some((First, 3)));
        assert_eq!(turns.start(2), Some((Helper, 4)));
    }

    /// The helper stays while an encode runs, also with none that waits, so
    /// the next call finds it.  It ends after the last encode.
    #[test]
    fn the_helper_ends_after_the_last_encode() {
        let mut turns = turns(2);
        turns.start(2);
        assert!(turns.wants_helper(2));
        assert!(!turns.frees_helper(), "it starts");
        turns.helper_listens();
        assert_eq!(turns.start(2), Some((Helper, 1)));
        turns.ended(Helper);
        assert!(!turns.frees_helper(), "the first worker encodes");
        turns.push(2, "2", false);
        assert_eq!(turns.start(2), Some((Helper, 2)), "the same helper");
        turns.ended(First);
        assert!(!turns.frees_helper(), "it encodes");
        turns.ended(Helper);
        assert!(turns.frees_helper());
        assert!(!turns.frees_helper(), "it ended");
    }

    /// After a helper that ended by itself, a new one can start once no
    /// encode waits or runs.
    #[test]
    fn a_new_helper_can_start_after_all_encodes_ended() {
        let mut turns = turns(3);
        turns.start(2);
        assert!(turns.wants_helper(2));
        turns.helper_ended();
        for _ in 0..2 {
            turns.ended(First);
            assert!(!turns.frees_helper(), "an encode waits");
            turns.start(2);
            assert!(!turns.wants_helper(2), "no second one");
        }
        turns.ended(First);
        assert!(turns.frees_helper(), "the caller drops what is left of it");
        turns.push(3, "3", false);
        turns.push(4, "4", false);
        turns.start(2);
        assert!(turns.wants_helper(2));
    }
}
