use std::sync::LazyLock;

use argon2::password_hash::phc::PasswordHash;
use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use foundation_core::AppError;
use tokio::sync::Semaphore;

const SHORTEST: usize = 10;
const LONGEST: usize = 200;

/// Each hash takes 19 MiB and a whole processor core for a moment, so only as many run together
/// as there are cores. The rest wait their turn.
static TURNS: LazyLock<Semaphore> =
    LazyLock::new(|| Semaphore::new(std::thread::available_parallelism().map_or(2, |cores| cores.get())));

/// Compared against when there is no account, so that takes as long as a wrong password.
static NOBODYS: LazyLock<String> = LazyLock::new(|| make("nobody's password").expect("a hash"));

pub fn check(password: &str) -> Result<(), AppError> {
    match password.chars().count() {
        ..SHORTEST => Err(AppError::invalid("password_too_short", "password")),
        SHORTEST..=LONGEST => Ok(()),
        _ => Err(AppError::invalid("password_too_long", "password")),
    }
}

fn make(password: &str) -> Result<String, argon2::password_hash::Error> {
    let hash: PasswordHash = Argon2::default().hash_password(password.as_bytes())?;
    Ok(hash.to_string())
}

fn matches(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|hash| Argon2::default().verify_password(password.as_bytes(), &hash).is_ok())
}

async fn in_turn<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, AppError> {
    let _turn = TURNS
        .acquire()
        .await
        .map_err(|error| AppError::Internal(error.into()))?;
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| AppError::Internal(error.into()))
}

pub async fn hash(password: &str) -> Result<String, AppError> {
    let password = password.to_owned();
    in_turn(move || make(&password))
        .await?
        .map_err(|error| AppError::Internal(anyhow::anyhow!("a password couldn't be hashed: {error}")))
}

/// Takes the same time whether or not there is a hash to compare with.
pub async fn verify(password: &str, hash: Option<String>) -> Result<bool, AppError> {
    let password = password.to_owned();
    in_turn(move || match hash {
        Some(hash) => matches(&password, &hash),
        None => {
            matches(&password, &NOBODYS);
            false
        }
    })
    .await
}
