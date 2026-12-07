import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,mkdir,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {join} from 'node:path';
import {policy,observations} from './price-policy-fixture.mjs';
import {createArchivedPriceReader} from '../service/multi-source-archive.mjs';
const sha=b=>createHash('sha256').update(b).digest('hex');
test('archive preserves missing prices and verifies both observation and source evidence',async()=>{const root=await mkdtemp(new URL('../.cache/archive-test-',import.meta.url)),p=policy(),reader=createArchivedPriceReader({root,policies:[p]}),request={index:0,day:0,window:{observe:990,end:1010},policy:p};assert((await reader(request)).every(x=>x.status==='missing'));const folder=join(root,'1970-01-01',p.referenceHash);await mkdir(folder,{recursive:true});const evidence=Buffer.from('SYNTHETIC PUBLIC SOURCE EVIDENCE'),o=observations(p,1000)[0];o.evidenceSha256=sha(evidence);const file=join(folder,'a.json'),artifact={schema:1,policyHash:p.referenceHash,review:{status:'approved',method:'manual-public-evidence',evidenceSha256:o.evidenceSha256,observationSha256:sha(JSON.stringify(o))},observation:o};await writeFile(file,JSON.stringify(artifact));await writeFile(join(folder,o.evidenceSha256+'.evidence'),evidence);assert.equal((await reader(request))[0].priceThb,'100.00');artifact.observation.priceThb='999';await writeFile(file,JSON.stringify(artifact));await assert.rejects(reader(request),/Unreviewed/);artifact.observation.priceThb='100.00';await writeFile(file,JSON.stringify(artifact));await writeFile(join(folder,o.evidenceSha256+'.evidence'),'tampered');await assert.rejects(reader(request),/changed/);});
