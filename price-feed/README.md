# Auditable daily physical-card prices

This public review copy contains the operational collector's calculation, collection code, tests and source configuration. The evidence archive and scheduler remain private. No duplicate schedule is enabled here.

**Formula:** add one eligible THB observation from each independent marketplace, then divide by two. The code supports two to five independent sources; the frozen configuration uses **Cardstreet and TCG Thailand**.

- [Exact arithmetic and rejection rules](service/price-consensus.mjs)
- [Daily public-page collector](precios/daily_multisource.py)
- [Five editions and ten source URLs](precios/daily-sources.json)
- [Detailed method](docs/price-method-for-reviewers.md)
- [Normalized observations from December 5](examples/public-price-round-20261205.json)
- [Normalized observations from December 6](examples/public-price-round-20261206.json)

Two verified prices of 100 and 120 THB produce 110 THB. Missing observations are never replaced with zero or yesterday's value. A spread above the fixed 50% threshold makes the value disputed, even if its arithmetic mean is displayed for comparison.

Follow the commands in the [repository README](../README.md#reproduce-the-price-checks). The public workflow runs offline tests. Optional `python -m precios.daily_multisource` makes fresh public reads under the configured source rules and saves locally; it does not deploy or access a wallet.

The last scheduled run inspected on December 7 completed for **December 6 UTC**, reporting two verified and three disputed pairs. Success of the job does not mean all five prices can settle a market, or that observations remain current on later days.
