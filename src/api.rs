//! The request pipeline: path allow-list, retries, error mapping, token handling.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value};

use crate::auth::{Authentication, Profile};
use crate::config::Config;
use crate::data::TokenSet;
use crate::error::{Error, Reason, Result};
use crate::json;
use crate::support::{Clock, HttpRequest, Method, Transport, parse_retry_after};

/// One logical request: what to send and whether it is a read (`safe`) or a write.
pub(crate) struct Call<'a> {
    pub(crate) method: Method,
    pub(crate) path: &'a str,
    pub(crate) payload: &'a Payload,
    pub(crate) safe: bool,
}

pub(crate) enum Payload {
    Query(Vec<(&'static str, String)>),
    Json(Value),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Read,
    Lookup,
    Write,
}

/// Sends single API requests with the retry policy of reads and the never-replay policy of
/// writes. Knows nothing about tokens; callers supply the bearer.
pub(crate) struct HttpApi {
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
    config: Config,
}

impl HttpApi {
    pub(crate) fn new(
        transport: Arc<dyn Transport>,
        clock: Arc<dyn Clock>,
        config: Config,
    ) -> Self {
        Self {
            transport,
            clock,
            config,
        }
    }

    pub(crate) fn clock(&self) -> &dyn Clock {
        self.clock.as_ref()
    }

    pub(crate) fn config(&self) -> &Config {
        &self.config
    }

    fn request(&self, call: &Call<'_>, token: Option<&str>) -> HttpRequest {
        let mut url = format!("{}{}", self.config.base_url(), call.path);
        let mut body = None;
        match call.payload {
            Payload::Query(pairs) if !pairs.is_empty() => {
                let query: Vec<String> = pairs
                    .iter()
                    .map(|(k, v)| format!("{}={}", json::rfc3986(k), json::rfc3986(v)))
                    .collect();
                url.push('?');
                url.push_str(&query.join("&"));
            }
            Payload::Query(_) => {}
            Payload::Json(value) => body = Some(value.to_string()),
        }
        let mut headers = vec![
            ("Accept".to_owned(), "application/json".to_owned()),
            ("Content-Type".to_owned(), "application/json".to_owned()),
            ("User-Agent".to_owned(), self.config.user_agent().to_owned()),
            ("x-application".to_owned(), "AHWEBSHOP".to_owned()),
        ];
        if let Some(token) = token {
            headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
        }

        HttpRequest {
            method: call.method,
            url,
            headers,
            body,
        }
    }

    /// Sends one logical request. `safe` requests (reads) may be retried; writes never are.
    pub(crate) async fn send(&self, call: &Call<'_>, token: Option<&str>) -> Result<Value> {
        if !allowed_path(call.path) {
            return Err(Error::invalid_argument(
                "Only AH API endpoint paths are accepted.",
            ));
        }
        let attempts = if call.safe { self.config.attempts() } else { 1 };

        for attempt in 1..=attempts {
            let Ok(response) = self.transport.send(self.request(call, token)).await else {
                self.pause_after_connection_error(attempt, attempts, call.safe)
                    .await?;
                continue;
            };
            let status = response.status;
            let retry_after = response
                .header("Retry-After")
                .and_then(|h| parse_retry_after(h, self.clock.now()));
            if (status >= 500 || status == 429)
                && attempt < attempts
                && retry_after.is_none_or(|seconds| seconds <= 2)
            {
                self.clock
                    .sleep(Duration::from_secs(retry_after.unwrap_or(1)))
                    .await;
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(status_error(status, retry_after, call));
            }

            return parse_body(status, &response.body, call.safe);
        }

        Err(Error::malformed(false))
    }

    async fn pause_after_connection_error(
        &self,
        attempt: u32,
        attempts: u32,
        safe: bool,
    ) -> Result<()> {
        if attempt >= attempts {
            return Err(Error::new(
                Reason::Connection,
                "Cannot reach AH. Check connectivity before trying again.",
            )
            .with_outcome_unknown(!safe));
        }
        self.clock
            .sleep(Duration::from_millis(250 * u64::from(attempt)))
            .await;

        Ok(())
    }
}

fn parse_body(status: u16, body: &str, safe: bool) -> Result<Value> {
    if status == 204 {
        return Ok(Value::Object(Map::new()));
    }

    match serde_json::from_str::<Value>(body) {
        Ok(data @ (Value::Object(_) | Value::Array(_))) => Ok(data),
        _ => Err(
            Error::new(Reason::InvalidResponse, "AH returned a non-JSON response.")
                .with_status(status)
                .with_outcome_unknown(!safe),
        ),
    }
}

fn status_error(status: u16, retry_after: Option<u64>, call: &Call<'_>) -> Error {
    let safe = call.safe;
    let reason = match status {
        400 if call.path == "/graphql" => Reason::Graphql,
        401 => Reason::Authentication,
        403 => Reason::AccessDenied,
        404 => Reason::NotFound,
        429 => Reason::RateLimited,
        _ => Reason::Upstream,
    };

    Error::new(reason, format!("AH request failed (HTTP {status})."))
        .with_status(status)
        .with_retry_after(retry_after)
        .with_outcome_unknown(!safe && status >= 500)
}

fn allowed_path(path: &str) -> bool {
    let tail = path
        .strip_prefix("/mobile-auth/")
        .or_else(|| path.strip_prefix("/mobile-services/"))
        .or_else(|| (path == "/graphql").then_some(""));

    tail.is_some_and(|rest| {
        rest.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'.' | b'-'))
    })
}

/// Authenticated API access for one profile: token handling around [`HttpApi`], GraphQL error
/// mapping and the refresh-once rule.
pub(crate) struct ApiClient {
    authentication: Arc<Authentication>,
    http: Arc<HttpApi>,
    profile: Profile,
}

impl ApiClient {
    pub(crate) const fn new(
        authentication: Arc<Authentication>,
        http: Arc<HttpApi>,
        profile: Profile,
    ) -> Self {
        Self {
            authentication,
            http,
            profile,
        }
    }

    pub(crate) fn clock(&self) -> &dyn Clock {
        self.http.clock()
    }

    pub(crate) async fn get(
        &self,
        path: &str,
        parameters: Vec<(&'static str, String)>,
        member: bool,
    ) -> Result<Value> {
        let payload = Payload::Query(parameters);

        self.request(
            &Call {
                method: Method::Get,
                path,
                payload: &payload,
                safe: true,
            },
            member,
        )
        .await
    }

    pub(crate) async fn query(&self, query: &str, variables: Value, member: bool) -> Result<Value> {
        self.graphql(query, variables, member, Kind::Read).await
    }

    /// A read of one object by id: `data: null` (also with the redacted resolver error AH
    /// sends for unknown ids) is returned as `Value::Null` so that callers report `not_found`.
    pub(crate) async fn lookup(&self, query: &str, variables: Value) -> Result<Value> {
        self.graphql(query, variables, false, Kind::Lookup).await
    }

    pub(crate) async fn mutation(&self, query: &str, variables: Value) -> Result<Value> {
        self.graphql(query, variables, true, Kind::Write).await
    }

    async fn graphql(
        &self,
        query: &str,
        variables: Value,
        member: bool,
        kind: Kind,
    ) -> Result<Value> {
        let safe = kind != Kind::Write;
        let variables = if variables.as_object().is_some_and(Map::is_empty) || variables.is_null() {
            Value::Object(Map::new())
        } else {
            variables
        };
        let mut body = Map::new();
        body.insert("query".to_owned(), Value::String(query.to_owned()));
        body.insert("variables".to_owned(), variables);
        let payload = Payload::Json(Value::Object(body));
        let response = self
            .request(
                &Call {
                    method: Method::Post,
                    path: "/graphql",
                    payload: &payload,
                    safe,
                },
                member,
            )
            .await?;

        let null_data = response.get("data").is_none_or(Value::is_null);
        if let Some(errors) = json::field(&response, "errors").filter(|e| !is_empty_container(e)) {
            let codes = error_codes(errors, !safe)?;
            let auth = codes
                .iter()
                .any(|c| matches!(c.as_str(), "UNAUTHENTICATED" | "UNAUTHORIZED" | "FORBIDDEN"));
            if kind == Kind::Lookup && null_data && !auth {
                return Ok(Value::Null);
            }
            let (reason, message) = if auth {
                (
                    Reason::Authentication,
                    "AH requires a valid account session.",
                )
            } else {
                (
                    Reason::Graphql,
                    "AH rejected the GraphQL operation; no partial data is returned.",
                )
            };

            return Err(Error::new(reason, message).with_outcome_unknown(!safe));
        }

        if kind == Kind::Lookup && null_data {
            return Ok(Value::Null);
        }
        json::object(json::field(&response, "data"), !safe)?;

        Ok(response.get("data").cloned().unwrap_or(Value::Null))
    }

    async fn token(&self, member: bool) -> Result<TokenSet> {
        self.authentication
            .token(&self.profile, member)
            .await
            .map_err(|e| e.with_outcome_unknown(false))
    }

    async fn request(&self, call: &Call<'_>, member: bool) -> Result<Value> {
        let mut token = self.token(member).await?;
        for attempt in 0..2 {
            let outcome = self.http.send(call, Some(token.access_token())).await;
            let rejected = match &outcome {
                Err(error) => error.status() == Some(401),
                Ok(response) => {
                    call.path == "/graphql" && has_auth_rejection(response, !call.safe)?
                }
            };
            if !rejected {
                return outcome;
            }
            self.authentication
                .invalidate(&self.profile, token.access_token())
                .await?;
            if !call.safe || attempt == 1 {
                return outcome;
            }
            token = self.token(member).await?;
        }

        Err(Error::malformed(false))
    }
}

fn is_empty_container(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

fn has_auth_rejection(response: &Value, outcome_unknown: bool) -> Result<bool> {
    let Some(errors) = json::field(response, "errors") else {
        return Ok(false);
    };
    if is_empty_container(errors) {
        return Ok(false);
    }

    Ok(error_codes(errors, outcome_unknown)?
        .iter()
        .any(|c| matches!(c.as_str(), "UNAUTHENTICATED" | "UNAUTHORIZED")))
}

fn error_codes(errors: &Value, outcome_unknown: bool) -> Result<Vec<String>> {
    let malformed = || Error::malformed(outcome_unknown);
    let list = errors.as_array().ok_or_else(malformed)?;

    list.iter()
        .map(|error| {
            let error = error.as_object().ok_or_else(malformed)?;
            let code = match error.get("extensions").filter(|e| !e.is_null()) {
                None => None,
                Some(extensions) => extensions
                    .as_object()
                    .ok_or_else(malformed)?
                    .get("code")
                    .filter(|c| !c.is_null()),
            };

            code.map_or_else(
                || Ok("UNKNOWN".to_owned()),
                |code| code.as_str().map(str::to_owned).ok_or_else(malformed),
            )
        })
        .collect()
}
