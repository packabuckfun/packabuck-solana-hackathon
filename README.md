# Pack a Buck — Solana hackathon review

[Interactive simulation](https://13-211-146-49.sslip.io/) · [Project video and walkthrough](https://13-211-146-49.sslip.io/review) · [Price calculation](price-feed/README.md)

Three Solana programs and an auditable daily price module. The programs run in the hosted LiteSVM simulation. No devnet or mainnet deployment is claimed. Balances, liquidity, price changes and awards in the demonstration are fictional.

## Built during this hackathon

**All Pack a Buck-specific Solana development in this submission was built during this hackathon.** This includes the three programs, the connected Solana prototype, scoped sessions and sponsor checks, executor and integration adapters, hosted simulation, and physical-card price collector and tests.

Our pre-existing assets were the Pack a Buck brand, physical-card inventory, photographs and opening footage, community, and Base test application. The registered-account snapshot refers to that earlier Base application, not Solana adoption. The existing Base application is separate from this submission.

We reuse Solana/Anchor/SPL tooling, LiteSVM, and Raydium, Metaplex and Switchboard components and local fixtures. Those dependencies are not original Pack a Buck work. Their inclusion does not imply endorsement or an active network integration.

## Read the source

| Component | Source |
| --- | --- |
| Certificates, marketplace, card-to-coin locking, fees and synthetic perpetuals | [Card program](launchpad/program/src/lib.rs) |
| Scoped authorization, delegated execution and sponsored-operation checks | [Session program](session-program/src/lib.rs) |
| Daily predictions, refunds, points and weekly awards | [Predict program](programs/predict/src/lib.rs) |
| Equal-weight average and evidence validation | [Price consensus](price-feed/service/price-consensus.mjs) |
| Automatic public-source collection | [Daily collector](price-feed/precios/daily_multisource.py) |
| Exact editions, source URLs and fixed rules | [Source configuration](price-feed/precios/daily-sources.json) |

## One card. One coin.

Creating a coin permanently locks the simulated certificate and removes physical redemption on that path. Its image and original name come from that card; an optional suffix distinguishes the launch. Supply is fixed at **1,000,000,000 tokens**.

The demonstration opens a pool by adding **10 fictional quote units** plus the launch's token liquidity. Those units are liquidity, not a card appraisal or an opening fee. Subsequent swaps change the pool price. The configured swap fee is 1%; after the external pool share, the distributable portion splits 94% to the configured beneficiary and 6% to Pack a Buck. The hosted UI exercises the owner-beneficiary mode; holder-distribution review remains pending.

A pool token price and the physical-card price used by Predict are separate references.

## Physical-card price reference

For each exact Thai MA6 edition, compare the lowest eligible active asking price from Cardstreet and TCG Thailand. Each independent marketplace gets equal weight:

`mean = (Cardstreet THB + TCG Thailand THB) / 2`

Edition, language, raw NM condition, currency, availability and observation window must match. Round half-up to THB cents. Missing sources make the result incomplete. If `(max - min) / rounded mean > 50%`, the result is disputed and cannot settle a round. Asking prices do not establish completed-sale volume.

The separate operational collector remains private because it retains original page evidence and its workflow intentionally requires a private repository. This public copy contains the actual calculation, collector, tests, source configuration and normalized examples, without raw HTML evidence. It does not schedule another collector. The existing schedule ends December 15, 2026 at 17:00 UTC; GitHub schedules can be delayed.

## Validation and boundaries

The hosted integration journey passed 73 unique participant operations, two isolated visitor accounts, 100 image checks and five sample awards. [Recorded validation evidence](validation/hosted-journey.json) is not an independent security audit. The integration server and private session state are not distributed here.

The hosted demo uses disposable browser identities. Privy email login, live Solflare approval, genuine oracle delivery, real liquidity and network deployment are outside this demonstration. The Base application, assigned cards and balances are untouched.

## Compile the three programs

Use a compatible Solana SBF toolchain and supplied Cargo lockfiles. These commands compile only; they do not deploy:

```sh
cargo build-sbf --manifest-path programs/predict/Cargo.toml
cargo build-sbf --manifest-path session-program/Cargo.toml --features devnet-permission
cargo build-sbf --manifest-path launchpad/program/Cargo.toml --features devnet-perps
```

The expanded source uses the hosted simulation's public test bootstrap authority. Never fund it. The ZIP from December 6 is a historical export; use the expanded folders and current `source-sha256.json` for this version. Repository visibility does not itself grant a software license.

## Reproduce the price checks

Python 3.12 and Node 24; no pip or npm dependencies:

```sh
cd price-feed
python -c "from pathlib import Path; Path('.cache').mkdir(exist_ok=True)"
python -m unittest discover -s tests -p test_daily_multisource.py -v
node --test chain-tests/price-consensus.test.mjs chain-tests/multi-source-archive.test.mjs chain-tests/daily-price-source.test.mjs chain-tests/price-review.test.mjs
node scripts/verify-price-example.mjs
```

GitHub Actions repeats these offline checks. It does not collect new prices or send blockchain transactions. Keys, recovery phrases, credentials, environment files, user data, personal databases, inventory provenance and the Base application are excluded.
