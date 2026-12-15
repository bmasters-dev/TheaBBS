//! Failed-login limits (accounts.md §2, protocol.md §11), kept in memory.
//!
//! Both the address and the account have a budget of failures in a window.
//! Past it, sign-ins from that address or to that account wait until the
//! window has moved on. Memory is capped: the oldest entries go first.

use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Failures allowed per address in the window.
    pub per_address: usize,
    /// Failures allowed per account in the window (from any address).
    pub per_account: usize,
    /// The window, in seconds.
    pub window: u64,
    /// Most addresses and accounts remembered.
    pub remember: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            per_address: 10,
            per_account: 5,
            window: 15 * 60,
            remember: 100_000,
        }
    }
}

#[derive(Debug, Default)]
pub struct Limiter {
    limits: Limits,
    addresses: BTreeMap<String, VecDeque<u64>>,
    accounts: BTreeMap<String, VecDeque<u64>>,
}

/// Seconds until a sign-in may be tried again, if it may not now.
pub type Wait = Option<u64>;

impl Limiter {
    pub fn new(limits: Limits) -> Limiter {
        Limiter {
            limits,
            ..Limiter::default()
        }
    }

    /// Whether a sign-in for `account` (a handle key) from `address` may be
    /// tried at `now`.
    pub fn check(&mut self, address: &str, account: &str, now: u64) -> Wait {
        let w = self.limits.window;
        let a = wait(self.addresses.get_mut(address), self.limits.per_address, w, now);
        let b = wait(self.accounts.get_mut(account), self.limits.per_account, w, now);
        a.max(b)
    }

    pub fn failed(&mut self, address: &str, account: &str, now: u64) {
        let r = self.limits.remember;
        note(&mut self.addresses, address, now, r);
        note(&mut self.accounts, account, now, r);
    }

    /// A good sign-in clears the account's failures (not the address's).
    pub fn succeeded(&mut self, account: &str) {
        self.accounts.remove(account);
    }
}

fn wait(times: Option<&mut VecDeque<u64>>, budget: usize, window: u64, now: u64) -> Wait {
    let times = times?;
    while times.front().is_some_and(|t| t + window <= now) {
        times.pop_front();
    }
    if times.len() < budget {
        return None;
    }
    times.front().map(|t| t + window - now)
}

fn note(map: &mut BTreeMap<String, VecDeque<u64>>, key: &str, now: u64, remember: usize) {
    if !map.contains_key(key) && map.len() >= remember {
        // Forget the entry whose last failure is oldest.
        let oldest = map
            .iter()
            .min_by_key(|(_, t)| t.back().copied().unwrap_or(0))
            .map(|(k, _)| k.clone());
        if let Some(k) = oldest {
            map.remove(&k);
        }
    }
    let times = map.entry(key.to_string()).or_default();
    times.push_back(now);
    // Never more than a few hundred per key, whatever the limits.
    if times.len() > 256 {
        times.pop_front();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_and_address_budgets() {
        let mut l = Limiter::new(Limits {
            per_address: 3,
            per_account: 2,
            window: 100,
            remember: 10,
        });
        assert_eq!(l.check("1.2.3.4", "ann", 0), None);
        l.failed("1.2.3.4", "ann", 0);
        l.failed("1.2.3.4", "ann", 10);
        // The account is locked for everyone, until the first failure ages out.
        assert_eq!(l.check("5.6.7.8", "ann", 20), Some(80));
        assert_eq!(l.check("5.6.7.8", "ann", 100), None);
        // The address has one failure left for other accounts.
        assert_eq!(l.check("1.2.3.4", "bob", 20), None);
        l.failed("1.2.3.4", "bob", 20);
        assert_eq!(l.check("1.2.3.4", "cat", 21), Some(79));
        l.succeeded("bob");
        assert_eq!(
            l.check("1.2.3.4", "cat", 21),
            Some(79),
            "success does not clear the address"
        );
    }

    #[test]
    fn memory_is_capped() {
        let mut l = Limiter::new(Limits {
            remember: 3,
            ..Limits::default()
        });
        for i in 0..10 {
            l.failed(&format!("10.0.0.{i}"), "ann", i);
        }
        assert!(l.addresses.len() <= 3);
    }
}
