use std::collections::HashMap;
use std::hash::Hash;

use super::{InputState, Key};

#[derive(Debug)]
pub struct ActionMap<A> {
    bindings: HashMap<A, Vec<Key>>,
}

impl<A: Eq + Hash> ActionMap<A> {
    pub fn new() -> Self {
        Self {
            bindings: HashMap::new(),
        }
    }

    pub fn unbind(&mut self, action: &A, key: Key) {
        if let Some(keys) = self.bindings.get_mut(action) {
            keys.retain(|&k| k != key);
        }
    }

    pub fn clear_bindings(&mut self, action: &A) {
        self.bindings.remove(action);
    }

    pub fn bind(&mut self, action: A, key: Key) {
        let keys = self.bindings.entry(action).or_default();

        if !keys.contains(&key) {
            keys.push(key);
        }
    }

    pub fn pressed(&self, action: &A, input: &InputState) -> bool {
        self.bindings
            .get(action)
            .is_some_and(|keys| keys.iter().any(|key| input.pressed(*key)))
    }

    pub fn just_pressed(&self, action: &A, input: &InputState) -> bool {
        self.bindings
            .get(action)
            .is_some_and(|keys| keys.iter().any(|key| input.just_pressed(*key)))
    }
}

impl<A: Eq + Hash> Default for ActionMap<A> {
    fn default() -> Self {
        Self::new()
    }
}
