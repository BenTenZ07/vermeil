//! Play order: a context (album, playlist…) plus tracks queued by hand.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Queue {
    /// Opaque label for the thing being played, e.g. `album:12`.
    pub context: String,
    items: Vec<i64>,
    /// Play order as indices into `items`.
    order: Vec<u32>,
    pos: usize,
    manual: VecDeque<i64>,
    /// A hand-queued track is playing; `pos` still marks the context.
    playing_manual: Option<i64>,
    pub shuffle: bool,
    pub repeat: Repeat,
    #[serde(skip)]
    rng: u64,
}

impl Queue {
    fn rand(&mut self, n: usize) -> usize {
        if self.rng == 0 {
            self.rng = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64)
                | 1;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 16) as usize % n.max(1)
    }

    /// Orders tracks with `keep` first when shuffling.
    fn reorder(&mut self, keep: usize) {
        self.order = (0..self.items.len() as u32).collect();
        self.pos = keep;
        if self.shuffle && !self.items.is_empty() {
            self.order.swap(0, keep);
            for i in (2..self.order.len()).rev() {
                let j = 1 + self.rand(i);
                self.order.swap(i, j);
            }
            self.pos = 0;
        }
    }

    /// `start: None` lets shuffle pick the opening track.
    pub fn set_context(&mut self, context: String, items: Vec<i64>, start: Option<usize>) {
        self.context = context;
        self.items = items;
        self.playing_manual = None;
        let n = self.items.len();
        let first = match start {
            Some(i) => i.min(n.saturating_sub(1)),
            None if self.shuffle && n > 0 => self.rand(n),
            None => 0,
        };
        self.reorder(first);
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle == on {
            return;
        }
        let cur = self.order.get(self.pos).copied().unwrap_or(0) as usize;
        self.shuffle = on;
        self.reorder(cur);
    }

    pub fn current(&self) -> Option<i64> {
        self.playing_manual
            .or_else(|| self.order.get(self.pos).map(|&i| self.items[i as usize]))
    }

    /// What follows when the current track ends by itself.
    pub fn peek_auto(&self) -> Option<i64> {
        if self.repeat == Repeat::One {
            return self.current();
        }
        self.peek_skip()
    }

    fn peek_skip(&self) -> Option<i64> {
        if let Some(&m) = self.manual.front() {
            return Some(m);
        }
        let next = self.pos + 1;
        if next < self.order.len() {
            return Some(self.items[self.order[next] as usize]);
        }
        if self.repeat != Repeat::Off {
            return self.order.first().map(|&i| self.items[i as usize]);
        }
        None
    }

    /// Moves on after a track ended by itself.
    pub fn advance_auto(&mut self) -> Option<i64> {
        if self.repeat == Repeat::One {
            return self.current();
        }
        self.advance()
    }

    /// Moves to the next track, as when the listener presses Next.
    pub fn advance(&mut self) -> Option<i64> {
        if let Some(m) = self.manual.pop_front() {
            self.playing_manual = Some(m);
            return Some(m);
        }
        if self.pos + 1 < self.order.len() {
            self.pos += 1;
        } else if self.repeat != Repeat::Off && !self.order.is_empty() {
            self.pos = 0;
        } else {
            return None;
        }
        self.playing_manual = None;
        self.current()
    }

    pub fn back(&mut self) -> Option<i64> {
        if self.playing_manual.take().is_some() {
            return self.current();
        }
        if self.pos > 0 {
            self.pos -= 1;
        } else if self.repeat == Repeat::All && !self.order.is_empty() {
            self.pos = self.order.len() - 1;
        }
        self.current()
    }

    pub fn rewind(&mut self) {
        self.playing_manual = None;
        self.pos = 0;
    }

    pub fn play_next(&mut self, ids: &[i64]) {
        for &id in ids.iter().rev() {
            self.manual.push_front(id);
        }
    }

    pub fn append(&mut self, ids: &[i64]) {
        self.manual.extend(ids);
    }

    pub fn manual(&self) -> Vec<i64> {
        self.manual.iter().copied().collect()
    }

    pub fn upcoming(&self, limit: usize) -> Vec<i64> {
        self.order
            .iter()
            .skip(self.pos + 1)
            .take(limit)
            .map(|&i| self.items[i as usize])
            .collect()
    }

    pub fn upcoming_len(&self) -> usize {
        self.order.len().saturating_sub(self.pos + 1)
    }

    /// Jumps to the n-th entry of the hand-queued list.
    pub fn jump_manual(&mut self, n: usize) -> Option<i64> {
        if n >= self.manual.len() {
            return None;
        }
        self.manual.drain(..n);
        self.advance()
    }

    /// Jumps to the n-th upcoming context entry, leaving the hand-queued list.
    pub fn jump_upcoming(&mut self, n: usize) -> Option<i64> {
        let p = self.pos + 1 + n;
        if p >= self.order.len() {
            return None;
        }
        self.pos = p;
        self.playing_manual = None;
        self.current()
    }

    pub fn remove_manual(&mut self, n: usize) {
        self.manual.remove(n);
    }

    pub fn remove_upcoming(&mut self, n: usize) {
        let p = self.pos + 1 + n;
        if p < self.order.len() {
            let gone = self.order.remove(p);
            self.items.remove(gone as usize);
            for i in self.order.iter_mut().filter(|i| **i > gone) {
                *i -= 1;
            }
        }
    }

    pub fn move_manual(&mut self, from: usize, to: usize) {
        if let Some(x) = self.manual.remove(from) {
            self.manual.insert(to.min(self.manual.len()), x);
        }
    }

    pub fn clear_manual(&mut self) {
        self.manual.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.current().is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(n: i64) -> Queue {
        let mut q = Queue::default();
        q.set_context("t".into(), (0..n).collect(), Some(0));
        q
    }

    #[test]
    fn linear_then_stops() {
        let mut q = q(3);
        assert_eq!(q.peek_auto(), Some(1));
        assert_eq!(q.advance_auto(), Some(1));
        assert_eq!(q.advance_auto(), Some(2));
        assert_eq!(q.peek_auto(), None);
        assert_eq!(q.advance_auto(), None);
        assert_eq!(q.current(), Some(2));
    }

    #[test]
    fn manual_plays_between_context_tracks() {
        let mut q = q(3);
        q.append(&[9]);
        q.play_next(&[7, 8]);
        let got: Vec<_> = std::iter::from_fn(|| q.advance_auto()).collect();
        assert_eq!(got, [7, 8, 9, 1, 2]);
    }

    #[test]
    fn back_from_manual_returns_to_context() {
        let mut q = q(3);
        q.advance();
        q.append(&[9]);
        q.advance();
        assert_eq!(q.current(), Some(9));
        assert_eq!(q.back(), Some(1));
        assert_eq!(q.back(), Some(0));
    }

    #[test]
    fn shuffle_visits_everything_once_and_unshuffles_in_place() {
        let mut q = q(50);
        q.jump_upcoming(9);
        q.set_shuffle(true);
        assert_eq!(q.current(), Some(10));
        let mut seen = vec![q.current().unwrap()];
        while let Some(x) = q.advance() {
            seen.push(x);
        }
        assert_ne!(seen, (0..50).collect::<Vec<_>>());
        let last = *seen.last().unwrap();
        seen.sort();
        assert_eq!(seen, (0..50).collect::<Vec<_>>());
        q.set_shuffle(false);
        assert_eq!(q.current(), Some(last));
        assert_eq!(q.upcoming_len(), (49 - last) as usize);
    }

    #[test]
    fn repeat_modes() {
        let mut q = q(2);
        q.repeat = Repeat::One;
        assert_eq!(q.advance_auto(), Some(0));
        assert_eq!(q.advance(), Some(1));
        q.repeat = Repeat::All;
        assert_eq!(q.advance_auto(), Some(0));
    }
}
