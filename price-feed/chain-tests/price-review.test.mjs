import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {buildDailySnapshot} from '../service/daily-price-source.mjs';
const sample=()=>JSON.parse(readFileSync(new URL('../examples/public-price-round-20261205.json',import.meta.url),'utf8'));
test('captured public quotes reproduce all five means and validation decisions',()=>{const s=sample(),r=buildDailySnapshot(s);assert.equal(r.networkTransactionsEnabled,false);assert.equal(r.eligibleForSettlement,false);for(let i=0;i<5;i++)assert.deepEqual(r.cards[i].result,s.cards[i].result);assert.deepEqual(r.cards.map(c=>c.comparisonMeanThb),['925.00','574.50','325.00','668.00','151.00']);});
test('three disagreements stay excluded without widening the frozen rule',()=>{const r=buildDailySnapshot(sample());const bad=r.cards.filter(c=>c.result.status==='disputed');assert.deepEqual(bad.map(c=>c.frozen.policy.edition.number),['158/130','183/130','146/130']);for(const c of bad){assert.equal(c.result.price,null);assert.equal(c.frozen.policy.maxSpreadBps,5000);}assert.equal(r.cards.filter(c=>c.result.status==='verified').length,2);});
test('a cheaper cached quote cannot be relabelled as a fresh closing observation',()=>{const s=sample();s.cards[4].observations[0].priceThb='100.00';s.cards[4].observations[0].observed-=86400;assert.throws(()=>buildDailySnapshot(s),/outside-window/);});
