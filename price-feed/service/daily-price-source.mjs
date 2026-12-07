import {createHash} from 'node:crypto';
import {readFile,realpath} from 'node:fs/promises';
import {resolve,relative,sep,isAbsolute} from 'node:path';
import {fileURLToPath} from 'node:url';
import {freezePricePolicy,aggregatePrices} from './price-consensus.mjs';
const hash=b=>createHash('sha256').update(b).digest('hex');
const hex=x=>typeof x==='string'&&/^[a-f0-9]{64}$/.test(x);
export function buildDailySnapshot(input){
 if(input.schema!==1||input.method!=='automated-public-pages'||!/^\d{4}-\d{2}-\d{2}$/.test(input.dateUtc)||!hex(input.configSha256)||!Number.isSafeInteger(input.capturedAt)||input.cards?.length!==5||input.eligibleForSettlement!==false||input.networkTransactionsEnabled!==false)throw Error('Invalid isolated daily round');
 const start=Date.parse(input.dateUtc+'T00:00:00Z')/1000;
 if(!Number.isSafeInteger(start)||new Date(start*1000).toISOString().slice(0,10)!==input.dateUtc||input.capturedAt<start||input.capturedAt>=start+86400)throw Error('Invalid UTC collection day');
 const window={observe:start,end:start+86399};
 const seen=new Set();
 const cards=input.cards.map(c=>{
  const frozen=freezePricePolicy(c.policy??c.frozen?.policy);
  if(seen.has(frozen.policy.edition.number))throw Error('Duplicate card');seen.add(frozen.policy.edition.number);
  const result=aggregatePrices(frozen,c.observations,{now:input.capturedAt,window});
  // A disputed mean is visible only as an arithmetic comparison, never a close.
  let comparisonMeanThb=null;
  if(result.status==='verified')comparisonMeanThb=result.priceThb;
  if(result.status==='disputed'){
   const n=BigInt(result.rows.length),mean=(result.rows.reduce((s,r)=>s+BigInt(r.price),0n)+n/2n)/n;
   comparisonMeanThb=String(mean/100n)+'.'+String(mean%100n).padStart(2,'0');
  }
  return {frozen,observations:c.observations,result,comparisonMeanThb};
 });
 return {...input,cards};
}

// Read-only adapter for the operator's readEvidence dependency. There is no
// default activation: only a NEW week with matching frozen source references
// can use this series. Existing weeks keep their original source policy.
export function createDailyPriceReader({root,policies,configSha256}){
 if(!hex(configSha256)||policies.length!==5)throw Error('Pinned daily series required');
 const frozen=policies.map(p=>freezePricePolicy(p.policy??p));
 async function readSafe(file,max){
  const base=await realpath(root),path=await realpath(resolve(base,file)),rel=relative(base,path);
  if(isAbsolute(rel)||rel==='..'||rel.startsWith('..'+sep))throw Error('Archive path escaped');
  const b=await readFile(path);if(b.length>max)throw Error('Oversized evidence');return b;
 }
 return async({index,window,policy})=>{
  if(!Number.isInteger(index)||index<0||index>=frozen.length||policy.referenceHash!==frozen[index].referenceHash)throw Error('Daily source policy mismatch');
  if(!Number.isSafeInteger(window?.observe)||!Number.isSafeInteger(window?.end)||window.end<window.observe)throw Error('Invalid observation window');
  const date=new Date(window.observe*1000).toISOString().slice(0,10);
  let raw;try{raw=await readSafe(date+'/snapshot.json',2_000_000);}catch(e){if(e.code==='ENOENT')return policy.policy.sources.map(s=>({sourceId:s.id,status:'missing'}));throw e;}
  const snapshot=JSON.parse(raw);
  if(snapshot.configSha256!==configSha256||snapshot.dateUtc!==date)throw Error('Daily series changed');
  const checked=buildDailySnapshot(snapshot),card=checked.cards[index];
  if(card.frozen.referenceHash!==policy.referenceHash)throw Error('Daily card reference changed');
  for(const o of card.observations){
   if(o.status==='missing')continue;
   if(o.observed<window.observe||o.observed>window.end)throw Error('Daily observation outside requested window');
   const check=snapshot.sourceChecks?.[o.sourceId];
   if(!check||snapshot.sourceErrors?.[o.sourceId])throw Error('Source policy was not checked');
   for(const h of [o.evidenceSha256,check.robotsEvidenceSha256,check.termsEvidenceSha256]){
    if(!hex(h)||hash(await readSafe(date+'/'+h+'.html',3_000_000))!==h)throw Error('Archived public evidence changed');
   }
  }
  return card.observations;
 };
}
if(process.argv[2]==='--build'&&resolve(process.argv[1])===fileURLToPath(import.meta.url)){
 let data='';for await(const chunk of process.stdin){data+=chunk;if(data.length>2_000_000)throw Error('Oversized daily input');}
 process.stdout.write(JSON.stringify(buildDailySnapshot(JSON.parse(data))));
}
