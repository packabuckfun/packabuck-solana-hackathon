//! All-module candidate: bounded PDA, verified owner message, fixed program routes.
use super::*;
use solana_program::{hash::hashv,sysvar::instructions::{load_current_index_checked,load_instruction_at_checked}};
const PREDICT:Pubkey=solana_program::pubkey!("8H1uRtJvJxFpdWreJ8WRdoWw7fPtDxbqptQniTUfBtqn");
const ATA:Pubkey=solana_program::pubkey!("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL");
const CPMM:Pubkey=solana_program::pubkey!("DRaycpLY18LhpbydsBWbVJtxpNv9oXPgjRSfpF2bWpYb");
const RAY_CONFIG:Pubkey=solana_program::pubkey!("EsTevfacYXpuho5VBuzBjDZi8dtWidGnXoSYAr8krTvz");
const LOCK:Pubkey=solana_program::pubkey!("DRay25Usp3YJAi7beckgpGUC7mGJ2cR1AVPxhYfwVCUX");
const ED:Pubkey=solana_program::pubkey!("Ed25519SigVerify111111111111111111111111111");
const L:usize=401;
#[cfg(not(feature="devnet-permission"))]
const MAGIC2:&[u8;8]=b"PABSES02";
#[cfg(feature="devnet-permission")]
const MAGIC2:&[u8;8]=b"PABDNT01";
#[cfg(not(feature="devnet-permission"))]
const SEED:&[u8]=b"session-v2";
#[cfg(feature="devnet-permission")]
const SEED:&[u8]=b"session-devnet-v1";
#[cfg(not(feature="devnet-permission"))]
const DOMAIN:&[u8]=b"PAB-SESSION-V2";
#[cfg(feature="devnet-permission")]
const DOMAIN:&[u8]=b"PAB-SESSION-DEVNET-V1:EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG";
const MAX_NATIVE:u64=2_300_000_000;
const PER_NATIVE:u64=1_100_010_000;
fn policy(id:&Pubkey,p:&AccountInfo)->Result<Vec<u8>,ProgramError>{check(p.owner==id)?;let d=p.try_borrow_data()?.to_vec();check(d.len()==L&&&d[..8]==MAGIC2)?;check(Pubkey::find_program_address(&[SEED,key(&d,8)?.as_ref()],id).0==*p.key)?;Ok(d)}
fn disc(name:&str)->[u8;8]{hashv(&[b"global:",name.as_bytes()]).to_bytes()[..8].try_into().unwrap()}
fn hex(b:&[u8])->String{b.iter().map(|x|format!("{:02x}",x)).collect()}
fn message(hash:&[u8])->Vec<u8>{if cfg!(feature="devnet-permission"){return format!("Pack a Buck SOLANA DEVNET\nGenesis: EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG\nOne permission: 100 actions, 100 demo units, 100 Predict units. Sponsor: max 3 test SOL. Ends Dec 15 2026 17:00 UTC. Test assets only. Revocable.\nPolicy SHA256: {}",hex(hash)).into_bytes()}format!("Pack a Buck LOCAL ONLY\nOne permission: 100 actions, 100 demo units, 100 Predict units. Sponsor: max 3 fictional SOL. Ends Dec 15 2026 17:00 UTC. No network or real assets. Revocable.\nPolicy SHA256: {}",hex(hash)).into_bytes()}
fn live(d:&[u8])->ProgramResult{check(d[296]==0&&Clock::get()?.unix_timestamp>=0&&Clock::get()?.unix_timestamp<u64at(d,232)? as i64)}
fn route(action:u8,program:&Pubkey,k:&[AccountInfo],data:&[u8],d:&[u8],actor:&Pubkey,binding:&AccountInfo)->Result<bool,ProgramError>{
 if *program==ATA {check(k.len()==6&&data==[1]&&*k[0].key==*actor&&*k[2].key==*actor&&*k[4].key==Pubkey::default()&&*k[5].key==TOKEN)?;return Ok(false)}
 if *program==CARD {
  let names=["faucet","buy_card","launch_coin","open_card_offer","buy_card_offer","accept_card_exchange","return_card_offer","","","","","","","initialize_fees","harvest_fees","distribute_fees","fund_perps","open_perp","settle_perp","request_oracle_draw","refund_draw"];
  let name=*names.get(action as usize).ok_or(fail())?;check(!name.is_empty()&&data.len()>=8&&data[..8]==disc(name)&&!k.is_empty()&&*k[0].key==*actor)?;
  if action==14||action==15{check(k.len()>=4&&*k[1].owner==CARD)?;let f=k[1].try_borrow_data()?;check(f.len()>8&&f[..8]==hashv(&[b"account:FeePolicy"]).to_bytes()[..8])?;}else{check(k.len()>1&&*k[1].key==key(d,72)?)?;}
  if action==18{check(data.len()==17&&data[16]==0)?;}
  return Ok(true)
 }
 if *program==PREDICT {let name=match action{7=>"faucet",8=>"enter",9=>"claim_units",10=>"request_card",_=>return Err(fail())};check(data.len()>=8&&data[..8]==disc(name)&&k.len()>=4&&*k[0].key==*actor&&*k[1].key==key(d,136)?&&*k[2].key==key(d,200)?)?;return Ok(true)}
 if *program==CPMM {
  check(*binding.owner==CARD&&key(&binding.try_borrow_data()?,8)?==key(d,72)?)?;let coin=Pubkey::find_program_address(&[b"coin",binding.key.as_ref()],&CARD).0;
  check(!k.is_empty()&&*k[0].key==*actor)?;
  if action==11{check(k.len()==20&&data.len()==32&&data[..8]==disc("initialize")&&*k[1].key==RAY_CONFIG&&((*k[4].key==key(d,104)?&&*k[5].key==coin)||(*k[5].key==key(d,104)?&&*k[4].key==coin)))?;}
  else if action==12{check(k.len()==13&&data.len()==24&&data[..8]==disc("swap_base_input")&&*k[2].key==RAY_CONFIG&&((*k[10].key==key(d,104)?&&*k[11].key==coin)||(*k[11].key==key(d,104)?&&*k[10].key==coin)))?;}
  else{return Err(fail())}return Ok(true)
 }
 if *program==LOCK{check(*binding.owner==CARD&&key(&binding.try_borrow_data()?,8)?==key(d,72)?&&*k.get(3).ok_or(fail())?.key==Pubkey::find_program_address(&[b"fees",binding.key.as_ref()],&CARD).0)?;check(action==13&&k.len()>=16&&data.len()==17&&data[..8]==disc("lock_cp_liquidity")&&*k[1].key==*actor&&*k[2].key==*actor&&*k[3].owner==CARD&&data[16]==0)?;return Ok(false)}
 Err(fail())
}
fn token_balance(a:&AccountInfo,actor:&Pubkey)->Result<Option<(Pubkey,u64)>,ProgramError>{
 if *a.owner!=TOKEN||a.data_len()!=165{return Ok(None)}let d=a.try_borrow_data()?;if key(&d,32)?!=*actor{return Ok(None)}check(d[108]==1&&d[72..76]==[0,0,0,0]&&d[129..133]==[0,0,0,0])?;Ok(Some((key(&d,0)?,u64at(&d,64)?)))
}
pub fn process_v2<'a>(id:&Pubkey,a:&[AccountInfo<'a>],data:&[u8])->ProgramResult{
 let tag=data[0];
 if tag==5{
  check(a.len()==11&&data.len()==113)?;let owner=&a[0];let relay=&a[1];let p=&a[2];let actor=&a[3];let cfg=&a[4];let pc=&a[5];let pm=&a[6];let quote=&a[7];let week=&a[8];let system=&a[9];
  check(relay.is_signer&&owner.key!=relay.key&&*cfg.owner==CARD&&*pc.owner==PREDICT&&*quote.owner==TOKEN&&*pm.owner==TOKEN&&*week.owner==PREDICT&&*system.key==Pubkey::default())?;
  check(key(&cfg.try_borrow_data()?,40)?==*quote.key&&key(&pc.try_borrow_data()?,40)?==*pm.key&&key(&week.try_borrow_data()?,8)?==*pc.key)?;
  let (expected,bump)=Pubkey::find_program_address(&[SEED,owner.key.as_ref()],id);check(expected==*p.key)?;actor_check(id,p,actor)?;
  let expiry=u64at(data,1)?;let issued=u64at(data,105)?;let clock=Clock::get()?.unix_timestamp as u64;check(expiry<=END as u64&&expiry>clock&&issued<=clock*1000+5000&&issued+300000>clock*1000)?;
  let digest=hashv(&[DOMAIN,id.as_ref(),owner.key.as_ref(),relay.key.as_ref(),actor.key.as_ref(),cfg.key.as_ref(),pc.key.as_ref(),pm.key.as_ref(),quote.key.as_ref(),week.key.as_ref(),&data[1..]]).to_bytes();
  let current=load_current_index_checked(&a[10])?;check(current>0)?;let ix=load_instruction_at_checked(current as usize-1,&a[10])?;let b=ix.data;
  check(ix.program_id==ED&&ix.accounts.is_empty()&&b.len()>=112&&b[0]==1&&b[1]==0)?;
  let at=|o:usize|u16::from_le_bytes(b[o..o+2].try_into().unwrap()) as usize;
  check(at(2)==48&&at(4)==65535&&at(6)==16&&at(8)==65535&&at(10)==112&&at(14)==65535&&b.len()==112+at(12)&&b[16..48]==owner.key.to_bytes()&&b[112..]==message(&digest))?;
  if !p.data_is_empty(){let mut old=policy(id,p)?;check(key(&old,40)?==*relay.key&&old[72..232]==[cfg.key.as_ref(),quote.key.as_ref(),pc.key.as_ref(),pm.key.as_ref(),week.key.as_ref()].concat()&&old[297..329]==data[9..41]&&old[329..361]==data[41..73]&&u64at(&old,232)?==expiry&&u64at(&old,288)?==0&&issued>u64at(&old,393)?)?;put(&mut old,393,issued);old[296]=0;old[361..393].copy_from_slice(&data[73..105]);p.try_borrow_mut_data()?.copy_from_slice(&old);return Ok(())}
  check(p.lamports()==0)?;let mut create=0u32.to_le_bytes().to_vec();create.extend(Rent::get()?.minimum_balance(L).to_le_bytes());create.extend((L as u64).to_le_bytes());create.extend(id.as_ref());let ix=Instruction{program_id:Pubkey::default(),accounts:vec![AccountMeta::new(*relay.key,true),AccountMeta::new(*p.key,true)],data:create};invoke_signed(&ix,&[relay.clone(),p.clone(),system.clone()],&[&[SEED,owner.key.as_ref(),&[bump]]])?;
  let mut d=p.try_borrow_mut_data()?;d[..8].copy_from_slice(MAGIC2);for(o,k)in[(8,owner.key),(40,relay.key),(72,cfg.key),(104,quote.key),(136,pc.key),(168,pm.key),(200,week.key)]{d[o..o+32].copy_from_slice(k.as_ref())}put(&mut d,232,expiry);d[297..329].copy_from_slice(&data[9..41]);d[329..361].copy_from_slice(&data[41..73]);d[361..393].copy_from_slice(&data[73..105]);put(&mut d,393,issued);return Ok(())
 }

 if tag==10 { // Owner alone can recover tokens after permission ends; sponsor may pay the fee.
  check(a.len()==7&&data.len()==9&&a[0].is_signer)?;let d=policy(id,&a[1])?;check(key(&d,8)?==*a[0].key&&(d[296]!=0||Clock::get()?.unix_timestamp>=u64at(&d,232)? as i64)&&u64at(&d,288)?==0)?;let bump=actor_check(id,&a[1],&a[2])?;
  check(*a[6].key==TOKEN&&a[6].executable&&*a[3].owner==TOKEN)?;token_amount(&a[4],a[2].key,a[3].key)?;token_amount(&a[5],a[0].key,a[3].key)?;
  let mint=a[3].try_borrow_data()?;check(mint.len()==82)?;let decimals=mint[44];drop(mint);let mut args=vec![12u8];args.extend(u64at(data,1)?.to_le_bytes());args.push(decimals);
  let ix=Instruction{program_id:TOKEN,accounts:vec![AccountMeta::new(*a[4].key,false),AccountMeta::new_readonly(*a[3].key,false),AccountMeta::new(*a[5].key,false),AccountMeta::new_readonly(*a[2].key,true)],data:args};return invoke_signed(&ix,&[a[4].clone(),a[3].clone(),a[5].clone(),a[2].clone(),a[6].clone()],&[&[b"actor",a[1].key.as_ref(),&[bump]]]);
 }

 if tag==11 { // Owner-signed exit only: never refresh or reuse delegate authority.
  check(a.len()==11&&data.len()>=2&&a[0].is_signer)?;
  let d=policy(id,&a[1])?;
  check(key(&d,8)?==*a[0].key&&(d[296]!=0||Clock::get()?.unix_timestamp>=u64at(&d,232)? as i64)&&u64at(&d,288)?==0)?;
  let bump=actor_check(id,&a[1],&a[2])?;
  let action=data[1];check(action==6||action==18)?;
  check(*a[3].key==CARD&&a[3].executable&&*a[4].key==key(&d,72)?&&*a[10].key==TOKEN&&a[10].executable)?;
  check(data.len()==if action==6{10}else{19})?;
  for x in &a[4..]{check(x.key!=a[0].key&&x.key!=a[1].key&&x.key!=a[2].key)?;}
  check(*a[6].owner==CARD)?;
  let state=a[6].try_borrow_data()?;
  check(key(&state,if action==6{72}else{40})?==*a[2].key)?;drop(state);
  if action==18{check(*a[7].key==key(&d,104)?)?;}
  token_amount(&a[9],a[2].key,a[7].key)?;
  let mut infos=vec![a[2].clone()];infos.extend_from_slice(&a[4..]);
  check(route(action,a[3].key,&infos,&data[2..],&d,a[2].key,&a[4])?)?;
  let roles=[2u8,0,if action==18{1}else{0},1,0,1,1,0];
  let metas=infos.iter().zip(roles).map(|(x,r)|if r&1!=0{AccountMeta::new(*x.key,r&2!=0)}else{AccountMeta::new_readonly(*x.key,r&2!=0)}).collect();
  let before=a[2].lamports();
  let ix=Instruction{program_id:CARD,accounts:metas,data:data[2..].to_vec()};infos.push(a[3].clone());
  invoke_signed(&ix,&infos,&[&[b"actor",a[1].key.as_ref(),&[bump]]])?;
  return check(a[2].lamports()==before);
 }
 check(a.len()>=4)?;let relay=&a[0];let p=&a[1];let actor=&a[2];let system=&a[3];let mut d=policy(id,p)?;check(relay.is_signer&&*relay.key==key(&d,40)?&&*system.key==Pubkey::default())?;let bump=actor_check(id,p,actor)?;let seeds:&[&[u8]]=&[b"actor",p.key.as_ref(),&[bump]];
 if tag==9{check(a.len()==4&&data.len()==1)?;d[296]=1;p.try_borrow_mut_data()?.copy_from_slice(&d);return Ok(())}
 if tag==7{live(&d)?;check(a.len()==4&&data.len()==9&&u64at(&d,288)?==0&&u64at(&d,248)?<100)?;let n=u64at(data,1)?;check(n>0&&n<=PER_NATIVE&&u64at(&d,280)?.checked_add(n).ok_or(fail())?<=MAX_NATIVE)?;transfer(relay,actor,system,n,None)?;put(&mut d,288,n);p.try_borrow_mut_data()?.copy_from_slice(&d);return Ok(())}
 if tag==8{check(a.len()==4&&data.len()==1)?;let n=u64at(&d,288)?;transfer(actor,relay,system,n,Some(seeds))?;put(&mut d,288,0);p.try_borrow_mut_data()?.copy_from_slice(&d);return Ok(())}
 check(tag==6&&a.len()>=5&&data.len()>=4)?;live(&d)?;check(data[2] as u64==u64at(&d,240)?&&u64at(&d,248)?<100)?;let action=data[1];check(action<=20)?;let funding=u64at(&d,288)?;check(funding>0&&actor.lamports()>=funding)?;let original=actor.lamports()-funding;
 let mut tracked=Vec::new();for (i,x) in a.iter().enumerate(){if x.is_writable&&!a[..i].iter().any(|y|y.key==x.key){if let Some((mint,n))=token_balance(x,actor.key)?{tracked.push((i,mint,n))}}}
 let mut cursor=4usize;let count=data[3] as usize;check(count>0&&count<=5)?;let mut mains=0;let mut lock_count=0;
 for _ in 0..count{
  let program_i=*data.get(cursor).ok_or(fail())? as usize;let n=*data.get(cursor+1).ok_or(fail())? as usize;cursor+=2;let program=a.get(program_i).ok_or(fail())?;check(program.executable)?;let mut infos=Vec::new();let mut metas=Vec::new();
  for _ in 0..n {let packed=*data.get(cursor).ok_or(fail())?;let index=(packed&63) as usize;let flags=packed>>6;cursor+=1;let x=a.get(index).ok_or(fail())?;check(flags<4&&x.key!=p.key&&x.key!=relay.key&&(!(flags&2!=0)||*x.key==*actor.key||x.is_signer))?;infos.push(x.clone());metas.push(if flags&1!=0{AccountMeta::new(*x.key,flags&2!=0)}else{AccountMeta::new_readonly(*x.key,flags&2!=0)});}
  let length=*data.get(cursor).ok_or(fail())? as usize;cursor+=1;let encoded=data.get(cursor..cursor+length).ok_or(fail())?;cursor+=length;
  let mut expanded=encoded.to_vec();if action==13&&*program.key==CARD{check(encoded.len()==9)?;let signers:Vec<_>=a.iter().filter(|x|x.is_signer&&x.key!=relay.key&&x.key!=actor.key).collect();check(signers.len()==1)?;expanded=[&encoded[..8],signers[0].key.as_ref(),&encoded[8..]].concat();}let args=expanded.as_slice();
  if route(action,program.key,&infos,args,&d,actor.key,&a[4])?{mains+=1}if *program.key==LOCK{lock_count+=1}
  let ix=Instruction{program_id:*program.key,accounts:metas,data:args.to_vec()};infos.push(program.clone());invoke_signed(&ix,&infos,&[seeds])?;
 }
 check(cursor==data.len()&&mains==1&&lock_count==if action==13{1}else{0})?;
 let mut used=[0u64;3];for (i,mint,before)in tracked{let after=token_balance(&a[i],actor.key)?.ok_or(fail())?;check(after.0==mint)?;let n=before.saturating_sub(after.1);let kind=if mint==key(&d,104)?{0}else if mint==key(&d,168)?{1}else{2};used[kind]=used[kind].checked_add(n).ok_or(fail())?;}
 for (i,(per,total))in [(20_000_000u64,100_000_000u64),(2000,10000),(1_000_000_000_000_000,2_000_000_000_000_000)].iter().enumerate(){let sum=u64at(&d,256+i*8)?.checked_add(used[i]).ok_or(fail())?;check(used[i]<=*per&&sum<=*total)?;put(&mut d,256+i*8,sum);}
 check(actor.lamports()>=original)?;let returned=actor.lamports()-original;check(returned<=funding)?;let cost=funding-returned;let total=u64at(&d,280)?.checked_add(cost).ok_or(fail())?;check(total<=MAX_NATIVE)?;transfer(actor,relay,system,returned,Some(seeds))?;put(&mut d,280,total);put(&mut d,288,0);let nonce=u64at(&d,240)?.checked_add(1).ok_or(fail())?;put(&mut d,240,nonce);let operations=u64at(&d,248)?+1;put(&mut d,248,operations);p.try_borrow_mut_data()?.copy_from_slice(&d);Ok(())
}
