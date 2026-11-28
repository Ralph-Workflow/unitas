use std::collections::BTreeMap;

use crate::error::NetError;

pub const MAX_PENDING_MESSAGES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub sequence: u32,
    pub payload: Vec<u8>,
}

#[derive(Debug)]
pub struct SequenceWindow {
    expected: u32,
    pending: BTreeMap<u32, Vec<u8>>,
    duplicates: u64,
}

impl SequenceWindow {
    pub fn new() -> Self {
        Self {
            expected: 1,
            pending: BTreeMap::new(),
            duplicates: 0,
        }
    }

    pub fn expected(&self) -> u32 {
        self.expected
    }

    pub fn duplicates(&self) -> u64 {
        self.duplicates
    }

    pub fn accept(&mut self, sequence: u32, payload: Vec<u8>) -> Result<Vec<Message>, NetError> {
        if sequence < self.expected {
            self.duplicates += 1;
            return Ok(Vec::new());
        }
        if sequence > self.expected {
            if self.pending.contains_key(&sequence) {
                self.duplicates += 1;
                return Ok(Vec::new());
            }
            if self.pending.len() >= MAX_PENDING_MESSAGES {
                return Err(NetError::SequenceWindowFull);
            }
            self.pending.insert(sequence, payload);
            return Ok(Vec::new());
        }
        let mut ready = Vec::new();
        ready.push(Message { sequence, payload });
        self.expected += 1;
        while let Some(next) = self.pending.remove(&self.expected) {
            ready.push(Message {
                sequence: self.expected,
                payload: next,
            });
            self.expected += 1;
        }
        Ok(ready)
    }
}

impl Default for SequenceWindow {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use crate::error::NetError;
    use crate::sequence::{SequenceWindow, MAX_PENDING_MESSAGES};

    #[test]
    fn out_of_order_arrivals_are_released_in_order() {
        let mut window = SequenceWindow::new();
        assert!(window.accept(2, vec![2]).unwrap_or_default().is_empty());
        assert!(window.accept(3, vec![3]).unwrap_or_default().is_empty());
        let ready = window.accept(1, vec![1]).unwrap_or_default();
        let sequences: Vec<u32> = ready.iter().map(|message| message.sequence).collect();
        assert_eq!(sequences, vec![1, 2, 3]);
    }

    #[test]
    fn duplicate_arrivals_are_dropped_and_counted() {
        let mut window = SequenceWindow::new();
        assert_eq!(window.accept(1, vec![1]).unwrap_or_default().len(), 1);
        assert!(window.accept(1, vec![1]).unwrap_or_default().is_empty());
        assert_eq!(window.duplicates(), 1);
        assert_eq!(window.expected(), 2);
    }

    #[test]
    fn the_reorder_window_rejects_more_than_its_capacity() {
        let mut window = SequenceWindow::new();
        let mut sequence = 2u32;
        for _ in 0..MAX_PENDING_MESSAGES {
            assert!(window
                .accept(sequence, vec![1])
                .unwrap_or_default()
                .is_empty());
            sequence += 1;
        }
        assert!(matches!(
            window.accept(sequence, vec![1]),
            Err(NetError::SequenceWindowFull)
        ));
    }
}
