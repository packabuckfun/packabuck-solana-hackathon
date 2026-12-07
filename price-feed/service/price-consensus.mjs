import {createHash} from 'node:crypto';
const stable=x=>JSON.stringify(x,(_,v)=>typeof v==='bigint'?v.toString():v);
const sha=x=>createHash('sha256').update(x).digest('hex');
const cents=s=>{if(typeof s!=='string'||!/^\d{1,12}(\.\d{1,2})?$/.test(s))throw Error('Invalid THB price');const [a,b='']=s.split('.');const n=BigInt(a)*100n+BigInt(b.padEnd(2,'0'));if(n<=0n)throw Error('Non-positive price');return n;};
// A new policy is frozen in a NEW week reference. Existing weeks are never
// migrated to another source or price type after participants have entered.
export function freezePricePolicy(input){
 const p=structuredClone(input),id=p.edition;
 if(!id||id.set!=='MA6'||id.language!=='th'||!/^\d{3}\/130$/.test(id.number)||id.condition!=='NM'||id.grading!=='raw'||!id.variant||!id.name)throw Error('Exact Thai edition and condition required');
 if(p.version!==1||p.currency!=='THB'||p.method!=='equal-source-mean'||!['active-ask','executed-sale','market-reference'].includes(p.kind)||!Number.isSafeInteger(p.maxAgeSeconds)||p.maxAgeSeconds<1||p.maxAgeSeconds>86400||!Number.isSafeInteger(p.maxSpreadBps)||p.maxSpreadBps<0||p.maxSpreadBps>10000)throw Error('Invalid fixed price policy');
 if(!Array.isArray(p.sources)||p.sources.length<2||p.sources.length>5)throw Error('Two to five independent sources required');
 const groups=new Set(),ids=new Set();for(const s of p.sources){const u=new URL(s.url);if(u.protocol!=='https:'||u.username||u.password||u.hash||u.port||!s.group||!s.id||groups.has(s.group)||ids.has(s.id))throw Error('Duplicate or invalid source');groups.add(s.group);ids.add(s.id);}
 const canonical={version:1,edition:{set:id.set,language:id.language,number:id.number,condition:id.condition,grading:id.grading,variant:id.variant,name:id.name},currency:p.currency,method:p.method,kind:p.kind,maxAgeSeconds:p.maxAgeSeconds,maxSpreadBps:p.maxSpreadBps,sources:p.sources.map(s=>({id:s.id,group:s.group,url:s.url})).sort((a,b)=>a.id.localeCompare(b.id))};
 return {policy:canonical,referenceHash:sha('pab-price-policy-v1\0'+stable(canonical))};
}
// Only trusted server-side evidence readers supply observations. Hashes preserve
// provenance; they do not prove a seller's statement or a trade on their own.
export function aggregatePrices(frozen,observations,{now,window}){
 const {policy:p,referenceHash}=freezePricePolicy(frozen.policy);if(referenceHash!==frozen.referenceHash)throw Error('Frozen policy changed');
 if(!Number.isSafeInteger(now)||!window||!Number.isSafeInteger(window.observe)||!Number.isSafeInteger(window.end)||window.observe>window.end)throw Error('Invalid closing clock');
 if(!Array.isArray(observations)||observations.length>5)throw Error('Invalid observations');
 const seen=new Set(),rows=[];for(const o of observations){const src=p.sources.find(s=>s.id===o.sourceId);if(!src||seen.has(o.sourceId))throw Error('Unknown or duplicate source');seen.add(o.sourceId);
  if(o.status==='missing')continue;
  if(o.status!=='verified'||o.sourceUrl!==src.url||!o.edition||Object.keys(p.edition).some(k=>o.edition[k]!==p.edition[k])||o.currency!==p.currency||o.kind!==p.kind)throw Error('Edition, price type or source mismatch');
  if(typeof o.evidenceSha256!=='string'||!/^[a-f0-9]{64}$/.test(o.evidenceSha256)||/^0+$/.test(o.evidenceSha256))throw Error('Missing archived evidence');
  if(!Number.isSafeInteger(o.observed)||!Number.isSafeInteger(o.effectiveAt)||o.observed<window.observe||o.observed>window.end||o.observed>now||o.effectiveAt>o.observed||o.observed-o.effectiveAt>p.maxAgeSeconds)throw Error('Stale or outside-window evidence');
  if(p.kind==='active-ask'&&o.available!==true)throw Error('Unavailable listing');
  rows.push({sourceId:src.id,group:src.group,sourceUrl:src.url,price:cents(o.priceThb).toString(),observed:o.observed,effectiveAt:o.effectiveAt,evidenceSha256:o.evidenceSha256});
 }
 if(rows.length!==p.sources.length)return {status:'incomplete',price:null,referenceHash,missing:p.sources.filter(s=>!rows.some(r=>r.sourceId===s.id)).map(s=>s.id)};
 rows.sort((a,b)=>a.sourceId.localeCompare(b.sourceId));const values=rows.map(r=>BigInt(r.price)),sum=values.reduce((a,b)=>a+b,0n),n=BigInt(values.length),mean=(sum+n/2n)/n,min=values.reduce((a,b)=>a<b?a:b),max=values.reduce((a,b)=>a>b?a:b);
 if((max-min)*10000n>mean*BigInt(p.maxSpreadBps))return {status:'disputed',price:null,referenceHash,rows};
 const evidence={referenceHash,currency:'THB',kind:p.kind,method:p.method,window,rows};return {status:'verified',price:mean.toString(),priceThb:(mean/100n).toString()+'.'+(mean%100n).toString().padStart(2,'0'),observed:Math.max(...rows.map(r=>r.observed)),sourceHash:sha('pab-price-mean-v1\0'+stable(evidence)),referenceHash,evidence};
}
