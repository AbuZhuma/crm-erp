//! Counted metrics by what was asked, each with the number of the collection's last
//! change it was counted at: the same question with no change since does not go to the
//! database again.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::Value as Json;

/// Kept answers; past this the cache starts over, which is cheap and rare.
const MAX_ENTRIES: usize = 2000;

#[derive(Default)]
pub struct Cache {
    map: Mutex<HashMap<String, (i64, Json)>>,
}

impl Cache {
    pub fn get(&self, key: &str, version: i64) -> Option<Json> {
        let map = self.map.lock().ok()?;
        map.get(key)
            .filter(|(v, _)| *v == version)
            .map(|(_, j)| j.clone())
    }

    pub fn put(&self, key: String, version: i64, value: Json) {
        if let Ok(mut map) = self.map.lock() {
            if map.len() >= MAX_ENTRIES {
                map.clear();
            }
            map.insert(key, (version, value));
        }
    }
}
