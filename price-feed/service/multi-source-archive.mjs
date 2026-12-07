import {readFile,realpath} from 'node:fs/promises';
import {resolve,relative,sep,isAbsolute} from 'node:path';
import {createHash} from 'node:crypto';
import {freezePricePolicy} from './price-consensus.mjs';
const sha=b=>createHash('sha256').update(b).digest('hex');
// Human-reviewed evidence importer. Does not scrape sources, fetch, or subscribe.
// Normalized prices are operator attestations, not decentralized trade proofs.
export function createArchivedPriceReader({root,policies}){
 const frozen=policies.map(x=>freezePricePolicy(x.policy));
 async function safeRead(file,max){const base=await realpath(root),path=await realpath(resolve(base,file)),rel=relative(base,path);if(isAbsolute(rel)||rel==='..'||rel.startsWith('..'+sep)||rel.startsWith(sep))throw Error('Archive path escaped');const b=await readFile(path);if(b.length>max)throw Error('Oversized archived evidence');return b;}
 return async({index,day,window,policy})=>{
  if(!Number.isInteger(index)||index<0||index>=frozen.length||policy.referenceHash!==frozen[index].referenceHash)throw Error('Unreviewed source policy');
  const date=new Date(window.observe*1000).toISOString().slice(0,10),folder=date+'/'+policy.referenceHash;
  const result=[];for(const source of policy.policy.sources){if(!/^[a-z0-9-]{1,40}$/.test(source.id))throw Error('Invalid source identity');
   let raw;try{raw=await safeRead(folder+'/'+source.id+'.json',64000);}catch(error){if(error.code==='ENOENT'){result.push({sourceId:source.id,status:'missing'});continue;}throw error;}
   const archive=JSON.parse(raw),o=archive.observation;
   if(archive.schema!==1||archive.policyHash!==policy.referenceHash||archive.review?.status!=='approved'||archive.review?.method!=='manual-public-evidence'||!o||archive.review.evidenceSha256!==o.evidenceSha256||archive.review.observationSha256!==sha(JSON.stringify(o)))throw Error('Unreviewed archived observation');
   if(o.sourceId!==source.id||o.sourceUrl!==source.url||o.observed<window.observe||o.observed>window.end)throw Error('Wrong source or window');
   if(!/^[a-f0-9]{64}$/.test(o.evidenceSha256))throw Error('Invalid evidence hash');
   const evidence=await safeRead(folder+'/'+o.evidenceSha256+'.evidence',3000000);if(sha(evidence)!==o.evidenceSha256)throw Error('Evidence archive changed');result.push(o);
  }return result;
 };
}
