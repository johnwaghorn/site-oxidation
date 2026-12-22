use axum_extra::extract::cookie::Key;
use password_auth::{generate_hash, verify_password};
use sqlx::SqlitePool;

use super::{AuthError, Credentials, queries};
use crate::models::user::User;
use crate::security::password_hashing::{PasswordHashingError, PasswordHashingLimiter};

#[derive(Clone)]
pub struct Authenticator {
    pub(super) pool: SqlitePool,
    dummy_password_hash: String,
    hashing_limiter: PasswordHashingLimiter,
    pub(super) key: Key,
    pub(super) cookie_secure: bool,
}

impl Authenticator {
    pub fn new(
        pool: SqlitePool,
        dummy_password_hash: String,
        key: Key,
        cookie_secure: bool,
    ) -> Self {
        Self {
            pool,
            dummy_password_hash,
            hashing_limiter: PasswordHashingLimiter::sized_for_this_machine(),
            key,
            cookie_secure,
        }
    }

    pub async fn authenticate(&self, creds: Credentials) -> Result<Option<User>, AuthError> {
        let user: Option<User> = sqlx::query_as(queries::SELECT_USER_BY_USERNAME)
            .bind(&creds.username)
            .fetch_optional(&self.pool)
            .await?;
        let password = creds.password;
        let dummy_hash = self.dummy_password_hash.clone();
        let verified_user = self
            .hashing_limiter
            .run(move || {
                let Some(user) = user.filter(|user| user.active) else {
                    mask_username_enumeration_timing(&password, &dummy_hash);
                    return None;
                };
                verify_password(&password, &user.password)
                    .is_ok()
                    .then_some(user)
            })
            .await?;
        Ok(verified_user)
    }

    pub async fn hash_password(&self, password: String) -> Result<String, PasswordHashingError> {
        self.hashing_limiter
            .run(move || generate_hash(&password))
            .await
    }

    pub async fn password_matches(
        &self,
        password: String,
        stored_hash: String,
    ) -> Result<bool, PasswordHashingError> {
        self.hashing_limiter
            .run(move || verify_password(&password, &stored_hash).is_ok())
            .await
    }
}

fn mask_username_enumeration_timing(password: &str, dummy_hash: &str) {
    let _ = verify_password(password, dummy_hash);
}
