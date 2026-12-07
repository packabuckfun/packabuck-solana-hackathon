import {readFileSync,readdirSync} from 'node:fs';
import assert from 'node:assert/strict';
import {buildDailySnapshot} from '../service/daily-price-source.mjs';
for(const file of readdirSync(new URL('../examples/',import.meta.url)).filter(x=>/^public-price-round-\d{8}\.json$/.test(x)).sort()){
const input=JSON.parse(readFileSync(new URL('../examples/'+file,import.meta.url),'utf8'));
console.log('Observation date: '+input.dateUtc);
const replay=buildDailySnapshot(input);
for(let i=0;i<replay.cards.length;i++){
 const c=replay.cards[i];assert.deepEqual(c.result,input.cards[i].result);assert.equal(c.comparisonMeanThb,input.cards[i].comparisonMeanThb);
 console.log(JSON.stringify({card:c.frozen.policy.edition.name,number:c.frozen.policy.edition.number,sources:c.observations.map(o=>({source:o.sourceId,thb:o.priceThb,url:o.sourceUrl,observedUtc:new Date(o.observed*1000).toISOString(),evidenceSha256:o.evidenceSha256})),comparisonMeanThb:c.comparisonMeanThb,status:c.result.status,settlementActive:false}));
}
}
console.log('Verified: all captured means reproduce. No live fetch, wallet or chain transaction.');
