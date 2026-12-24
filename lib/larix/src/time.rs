// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use core::time::Duration;

use crate::interface::{self, TIME_FOREVER};

fn nanoseconds(time: Duration) -> u64 {
    u64::try_from(time.as_nanos()).unwrap_or(TIME_FOREVER)
}

/// A time limit as the kernel expects it.
pub(crate) fn limit(limit: Option<Duration>) -> u64 {
    limit.map_or(TIME_FOREVER, nanoseconds)
}

/// Waits for at least this time.
pub fn sleep(time: Duration) {
    interface::sleep(nanoseconds(time));
}

/// The time since the start of the system.
pub fn now() -> Duration {
    Duration::from_nanos(interface::time())
}
