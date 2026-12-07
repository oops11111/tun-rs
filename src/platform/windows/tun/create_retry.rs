// Addition notice (Nextfo fork; notice added 2026-12-07): this new bounded retry
// policy and fake tests support only CreateAdapter name-conflict retries.
// At most three calls and two waits; no adapter enumeration or open fallback.
// See NEXTFO-MODIFICATIONS.md; no copyright owner is assigned by this notice.

//! Bounded retry policy for the CreateAdapter call only, not device setup.
use std::{io, time::Duration};

pub(super) fn create_with_retry<T>(
    mut create: impl FnMut() -> io::Result<T>,
    mut wait: impl FnMut(Duration),
    name_conflict_code: i32,
) -> io::Result<T> {
    for delay in [250, 500] {
        match create() {
            Ok(value) => return Ok(value),
            Err(error) if error.raw_os_error() == Some(name_conflict_code) => {
                wait(Duration::from_millis(delay));
            }
            Err(error) => return Err(error),
        }
    }
    create()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    // Synthetic code supplied to the policy; production uses Win32's constant.
    const CONFLICT: i32 = 183;

    #[test]
    fn repeated_conflict_stops_after_three_calls_and_two_waits() {
        let events = RefCell::new(Vec::new());
        let result = create_with_retry::<()>(
            || {
                events.borrow_mut().push(0);
                Err(io::Error::from_raw_os_error(CONFLICT))
            },
            |delay| events.borrow_mut().push(delay.as_millis()),
            CONFLICT,
        );
        assert_eq!(events.into_inner(), [0, 250, 0, 500, 0]);
        assert_eq!(result.unwrap_err().raw_os_error(), Some(CONFLICT));
    }

    #[test]
    fn other_error_returns_immediately_without_wait() {
        for code in [5, 2, 87] {
            let mut calls = 0;
            let error = create_with_retry::<()>(
                || {
                    calls += 1;
                    Err(io::Error::from_raw_os_error(code))
                },
                |_| panic!("must not wait"),
                CONFLICT,
            )
            .unwrap_err();
            assert_eq!(calls, 1);
            assert_eq!(error.raw_os_error(), Some(code));
        }
    }

    #[test]
    fn success_on_any_attempt_does_not_call_again() {
        for success_on in 1..=3 {
            let mut calls = 0;
            let mut waits = Vec::new();
            let value = create_with_retry(
                || {
                    calls += 1;
                    if calls == success_on {
                        Ok(42)
                    } else {
                        Err(io::Error::from_raw_os_error(CONFLICT))
                    }
                },
                |delay| waits.push(delay.as_millis()),
                CONFLICT,
            )
            .unwrap();
            assert_eq!(value, 42);
            assert_eq!(calls, success_on);
            assert_eq!(waits, [250, 500][..success_on - 1]);
        }
    }

    #[test]
    fn a_later_nonconflict_returns_that_error() {
        let mut calls = 0;
        let mut waits = 0;
        let result = create_with_retry::<()>(
            || {
                calls += 1;
                Err(io::Error::from_raw_os_error(if calls == 1 {
                    CONFLICT
                } else {
                    5
                }))
            },
            |_| waits += 1,
            CONFLICT,
        );
        assert_eq!(result.unwrap_err().raw_os_error(), Some(5));
        assert_eq!((calls, waits), (2, 1));
    }
}
