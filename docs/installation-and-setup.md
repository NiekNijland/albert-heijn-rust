---
title: Installation and setup
weight: 2
---

Requires Rust 1.89 or newer. The crate is not published on crates.io; depend on it from GitHub:

```toml
[dependencies]
albert-heijn = { git = "https://github.com/NiekNijland/albert-heijn-rust", tag = "v0.1.0" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

Dependencies: `reqwest` (rustls) for HTTP, `tokio`, `serde_json` (with `preserve_order`), `scraper` for the website parser and `time`.

## Building a client

```rust,no_run
use std::time::Duration;

use albert_heijn::{AlbertHeijn, Config};

# fn run() -> Result<(), albert_heijn::Error> {
let ah = AlbertHeijn::with_config(
    Config::new()
        .with_timeout(Duration::from_secs(20))
        .with_connect_timeout(Duration::from_secs(5))
        .with_read_attempts(2),
)?;
# Ok(())
# }
```

| Option | Default | Meaning |
|---|---|---|
| `with_client_id` | `appie-ios` | OAuth client id of the AH app |
| `with_user_agent` | `Appie/9.28` | `User-Agent` of API requests |
| `with_timeout` | 20 s | Whole request (API and website) |
| `with_connect_timeout` | 5 s | Connect timeout |
| `with_read_attempts` | 2 | Attempts for reads, clamped to 1-3. Writes always get one |
| `with_base_url` | `https://api.ah.nl` | API base URL (for tests and proxies); http or https origin, no credentials |
| `with_curl_binary` | `curl-impersonate` | Executable used for website pages |
| `with_browser_profile` | `chrome142` | Passed as `--impersonate` |
| `with_proxy` | none | Proxy URL for website requests only |

Invalid values fail when the client is built with reason `configuration`. To inject your own transport, website fetcher, token store or clock use the builder:

```rust,no_run
use std::sync::Arc;

use albert_heijn::AlbertHeijn;
use albert_heijn::auth::FileTokenStore;

# fn run() -> Result<(), albert_heijn::Error> {
let ah = AlbertHeijn::builder()
    .token_store(Arc::new(FileTokenStore::new("var/ah-tokens", "appie-ios")))
    .build()?;
# Ok(())
# }
```

## HTTP transport

`ReqwestTransport` is the default: no redirects, a 16 MiB body cap and errors without URLs. Implement `Transport::send(HttpRequest) -> BoxFuture<Result<HttpResponse, TransportError>>` for another client. It must perform exactly one exchange, not follow redirects or retry, return error statuses as responses and fail with a `TransportError` (without URLs or secrets in the message) when no response arrived.

## Token stores

| Store | Use |
|---|---|
| `MemoryTokenStore` | Default. Tokens live as long as the process |
| `FileTokenStore::new(directory, client_id)` | One JSON file per profile, named `sha256("client_id:profile").json`. The directory is created `0700`, files are `0600` and replaced atomically (temp file and rename) |

Pass the same client id to the store and to `Config`. A corrupt value fails with reason `token_storage`.

### Encrypting tokens

Encryption at rest is the consumer's job; the crate never logs or prints tokens. Implement `TokenStore` as a decorator that transforms the secrets before they reach an inner store. The documentation of `TokenStore` contains a complete, compiled example (`albert_heijn::auth::TokenStore`). Keep the key outside the repository and the token directory. Losing the key requires reconnecting every profile.

### Sharing a store between processes

Refresh tokens rotate: every refresh invalidates the previous one. Exactly one process must own a profile's refresh token. If several processes share a store anyway, return a `Locker` from `TokenStore::locker()`: `lock(profile)` returns a `LockRelease` guard, and the crate holds it around every token acquisition, refresh, invalidation and logout of that profile. Cross-process locking is otherwise out of scope.

## Website pages (`curl-impersonate`)

`website()` fetches pages with [curl-impersonate](https://github.com/lwthiker/curl-impersonate) because AH's website rejects plain HTTP clients. Install a build and point `with_curl_binary` at it. The curl configuration (URL, timeouts, cookie jar, proxy credentials) is sent on stdin (`--config -`), never in the argument list, and proxy environment variables are cleared for the child process.

This part is best effort: AH currently answers 403 to most website requests, in which case the call fails with reason `access_denied`. Recipes and categories do not need it: they use the API. Provide your own `WebsiteFetcher` if you have another way to fetch pages.
