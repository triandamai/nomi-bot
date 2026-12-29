use std::time::Duration;

use foundation_core::{AppError, Limiter};
use foundation_test_support::{redis, redis_that_is_down};

const WINDOW: Duration = Duration::from_millis(400);

#[tokio::test]
async fn call_four_of_three_waits_for_the_window() {
    let limiter = Limiter::new(redis());
    for _ in 0..3 {
        limiter.hit("codes", 3, WINDOW).await.unwrap();
    }
    let Err(AppError::Limited { retry_after }) = limiter.hit("codes", 3, WINDOW).await else {
        panic!("the fourth call was allowed");
    };
    assert!(retry_after > Duration::ZERO && retry_after <= WINDOW);
    limiter.hit("another key", 3, WINDOW).await.unwrap();

    tokio::time::sleep(WINDOW).await;
    limiter.hit("codes", 3, WINDOW).await.unwrap();
}

#[tokio::test]
async fn calls_at_the_same_moment_are_all_counted() {
    let limiter = Limiter::new(redis());
    let calls = (0..20).map(|_| {
        let limiter = limiter.clone();
        tokio::spawn(async move { limiter.hit("busy", 3, Duration::from_secs(30)).await.is_ok() })
    });
    let mut allowed = 0;
    for call in calls.collect::<Vec<_>>() {
        allowed += usize::from(call.await.unwrap());
    }
    assert_eq!(allowed, 3);
}

#[tokio::test]
async fn without_redis_it_asks_to_try_again_quickly() {
    let limiter = Limiter::new(redis_that_is_down());
    let started = std::time::Instant::now();
    assert!(matches!(limiter.hit("codes", 3, WINDOW).await, Err(AppError::TryAgain)));
    assert!(started.elapsed() < Duration::from_secs(3));
}
