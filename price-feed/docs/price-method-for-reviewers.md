# Daily card prices: reproducible reviewer guide

Pack a Buck Predict collects comparable public asking prices automatically. It is an application-operated, auditable price reference, not a decentralized oracle or a feed of completed trades. Randomness for prize draws is a separate mechanism.

## The calculation

1. Pin five exact Thai MA6 editions before the week opens: card number, language, raw NM condition, source URLs, THB currency, observation window and validation limits. A hash binds those rules to the week. Existing weeks cannot silently switch sources or formulas.
2. Read each of the two independent public marketplaces once per UTC date, after checking robots and reviewed terms. Use only the configured public product pages, at least three seconds apart. Stop on changed terms or restrictions.
3. Select each source's lowest displayed eligible active sale offer. Exclude auctions, buy requests, preorders, graded cards, other conditions and annotated offers. Item prices exclude shipping. Seller minimum-order rules may still apply. A published ask is not proof of an executed sale or verified physical condition.
4. Compute `(Cardstreet price + TCG Thailand price) / 2`, with equal weight per marketplace and half-up rounding to THB cents. Missing sources never become zero or stale replacements.
5. Validate freshness and agreement. `(highest - lowest) / mean > 50%` is disputed. The arithmetic comparison is shown, but its settlement value remains null. This threshold was frozen before the public collection; it is not adjusted to make a particular result pass.
6. Archive timestamps, public URLs and evidence hashes. One immutable daily record and an exclusive lock prevent duplicate dates. In the local operator tests, unresolved evidence waits until the committed deadline, then cancels and refunds. There is no manual choice of a convenient winning price.

## Reproduce without any account

Requirements: Python 3.12 and Node 24. No npm or pip dependencies are needed for this price module. From its root:

```sh
python -c "from pathlib import Path; Path('.cache').mkdir(exist_ok=True)"
python -m unittest discover -s tests -p test_daily_multisource.py -v
node --test chain-tests/price-consensus.test.mjs chain-tests/multi-source-archive.test.mjs chain-tests/daily-price-source.test.mjs chain-tests/price-review.test.mjs
node scripts/verify-price-example.mjs
```

The first checks use explicitly synthetic public-page structures. The example replays the five normalized real public observations captured on December 5, 2026. It reproduces arithmetic and decisions offline. Hashes establish integrity of retained evidence, not the truth of sellers' statements. Raw source HTML is retained in the private evidence seed. A public reviewer export must exclude that seed and the data branch.

To independently collect current observations, after reviewing the configured sources and rules:

```sh
python -m precios.daily_multisource
```

This optional command makes public HTTPS reads and saves to an ignored local directory. It does not send blockchain transactions, obtain wallet access or publish data. Current pages can change, so a later capture is not guaranteed to match the archived example.

## Public sources and permission checks

- [Cardstreet terms](https://cardstreet.app/terms), [robots](https://cardstreet.app/robots.txt).
- [TCG Thailand terms](https://www.tcgthailand.com/term-condition), [robots](https://www.tcgthailand.com/robots.txt).
- All ten exact product URLs and terms fingerprints: `precios/daily-sources.json`.
- SASOM and Luma are excluded from automated collection because the reviewed terms restrict extraction without permission. Aggregators of these same sources are not counted as independent evidence.

## December 5 review

A fresh separate read at approximately 15:00 UTC reproduced the earlier prices for all three disputed cards. Their set, number, currency and declared NM/raw condition matched. No conversion or arithmetic error was found.

| Thai MA6 card | Cardstreet THB | TCG Thailand THB | Mean THB | Spread / mean | Decision |
|---|---:|---:|---:|---:|---|
| Mew ex 158/130 | 1200.00 | 650.00 | 925.00 | 59.46% | disputed |
| Darkrai & Cresselia LEGEND 183/130 | 886.00 | 450.00 | 668.00 | 65.27% | disputed |
| Galarian Meowth 146/130 | 242.00 | 60.00 | 151.00 | 120.53% | disputed |

Mew has two displayed sellers on Cardstreet versus six on TCG Thailand. Darkrai has two listings from one seller at the same price, compared with three TCG sellers; those two listings do not count as two independent markets. Meowth has one Cardstreet seller versus nine TCG sellers; the Cardstreet page also shows a minimum order of THB 500. These are thin and differently priced offer books. That explains why the observed minima differ; it does not prove either source's price is the fair value.

Search-engine cached pages showed cheaper earlier Cardstreet offers for Darkrai and Meowth. Those offers were absent from both direct current reads. We cannot conclude they sold rather than being removed. They were not carried forward into the current average. The minimum TCG offers use catalogue images, so their physical condition is the seller's declaration rather than an independently inspected card photograph.

The source's rarity labels also differ for some entries. Exact set/language/card number identifies the edition; the collector does not substitute a different card based on a generic rarity label. No assigned card or basket membership was changed.

## Automation and public review

The operational collector is hosted in a separate private GitHub repository, scheduled daily through December 15, 2026 inclusive. It retains original public-page evidence privately. Scheduling is best effort and may be delayed. The successful December 6 run was checked on December 7; later observations must be verified separately.

This public module provides the actual calculation, collector, configuration and offline tests. Its workflow checks examples without fresh collection. It does not duplicate the schedule, connect the hosted simulation to real prices, sign, settle or deploy. Raw HTML archives and the private seed are excluded.

The 05:05 UTC research capture is not automatically a valid close for an arbitrary round. Future rounds must commit matching observation windows and consume verified evidence. The public hosted demo uses explicitly synthetic prices.

## Short demo explanation

“We collect the same exact card's public asking price from two independent marketplaces every day. The rule and source list are fixed before a round starts. Reviewers with repository access can rerun the calculation, inspect timestamps and compare source evidence. If a source is missing or the prices disagree too much, the system does not invent a result: it waits, then applies the round's cancellation and refund rule. Collection is hosted; chain operations remain inactive.”
