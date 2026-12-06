# Pack a Buck — Solana hackathon prototype

Private review copy. Local execution only. No mainnet or devnet deployment is claimed.

## Three programs
- `launchpad/program`: card certificates, one-time card-to-coin locking, marketplace, pool-fee accounting and synthetic perpetual positions.
- `session-program`: one bounded authorization, delegated execution, operation counters, revocation and sponsored execution checks.
- `programs/predict`: daily predictions, equal-price cancellation, refunds, points, weekly ranking and four draw awards.

The coin name and artwork are derived from the source card. The token supply is 1,000,000,000. The configured pool fee is 1%; after the external pool share, the distributable portion is split 94% / 6%.

## What the recorded demo proves
The included programs run in a local Solana VM. The complete path covers collecting and opening cards, listing and buying back, exchanges, card-to-coin creation, swaps, commission accounting, opening and closing perpetual positions, five daily prediction rounds and five weekly claims. One local authorization is used across the flow.

## Simulation boundaries
The recording uses a disposable browser account. It is NOT a recording of Privy email verification or a live Solflare approval. External price observations and oracle/randomness proofs are synthetic fixtures. Local RPC execution is not devnet deployment. The existing Pack a Buck application and its balances are outside this repository.

The local gallery uses selected card artwork; ownership, units and awards in the walkthrough are fictional. No physical card is assigned or transferred by this demo.

## Build
Each program includes its Cargo manifest and lockfile. Use the Solana SBF toolchain compatible with the pinned dependencies. Build each manifest separately:

```sh
cargo build-sbf --manifest-path programs/predict/Cargo.toml
cargo build-sbf --manifest-path session-program/Cargo.toml
cargo build-sbf --manifest-path launchpad/program/Cargo.toml --features devnet-perps
```

The card program's bootstrap public authority belongs only to the disposable local build. No private key is included. Before any network release, replace it through an explicit deployment process, configure genuine oracle sources, review permissions and rerun all integration checks. Do not deploy this review bundle automatically.

## Excluded
Private keys, seed phrases, credentials, environment files, databases, wallet sessions, inventory provenance, user data and the existing application's code are excluded. No network action is executed by opening this source bundle.

Validation evidence and walkthrough videos are supplied separately after the local run completes.
