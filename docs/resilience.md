---
title: Resilience
weight: 5
---

Every API request goes through one layer with the same rules as the PHP and Go packages.

## Reads

Up to `read_attempts` attempts (default 2, clamped to 1-3):

- Connection errors are retried after `250 ms x attempt`.
- HTTP 429 and 5xx are retried only when `Retry-After` is absent or at most 2 seconds, sleeping the `Retry-After` value (default 1 second).
- A longer `Retry-After` is returned in `Error::retry_after()` and never slept. `Retry-After` accepts seconds or an RFC 7231 HTTP date, measured against the injected clock.
- A 401 (or a GraphQL `UNAUTHENTICATED`/`UNAUTHORIZED` error) invalidates that exact access token and refreshes **once**; a second rejection fails with `authentication`.
- Redirects from the API are not followed (a 3xx is an `upstream` error).
- HTTP 400 on `/graphql` (a validation error) is reason `graphql` and is not retried.

## Writes

**Writes are never replayed.** A basket or favourite-list change gets exactly one attempt: no retry on connection loss, 5xx or a rejected token. A 401 on a write invalidates the token and fails; only the next explicit call refreshes. `outcome_unknown()` is `true` for a write that failed on connection loss, 5xx, a malformed response or an unconfirmed mutation (`mutation_rejected`). A failure while obtaining a token happens before the write is sent and never sets it.

## Timeouts

`timeout` (20 s) and `connect_timeout` (5 s) apply to API requests and, as `max-time` and `connect-timeout`, to website requests.

## Website fetches

`WebsiteClient` retries with the read policy around the fetcher: transient failures (which `CurlImpersonateFetcher` reports for curl exit codes 6, 7, 18, 28, 35, 52, 55, 56, 92) after `250 ms x attempt`, and HTTP 429/5xx under the same `Retry-After` rule. All hops and retries of one `page()` call share one private cookie jar that is deleted afterwards.

## Errors

| Reason | Meaning |
|---|---|
| `authentication` | HTTP 401, a GraphQL authentication error, or a profile that is not connected |
| `access_denied` | HTTP 403, or an access challenge on a website page |
| `not_found` | HTTP 404, an unknown product, recipe, store or category (`data: null`), a missing favourite list |
| `rate_limited` | HTTP 429 (see `retry_after`) |
| `upstream` | Any other non-2xx status, including redirects |
| `connection` | The API could not be reached |
| `transport` | `curl-impersonate` failed |
| `invalid_response` | Malformed upstream data (wrong type, missing field, not JSON). For writes `outcome_unknown` is set |
| `graphql` | A non-empty GraphQL `errors` array (no partial data is returned), or an HTTP 400 validation error |
| `mutation_rejected` | AH did not confirm a basket or favourite-list change |
| `token_storage` | The token store is unreadable or unwritable |
| `token_busy` | Another operation for the same profile (or another checked cart change) is already running |
| `redirect` | A website page redirected too often |
| `order_protected` | A checked basket change was refused because the basket belongs to an order |
| `invalid_argument` | Invalid caller input, returned before any I/O |
| `configuration` | Invalid `Config`, returned when the client is built |

Messages are fixed English strings. They never contain response bodies, headers, tokens or URLs with secrets, and errors are never chained to HTTP client errors (which embed the request).

## Sleeping

All sleeping goes through the `Clock` trait. Tests use `testing::FakeClock` and assert exact sleep sequences ([Testing](testing.md)).
