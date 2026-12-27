# Platform

The generic Rust crates every API shares, and the one outbox relay they all run. Nothing here knows about a specific API.

| Crate | Role |
|---|---|
| `platform-config` | `config!`, the shared request `Error`, `serve` (gRPC), `serve_https`, `JsonBody`, `BearerToken`, and `upstreams!` with its sealed gRPC channel. Feature `email`: `parse_email`, and `Mailer`, which sends through core's email service. Feature `auth`: `Authenticate`, the middleware that checks a call's token, and `Account`. Feature `attempts`: `Attempts`, which limits an action per subject in Redis |
| `platform-macros` | `#[route]`, `resources!`, `#[grpc]` and `#[proxmox]` |
| `platform-security` | TLS material, `PayloadCipher` and `GrpcSeal`. Feature `auth`: `PasswordHasher`, `TokenSigner`, `TokenVerifier`, `Identity`, `SecretToken`. Every token is encrypted. Feature `database`: `DataKey` and `Tls::postgres` |
| `platform-database` | `Database`: signs every row it writes and checks every row it reads, for any SeaORM model. Opens transactions for one tenant, or by a keyed index when the tenant is not known yet |
| `platform-outbox` | The outbox stream contract and `SealedCache` |
| `platform-relay` | `Relay`, and the `outbox-relay` program |
| `platform-proxmox` | The Proxmox transport |

## The outbox relay image

Each API runs `ghcr.io/vrylyth/outbox-relay:<tag>` with its own settings, certificates, Redis and Kafka. No API keeps relay code.

Settings: `REDIS_URL`, `KAFKA_BROKERS`, `KAFKA_REPLICATION_FACTOR`, `CONSUMER_NAME`, `TLS__CA`, `TLS__CERT`, `TLS__KEY`, `RUST_LOG`.

## Knowing who is calling

A core service that holds `TOKEN_SECRET` turns on `platform-config`'s `auth` feature and wraps its server:

```rust
TenantsServiceServer::with_interceptor(tenants, Authenticate::new(verifier, secret))
```

A `#[grpc]` method then names the caller it accepts before its request. A call without one is refused before the method runs:

```rust
pub async fn list_tenants(&self, Account(account): Account, request: ListTenantsRequest)
```

| Parameter | Accepts |
|---|---|
| `Account` | an account's own token |
| `Identity` | any valid token, an organization's too |
| `BearerToken` | any token, unchecked, to pass on with `token.with(message)` |

**A method with none of these is open to every caller.**

## Sending an email

A service inside core turns on `platform-config`'s `email` feature:

```rust
use platform_config::{Mailer, email::{Email, Verification}};

let mailer = Mailer::connect(&config.email_url, &config.tls, &config.payload_key)?;
mailer.send("ada@example.com", Email::Verification(Verification { link, valid_hours: 24 }));
```

`send` returns at once. A failure is logged and not retried.

## Releasing

The `email` feature uses [Vrylyth/protos](https://github.com/Vrylyth/protos), so release that first and update its tag here.

Push to `main`, then push a new tag such as `v0.2.0`. CI builds the relay image for each tag. Never move an existing tag. The tests need Docker.

This repository is public. Nothing secret may be committed here.
