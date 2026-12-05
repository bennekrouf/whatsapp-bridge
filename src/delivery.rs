// src/delivery.rs
//
// What a webhook adapter needs once it acknowledges a delivery before the turn
// has run: not answering the same delivery twice, and not running two turns of
// one conversation at the same time.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::{Duration, Instant};

/// Deliveries seen recently, so a retried one is not answered twice.
static SEEN: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
const SEEN_FOR: Duration = Duration::from_secs(10 * 60);

/// True the first time a delivery is seen within `SEEN_FOR`. The key carries
/// the channel and bot, since platform ids are only unique within them.
pub fn first_sighting(key: String) -> bool {
    let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let now = Instant::now();
    if seen.len() > 10_000 {
        seen.retain(|_, at| now.duration_since(*at) < SEEN_FOR);
    }
    match seen.get(&key) {
        Some(at) if now.duration_since(*at) < SEEN_FOR => false,
        _ => {
            seen.insert(key, now);
            true
        }
    }
}

type Turn = tokio::sync::Mutex<()>;

static TURNS: LazyLock<Mutex<HashMap<String, Weak<Turn>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The lock a conversation's turns take one after the other: each turn loads
/// the history and saves it back, so two at once would lose one of them.
pub fn conversation_lock(key: String) -> Arc<Turn> {
    let mut turns = TURNS.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(lock) = turns.get(&key).and_then(Weak::upgrade) {
        return lock;
    }
    turns.retain(|_, lock| lock.strong_count() > 0);
    let lock = Arc::new(Turn::default());
    turns.insert(key, Arc::downgrade(&lock));
    lock
}

#[cfg(test)]
mod tests {
    use super::{conversation_lock, first_sighting};
    use std::sync::Arc;

    #[test]
    fn a_retried_delivery_is_seen_only_once() {
        assert!(first_sighting("app:act-1".into()));
        assert!(!first_sighting("app:act-1".into()));
        assert!(first_sighting("app:act-2".into()));
    }

    #[test]
    fn one_conversation_shares_a_lock_and_another_does_not() {
        let a = conversation_lock("bot:1".into());
        assert!(Arc::ptr_eq(&a, &conversation_lock("bot:1".into())));
        assert!(!Arc::ptr_eq(&a, &conversation_lock("bot:2".into())));
    }
}
