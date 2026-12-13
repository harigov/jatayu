//! How often one phone may be pushed to, and one address may register.
//!
//! Kept in memory: a restart forgets it, which lets through one more burst.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The most keys kept. Reached only by an attack: full buckets, which is what
/// everybody idle has, are dropped first.
const MAX_KEYS: usize = 100_000;

struct Bucket {
    left: f64,
    at: Instant,
}

/// A bucket for each key: `burst` at once, then one every `every`.
pub struct Limit<K> {
    burst: f64,
    every: Duration,
    max_keys: usize,
    buckets: Mutex<HashMap<K, Bucket>>,
}

impl<K: Hash + Eq> Limit<K> {
    pub fn new(burst: u32, every: Duration) -> Self {
        Self { burst: burst.into(), every, max_keys: MAX_KEYS, buckets: Mutex::default() }
    }

    fn filled(&self, bucket: &Bucket, now: Instant) -> f64 {
        let since = now.saturating_duration_since(bucket.at).as_secs_f64();
        (bucket.left + since / self.every.as_secs_f64()).min(self.burst)
    }

    /// Take one for `key`, or say how many seconds until there is one.
    pub fn take(&self, key: K, now: Instant) -> Result<(), u64> {
        let mut buckets = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        if !buckets.contains_key(&key) && buckets.len() >= self.max_keys {
            buckets.retain(|_, b| self.filled(b, now) < self.burst);
            if buckets.len() >= self.max_keys {
                return Err(self.every.as_secs().max(1));
            }
        }
        let bucket = buckets.entry(key).or_insert(Bucket { left: self.burst, at: now });
        bucket.left = self.filled(bucket, now);
        bucket.at = now;
        if bucket.left < 1.0 {
            let wait = (1.0 - bucket.left) * self.every.as_secs_f64();
            return Err(wait.ceil().max(1.0) as u64);
        }
        bucket.left -= 1.0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_then_one_at_a_time_each_key_by_itself() {
        let limit = Limit::new(3, Duration::from_secs(60));
        let start = Instant::now();
        for _ in 0..3 {
            assert_eq!(limit.take("a", start), Ok(()));
        }
        assert_eq!(limit.take("a", start), Err(60));
        assert_eq!(limit.take("b", start), Ok(()));
        assert_eq!(limit.take("a", start + Duration::from_secs(30)), Err(30));
        assert_eq!(limit.take("a", start + Duration::from_secs(61)), Ok(()));
        assert!(limit.take("a", start + Duration::from_secs(61)).is_err());
    }

    #[test]
    fn it_never_keeps_more_than_its_most() {
        let mut limit = Limit::new(2, Duration::from_secs(10));
        limit.max_keys = 2;
        let start = Instant::now();
        assert!(limit.take(1, start).is_ok());
        assert!(limit.take(2, start).is_ok());
        assert!(limit.take(3, start).is_err(), "nobody is idle");
        assert!(limit.take(1, start).is_ok(), "a key it has still counts");
        assert!(limit.take(3, start + Duration::from_secs(60)).is_ok(), "the idle went");
        assert_eq!(limit.buckets.lock().unwrap().len(), 1);
    }
}
