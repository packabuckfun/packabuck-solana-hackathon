import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {mkdtemp,mkdir,writeFile,rm} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {buildDailySnapshot,createDailyPriceReader} from '../service/daily-price-source.mjs';
import {freezePricePolicy,aggregatePrices} from '../service/price-consensus.mjs';
const config=JSON.parse(readFileSync(new URL('../precios/daily-sources.json',import.meta.url),'utf8'));
const digest=b=>createHash('sha256').update(b).digest('hex'),bytes=Buffer.from('Public HTML fixture'),h=digest(bytes),now=Date.parse('2026-12-05T05:05:00Z')/1000;
const window={observe:now-1,end:now+1};
function sample(){return {schema:1,method:'automated-public-pages',dateUtc:'2026-12-05',configSha256:'a'.repeat(64),capturedAt:now,networkTransactionsEnabled:false,eligibleForSettlement:false,sourceErrors:{},sourceChecks:Object.fromEntries(['cardstreet','tcg-thailand'].map(s=>[s,{robotsEvidenceSha256:h,termsEvidenceSha256:h}])),cards:config.policies.map(policy=>({policy,observations:policy.sources.map((s,i)=>({sourceId:s.id,sourceUrl:s.url,status:'verified',edition:policy.edition,currency:'THB',kind:'active-ask',available:true,observed:now,effectiveAt:now,priceThb:i?'102.01':'100.00',evidenceSha256:h}))}))};}

test('daily series averages five cards with cents and excludes missing sources',()=>{const s=buildDailySnapshot(sample());assert.equal(s.cards.length,5);assert(s.cards.every(c=>c.result.priceThb==='101.01'));const input=sample();input.cards[0].observations[1]={sourceId:'tcg-thailand',status:'missing'};const out=buildDailySnapshot(input);assert.equal(out.cards[0].comparisonMeanThb,null);assert.equal(out.cards[0].result.status,'incomplete');});

test('disagreement preserves comparison but cannot become a settlement price',()=>{const input=sample();input.cards[0].observations[1].priceThb='500.00';const out=buildDailySnapshot(input);assert.equal(out.cards[0].comparisonMeanThb,'300.00');assert.equal(out.cards[0].result.status,'disputed');assert.equal(out.cards[0].result.price,null);assert.equal(out.eligibleForSettlement,false);});

test('wrong day, stale evidence and duplicates cannot produce a daily price',()=>{for(const mutate of [s=>s.dateUtc='2026-12-04',s=>s.cards[0].observations[0].effectiveAt-=86401,s=>s.cards[1]=structuredClone(s.cards[0]),s=>s.cards[0].observations[0].currency='USD']){const s=sample();mutate(s);assert.throws(()=>buildDailySnapshot(s));}});

test('reader connects archived daily evidence to consensus and rejects tampering/window/policy',async t=>{
 const root=await mkdtemp(new URL('../.cache/daily-reader-',import.meta.url));t.after(()=>rm(root,{recursive:true,force:true}));
 const folder=root+'/2026-12-05';await mkdir(folder);const s=buildDailySnapshot(sample());await writeFile(folder+'/snapshot.json',JSON.stringify(s));await writeFile(folder+'/'+h+'.html',bytes);
 const policies=s.cards.map(c=>c.frozen),reader=createDailyPriceReader({root,policies,configSha256:s.configSha256}),args={index:0,window,policy:policies[0]};
 const observations=await reader(args);assert.equal(aggregatePrices(policies[0],observations,{now,window}).priceThb,'101.01');
 await assert.rejects(reader({...args,window:{observe:now+1,end:now+2}}),/outside/);
 await assert.rejects(reader({...args,policy:policies[1]}),/mismatch/);
 await writeFile(folder+'/'+h+'.html','changed');await assert.rejects(reader(args),/evidence changed/);
});

test('missing day stays missing without network access',async t=>{const root=await mkdtemp(new URL('../.cache/daily-empty-',import.meta.url));t.after(()=>rm(root,{recursive:true,force:true}));const policies=config.policies.map(freezePricePolicy),read=createDailyPriceReader({root,policies,configSha256:'a'.repeat(64)});assert.deepEqual(await read({index:0,window,policy:policies[0]}),[{sourceId:'cardstreet',status:'missing'},{sourceId:'tcg-thailand',status:'missing'}]);});
