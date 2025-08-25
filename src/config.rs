use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub api_bind: String,
    pub healthcheck_interval_secs: u64,
    pub healthcheck_batch: i64,
    pub healthcheck_timeout_secs: u64,
    pub healthcheck_fail_threshold: i32,
}

impl Config {
    pub fn from_env() -> Self {
        dotenvy::dotenv().ok();
        Self {
            database_url: env::var("DATABASE_URL").expect("DATABASE_URL is required"),
            api_bind: env::var("API_BIND").unwrap_or_else(|_| "0.0.0.0:8080".to_string()),
            healthcheck_interval_secs: env::var("HEALTHCHECK_INTERVAL_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(30),
            healthcheck_batch: env::var("HEALTHCHECK_BATCH").ok().and_then(|v| v.parse().ok()).unwrap_or(50),
            healthcheck_timeout_secs: env::var("HEALTHCHECK_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(5),
            healthcheck_fail_threshold: env::var("HEALTHCHECK_FAIL_THRESHOLD").ok().and_then(|v| v.parse().ok()).unwrap_or(3),
        }
    }
}
