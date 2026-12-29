//! Settings, read once at start-up. Everything that is missing or wrong is reported together.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Environment {
    Development,
    Production,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmtpSecurity {
    /// Starts plain and switches to TLS, usually on port 587.
    StartTls,
    /// TLS from the first byte, usually on port 465.
    Tls,
    /// For a local test mailbox only.
    None,
}

#[derive(Clone)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    pub security: SmtpSecurity,
    pub username: Option<String>,
    pub password: Option<String>,
    pub from: String,
}

#[derive(Clone)]
pub struct Broker {
    /// For apps, `mqtt://` or `mqtts://`.
    pub url: String,
    /// For browsers, `ws://` or `wss://`.
    pub web_url: String,
    /// Only this server may reach it.
    pub api_url: String,
    pub api_token: String,
    pub token_secret: String,
}

/// Signing in with Google. Left out when there are no keys for it.
#[derive(Clone)]
pub struct Google {
    pub client_id: String,
    pub client_secret: String,
    /// Google sends people back to `/google/callback` there.
    pub website_url: String,
    pub auth_url: String,
    pub token_url: String,
}

/// Signing in with GitHub. Left out when there are no keys for it.
#[derive(Clone)]
pub struct GitHub {
    pub client_id: String,
    pub client_secret: String,
    /// GitHub sends people back to `/github/callback` there.
    pub website_url: String,
    pub auth_url: String,
    pub token_url: String,
    pub api_url: String,
}

/// S3-compatible storage for files. Left out when nothing is set, and then nobody can add files.
#[derive(Clone)]
pub struct Storage {
    /// Devices and browsers use this address too.
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    /// In bytes.
    pub largest_file: i64,
    /// In bytes, for all files of one workspace together.
    pub largest_workspace: i64,
}

#[derive(Clone)]
pub struct Config {
    pub environment: Environment,
    pub port: u16,
    pub database_url: String,
    pub redis_url: String,
    pub token_secret: String,
    pub broker: Broker,
    pub smtp: Option<Smtp>,
    pub google: Option<Google>,
    pub github: Option<GitHub>,
    pub storage: Option<Storage>,
    pub admin_bootstrap_email: Option<String>,
}

#[derive(Debug, thiserror::Error)]
#[error("Fix these settings and start again:\n  {}", .0.join("\n  "))]
pub struct ConfigError(Vec<String>);

const SHORTEST_SECRET: usize = 32;

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(find: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let mut settings = Settings {
            find: &find,
            problems: Vec::new(),
        };
        let environment = settings.choice(
            "ENVIRONMENT",
            Environment::Production,
            &[
                ("development", Environment::Development),
                ("production", Environment::Production),
            ],
        );
        let port = settings.port("PORT", 8080);
        let database_url = settings.required("DATABASE_URL");
        let redis_url = settings.required("REDIS_URL");
        let token_secret = settings.secret("TOKEN_SECRET");
        let broker = Broker {
            url: settings.address("BROKER_URL", &["mqtt://", "mqtts://"]),
            web_url: settings.address("BROKER_WEB_URL", &["ws://", "wss://"]),
            api_url: settings.address("BROKER_API_URL", &["http://"]),
            api_token: settings.secret("BROKER_API_TOKEN"),
            token_secret: settings.secret("BROKER_TOKEN_SECRET"),
        };
        if !token_secret.is_empty() && token_secret == broker.token_secret {
            settings
                .problems
                .push("BROKER_TOKEN_SECRET must differ from TOKEN_SECRET".into());
        }
        let smtp = settings.smtp(environment);
        let google = settings.google(environment);
        let github = settings.github(environment);
        let storage = settings.storage(environment);
        let admin_bootstrap_email = settings.optional("ADMIN_BOOTSTRAP_EMAIL").map(|e| e.to_lowercase());
        if !settings.problems.is_empty() {
            return Err(ConfigError(settings.problems));
        }
        Ok(Self {
            environment,
            port,
            database_url,
            redis_url,
            token_secret,
            broker,
            smtp,
            google,
            github,
            storage,
            admin_bootstrap_email,
        })
    }
}

/// Written by hand so that secrets can't reach a log by accident.
impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("environment", &self.environment)
            .field("port", &self.port)
            .field("smtp_host", &self.smtp.as_ref().map(|smtp| &smtp.host))
            .field("google", &self.google.is_some())
            .field("github", &self.github.is_some())
            .field("storage", &self.storage.is_some())
            .field("admin_bootstrap_email", &self.admin_bootstrap_email.is_some())
            .finish_non_exhaustive()
    }
}

struct Settings<'a> {
    find: &'a dyn Fn(&str) -> Option<String>,
    problems: Vec<String>,
}

impl Settings<'_> {
    fn optional(&self, name: &str) -> Option<String> {
        (self.find)(name)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    }

    fn required(&mut self, name: &str) -> String {
        self.optional(name).unwrap_or_else(|| {
            self.problems.push(format!("{name} is missing"));
            String::new()
        })
    }

    fn secret(&mut self, name: &str) -> String {
        let secret = self.required(name);
        if !secret.is_empty() && secret.len() < SHORTEST_SECRET {
            self.problems
                .push(format!("{name} needs at least {SHORTEST_SECRET} characters"));
        }
        secret
    }

    fn address(&mut self, name: &str, starts: &[&str]) -> String {
        let address = self.required(name);
        if !address.is_empty() && !starts.iter().any(|start| address.starts_with(start)) {
            self.problems
                .push(format!("{name} must start with {}", starts.join(" or ")));
        }
        address
    }

    fn port(&mut self, name: &str, default: u16) -> u16 {
        let Some(value) = self.optional(name) else {
            return default;
        };
        value.parse().unwrap_or_else(|_| {
            self.problems.push(format!("{name} must be a port number"));
            default
        })
    }

    fn choice<T: Copy>(&mut self, name: &str, default: T, options: &[(&str, T)]) -> T {
        let Some(value) = self.optional(name) else {
            return default;
        };
        if let Some((_, option)) = options.iter().find(|(label, _)| value.eq_ignore_ascii_case(label)) {
            return *option;
        }
        let labels: Vec<_> = options.iter().map(|(label, _)| *label).collect();
        self.problems
            .push(format!("{name} must be one of: {}", labels.join(", ")));
        default
    }

    fn smtp(&mut self, environment: Environment) -> Option<Smtp> {
        let security = self.choice(
            "SMTP_SECURITY",
            SmtpSecurity::StartTls,
            &[
                ("starttls", SmtpSecurity::StartTls),
                ("tls", SmtpSecurity::Tls),
                ("none", SmtpSecurity::None),
            ],
        );
        let usual_port = match security {
            SmtpSecurity::StartTls => 587,
            SmtpSecurity::Tls => 465,
            SmtpSecurity::None => 25,
        };
        let port = self.port("SMTP_PORT", usual_port);
        if environment == Environment::Development && self.optional("SMTP_HOST").is_none() {
            return None;
        }
        Some(Smtp {
            host: self.required("SMTP_HOST"),
            port,
            security,
            username: self.optional("SMTP_USERNAME"),
            password: self.optional("SMTP_PASSWORD"),
            from: self.required("MAIL_FROM"),
        })
    }
    fn google(&mut self, environment: Environment) -> Option<Google> {
        if self.optional("GOOGLE_CLIENT_ID").is_none() && self.optional("GOOGLE_CLIENT_SECRET").is_none() {
            return None;
        }
        let safe: &[&str] = match environment {
            Environment::Production => &["https://"],
            Environment::Development => &["https://", "http://localhost"],
        };
        let mut page = |name: &str, usual: &str| match (self.optional(name), environment) {
            (Some(address), Environment::Development) => address,
            (Some(_), Environment::Production) => {
                self.problems.push(format!("{name} is for development only"));
                usual.to_owned()
            }
            (None, _) => usual.to_owned(),
        };
        let auth_url = page("GOOGLE_AUTH_URL", "https://accounts.google.com/o/oauth2/v2/auth");
        let token_url = page("GOOGLE_TOKEN_URL", "https://oauth2.googleapis.com/token");
        Some(Google {
            client_id: self.required("GOOGLE_CLIENT_ID"),
            client_secret: self.required("GOOGLE_CLIENT_SECRET"),
            website_url: self.address("WEBSITE_URL", safe).trim_end_matches('/').to_owned(),
            auth_url,
            token_url,
        })
    }

    fn github(&mut self, environment: Environment) -> Option<GitHub> {
        if self.optional("GITHUB_CLIENT_ID").is_none() && self.optional("GITHUB_CLIENT_SECRET").is_none() {
            return None;
        }
        let safe: &[&str] = match environment {
            Environment::Production => &["https://"],
            Environment::Development => &["https://", "http://localhost"],
        };
        let mut page = |name: &str, usual: &str| match (self.optional(name), environment) {
            (Some(address), Environment::Development) => address,
            (Some(_), Environment::Production) => {
                self.problems.push(format!("{name} is for development only"));
                usual.to_owned()
            }
            (None, _) => usual.to_owned(),
        };
        let auth_url = page("GITHUB_AUTH_URL", "https://github.com/login/oauth/authorize");
        let token_url = page("GITHUB_TOKEN_URL", "https://github.com/login/oauth/access_token");
        let api_url = page("GITHUB_API_URL", "https://api.github.com");
        Some(GitHub {
            client_id: self.required("GITHUB_CLIENT_ID"),
            client_secret: self.required("GITHUB_CLIENT_SECRET"),
            website_url: self.address("WEBSITE_URL", safe).trim_end_matches('/').to_owned(),
            auth_url,
            token_url,
            api_url: api_url.trim_end_matches('/').to_owned(),
        })
    }

    fn storage(&mut self, environment: Environment) -> Option<Storage> {
        let names = ["S3_ENDPOINT", "S3_BUCKET", "S3_ACCESS_KEY", "S3_SECRET_KEY"];
        if names.iter().all(|name| self.optional(name).is_none()) {
            return None;
        }
        let safe: &[&str] = match environment {
            Environment::Production => &["https://"],
            Environment::Development => &["https://", "http://"],
        };
        Some(Storage {
            endpoint: self.address("S3_ENDPOINT", safe),
            region: self.optional("S3_REGION").unwrap_or_else(|| "auto".into()),
            bucket: self.required("S3_BUCKET"),
            access_key: self.required("S3_ACCESS_KEY"),
            secret_key: self.required("S3_SECRET_KEY"),
            largest_file: self.megabytes("FILES_LARGEST_MB", 50),
            largest_workspace: self.megabytes("FILES_WORKSPACE_MB", 1024),
        })
    }

    fn megabytes(&mut self, name: &str, default: u32) -> i64 {
        let written = self.optional(name);
        let number = written.map_or(Ok(default), |value| value.parse::<u32>());
        if !matches!(number, Ok(1..)) {
            self.problems.push(format!("{name} must be a number of megabytes"));
        }
        i64::from(number.unwrap_or(default)) * 1024 * 1024
    }
}
