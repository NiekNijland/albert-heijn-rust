---
title: Login flow
weight: 4
---

The crate never handles your AH password. It connects an account with the one-time authorization code that AH's login page hands to its mobile app (the `appie://login-exit` redirect), and then keeps the rotating refresh token in a [token store](installation-and-setup.md#token-stores).

```rust,no_run
use std::sync::Arc;

use albert_heijn::AlbertHeijn;
use albert_heijn::auth::FileTokenStore;

# fn run() -> Result<(), albert_heijn::Error> {
let ah = AlbertHeijn::builder()
    .token_store(Arc::new(FileTokenStore::new("var/ah-tokens", "appie-ios")))
    .build()?;

println!("{}", ah.auth().login_url());
// https://login.ah.nl/login?client_id=appie-ios&response_type=code&redirect_uri=appie%3A%2F%2Flogin-exit
# Ok(())
# }
```

1. Open the printed URL in your regular Chrome browser. This is AH's mobile authorization page; being signed in to `www.ah.nl` alone does not connect the crate.
2. Sign in on `login.ah.nl`. If AH presents a verification challenge, complete it in the browser.
3. **The login button may keep spinning even after a successful login.** Desktop Chrome cannot open AH's `appie://` app link, so the page may never show a success screen.
4. In Chrome's menu, open **View > Developer > JavaScript Console**. Look for `Failed to launch 'appie://login-exit?code=...' because the scheme does not have a registered handler.` The `code` in that message means AH issued the authorization code; the missing app handler is expected on desktop.
5. Copy **only the value after `code=`**, without quotation marks or any following `&...` parameters, and pass it to `login()`:

```rust,no_run
# async fn run(ah: albert_heijn::AlbertHeijn, code: &str) -> Result<(), albert_heijn::Error> {
ah.auth().login("personal", code).await?; // exchanges the code and stores member tokens
ah.for_profile("personal")?.account().profile().await?; // checks that the profile works
# Ok(())
# }
```

Codes are short-lived and single-use. Do not paste them into chat, issue reports or command-line arguments (they end up in shell history and process listings). Read the code from a hidden prompt or an environment variable that you unset afterwards.

`login()` refuses a blank value and anything that contains `://` (a pasted URL instead of the code) with reason `invalid_argument`, before any request is sent. If the console has no callback message, login has not yet supplied a usable code; a spinner alone cannot distinguish verification waiting from a completed app redirect. As an alternative, open **Network**, enable **Preserve log** before signing in, and inspect the `appie://login-exit` redirect.

## Refresh token import

If you already have a refresh token issued for the configured AH client:

```rust,no_run
# async fn run(ah: albert_heijn::AlbertHeijn, refresh_token: &str) -> Result<(), albert_heijn::Error> {
ah.auth().import_refresh_token("personal", refresh_token).await?;
# Ok(())
# }
```

The token is exchanged immediately and the rotated token pair is stored.

## Profiles and logout

`login()` and `import_refresh_token()` take a profile name (`^[a-zA-Z0-9_-]{1,64}$`); `anonymous` is reserved for public browsing and refused. `logout(profile)` removes only that profile's stored credentials.

## Token lifecycle

- A usable token (`expires_at > now + 60`) is reused. Otherwise member profiles refresh with their refresh token (keeping the previous refresh token when AH does not send a new one) and the anonymous profile requests a new anonymous token.
- A failed refresh never downgrades a member profile to anonymous and never deletes its credentials.
- A member profile without an authenticated stored token fails with reason `authentication` ("This AH profile is not connected...").
- Refresh tokens rotate. **Exactly one process must own a profile's refresh token**, otherwise a rotation in one process invalidates the other's token. Acquisition, refresh and logout are serialised per profile inside the process (a 5 second wait, then `token_busy`); cross-process locking is out of scope unless your store implements `Locker`.
- Passwords and browser cookies are never imported. Losing the token store requires reconnecting.
