//! Isolated candidate. Not deployed. Fixed routes only; no arbitrary CPI.
use solana_program::{account_info::AccountInfo,entrypoint,entrypoint::ProgramResult,instruction::{Instruction,AccountMeta},program::{invoke,invoke_signed},program_error::ProgramError,pubkey::Pubkey,sysvar::{Sysvar,clock::Clock,rent::Rent}};
entrypoint!(process);
mod bounded_v2;
const CARD:Pubkey=solana_program::pubkey!("AFLpq7kPYdNobghfUDQsrFh2ghEvSGi6cX1JVVwcp2Ti");
const TOKEN:Pubkey=solana_program::pubkey!("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");
const END:i64=1797354000; // 2026-12-15 17:00 UTC, exclusive
const LEN:usize=211;
const MAGIC:&[u8;8]=b"PABSES01";
fn fail()->ProgramError{ProgramError::Custom(701)}
fn check(x:bool)->ProgramResult{if x{Ok(())}else{Err(fail())}}
fn u64at(b:&[u8],o:usize)->Result<u64,ProgramError>{Ok(u64::from_le_bytes(b.get(o..o+8).ok_or(fail())?.try_into().map_err(|_|fail())?))}
fn key(b:&[u8],o:usize)->Result<Pubkey,ProgramError>{Ok(Pubkey::new_from_array(b.get(o..o+32).ok_or(fail())?.try_into().map_err(|_|fail())?))}
fn put(b:&mut[u8],o:usize,n:u64){b[o..o+8].copy_from_slice(&n.to_le_bytes());}
fn state<'a>(id:&Pubkey,p:&AccountInfo<'a>)->Result<Vec<u8>,ProgramError>{check(p.owner==id)?;let d=p.try_borrow_data()?.to_vec();check(d.len()==LEN&&&d[..8]==MAGIC)?;let owner=key(&d,8)?;check(Pubkey::find_program_address(&[b"session",owner.as_ref()],id).0==*p.key)?;Ok(d)}
fn actor_check(id:&Pubkey,p:&AccountInfo,a:&AccountInfo)->Result<u8,ProgramError>{let (address,bump)=Pubkey::find_program_address(&[b"actor",p.key.as_ref()],id);check(address==*a.key&&*a.owner==Pubkey::default()&&a.data_is_empty())?;Ok(bump)}
fn token_amount(a:&AccountInfo,who:&Pubkey,mint:&Pubkey)->Result<u64,ProgramError>{check(*a.owner==TOKEN)?;let d=a.try_borrow_data()?;check(d.len()==165&&key(&d,0)?==*mint&&key(&d,32)?==*who&&d[108]==1&&d[72..76]==[0,0,0,0]&&d[129..133]==[0,0,0,0])?;u64at(&d,64)}
fn transfer<'a>(from:&AccountInfo<'a>,to:&AccountInfo<'a>,system:&AccountInfo<'a>,n:u64,seeds:Option<&[&[u8]]>)->ProgramResult{
 if n==0{return Ok(())}let mut data=2u32.to_le_bytes().to_vec();data.extend(n.to_le_bytes());let ix=Instruction{program_id:Pubkey::default(),accounts:vec![AccountMeta::new(*from.key,true),AccountMeta::new(*to.key,false)],data};
 if let Some(s)=seeds{invoke_signed(&ix,&[from.clone(),to.clone(),system.clone()],&[s])}else{invoke(&ix,&[from.clone(),to.clone(),system.clone()])}
}
pub fn process<'a>(id:&Pubkey,a:&[AccountInfo<'a>],data:&[u8])->ProgramResult{
 let tag=*data.first().ok_or(fail())?;
 #[cfg(feature="devnet-permission")]
 if tag<5{return Err(fail())}
 if tag>=5{return bounded_v2::process_v2(id,a,data)}
 if tag==0 { // one owner approval creates a stable bounded session; no reinitialization/reset
  check(a.len()==7&&data.len()==41)?;let owner=&a[0];let relay=&a[1];let p=&a[2];let actor=&a[3];let cfg=&a[4];let mint=&a[5];let system=&a[6];
  check(owner.is_signer&&relay.is_signer&&owner.key!=relay.key&&*system.key==Pubkey::default()&&*cfg.owner==CARD&&*mint.owner==TOKEN)?;
  let (expected,bump)=Pubkey::find_program_address(&[b"session",owner.key.as_ref()],id);check(expected==*p.key&&p.data_is_empty()&&p.lamports()==0)?;let ab=actor_check(id,p,actor)?;
  let config=cfg.try_borrow_data()?;check(key(&config,40)?==*mint.key)?;drop(config);
  let expiry=u64at(data,1)?;let total=u64at(data,9)?;let per=u64at(data,17)?;let rent_total=u64at(data,25)?;let rent_per=u64at(data,33)?;
  check(expiry<=END as u64&&expiry>Clock::get()?.unix_timestamp as u64&&total>0&&total<=100_000_000&&per>0&&per<=20_000_000&&per<=total&&rent_total>0&&rent_total<=300_000_000&&rent_per>0&&rent_per<=25_000_000&&rent_per<=rent_total)?;
  let mut create=0u32.to_le_bytes().to_vec();create.extend(Rent::get()?.minimum_balance(LEN).to_le_bytes());create.extend((LEN as u64).to_le_bytes());create.extend(id.as_ref());
  let ix=Instruction{program_id:Pubkey::default(),accounts:vec![AccountMeta::new(*relay.key,true),AccountMeta::new(*p.key,true)],data:create};
  invoke_signed(&ix,&[relay.clone(),p.clone(),system.clone()],&[&[b"session",owner.key.as_ref(),&[bump]]])?;
  let mut d=p.try_borrow_mut_data()?;d[..8].copy_from_slice(MAGIC);for(o,k)in[(8,owner.key),(40,relay.key),(72,cfg.key),(104,mint.key)]{d[o..o+32].copy_from_slice(k.as_ref());}
  for(o,n)in[(136,expiry),(144,total),(152,per),(160,0),(168,rent_total),(176,rent_per),(184,0),(200,0)]{put(&mut d,o,n)}
  d[192..196].copy_from_slice(&0u32.to_le_bytes());d[196..200].copy_from_slice(&100u32.to_le_bytes());d[208]=0;d[209]=bump;d[210]=ab;return Ok(())
 }
 check(a.len()>=2)?;
 if tag==2 {check(a.len()==2&&data.len()==1&&a[0].is_signer)?;let d=state(id,&a[1])?;check(key(&d,8)?==*a[0].key)?;a[1].try_borrow_mut_data()?[208]=1;return Ok(())}
 if tag==4 { // recover unsolicited native balance only to the owner after session ends
  check(a.len()==4&&data.len()==1&&a[0].is_signer&&*a[3].key==Pubkey::default())?;let d=state(id,&a[1])?;check(key(&d,8)?==*a[0].key&&(d[208]==1||Clock::get()?.unix_timestamp>=u64at(&d,136)? as i64))?;let bump=actor_check(id,&a[1],&a[2])?;
  return transfer(&a[2],&a[0],&a[3],a[2].lamports(),Some(&[b"actor",a[1].key.as_ref(),&[bump]]));
 }
 if tag==3 { // owner-only token recovery after revocation/expiry, always to owner's account
  check(a.len()==7&&data.len()==9&&a[0].is_signer)?;let d=state(id,&a[1])?;check(key(&d,8)?==*a[0].key&&(d[208]==1||Clock::get()?.unix_timestamp>=u64at(&d,136)? as i64))?;let bump=actor_check(id,&a[1],&a[2])?;
  check(*a[6].key==TOKEN&&a[6].executable&&*a[3].owner==TOKEN)?;token_amount(&a[4],a[2].key,a[3].key)?;token_amount(&a[5],a[0].key,a[3].key)?;
  let mint=a[3].try_borrow_data()?;check(mint.len()==82)?;let decimals=mint[44];drop(mint);
  let mut args=vec![12u8];args.extend(u64at(data,1)?.to_le_bytes());args.push(decimals);
  let ix=Instruction{program_id:TOKEN,accounts:vec![AccountMeta::new(*a[4].key,false),AccountMeta::new_readonly(*a[3].key,false),AccountMeta::new(*a[5].key,false),AccountMeta::new_readonly(*a[2].key,true)],data:args};
  return invoke_signed(&ix,&[a[4].clone(),a[3].clone(),a[5].clone(),a[2].clone(),a[6].clone()],&[&[b"actor",a[1].key.as_ref(),&[bump]]]);
 }
 check(tag==1&&a.len()>=12&&data.len()>=18)?;let relay=&a[0];let p=&a[1];let actor=&a[2];let target=&a[3];let system=&a[4];let inner=&a[5..];let mut d=state(id,p)?;
 check(relay.is_signer&&key(&d,40)?==*relay.key&&d[208]==0&&Clock::get()?.unix_timestamp<u64at(&d,136)? as i64&&*target.key==CARD&&target.executable&&*system.key==Pubkey::default())?;
 let bump=actor_check(id,p,actor)?;let initial_native=actor.lamports();check(*inner[0].key==*actor.key&&key(&d,72)?==*inner[1].key)?;
 let route=data[1];let nonce=u64at(data,2)?;let funding=u64at(data,10)?;check(nonce==u64at(&d,200)?)?;
 let operations=u32::from_le_bytes(d[192..196].try_into().unwrap());check(operations<100&&funding<=u64at(&d,176)?&&u64at(&d,184)?.checked_add(funding).ok_or(fail())?<=u64at(&d,168)?)?;
 let args=&data[18..];let (len,mint_at,quote_at,disc,bytes)=match route{0=>(10,6,7,BUY,8),1=>(9,3,5,OPEN,34),2=>(8,4,6,CLOSE,17),3=>(7,2,3,FAUCET,8),_=>return Err(fail())};
 check(inner.len()==len&&args.len()==bytes&&args[..8]==disc&&*inner[mint_at].key==key(&d,104)?)?;
 if route==2{check(args[16]==0)?}
 let before=token_amount(&inner[quote_at],actor.key,&key(&d,104)?)?;
 let metas=inner.iter().enumerate().map(|(i,x)|if x.is_writable{AccountMeta::new(*x.key,i==0)}else{AccountMeta::new_readonly(*x.key,i==0)}).collect();
 transfer(relay,actor,system,funding,None)?;
 let ix=Instruction{program_id:CARD,accounts:metas,data:args.to_vec()};let mut infos=inner.to_vec();infos.push(target.clone());
 invoke_signed(&ix,&infos,&[&[b"actor",p.key.as_ref(),&[bump]]])?;
 let after=token_amount(&inner[quote_at],actor.key,&key(&d,104)?)?;let used=before.saturating_sub(after);let new_used=u64at(&d,160)?.checked_add(used).ok_or(fail())?;
 check(used<=u64at(&d,152)?&&new_used<=u64at(&d,144)?)?;
 let after_native=actor.lamports();check(after_native>=initial_native)?;let returned=after_native-initial_native;check(returned<=funding)?;let rent_used=funding-returned;let new_rent=u64at(&d,184)?.checked_add(rent_used).ok_or(fail())?;check(new_rent<=u64at(&d,168)?)?;
 transfer(actor,relay,system,returned,Some(&[b"actor",p.key.as_ref(),&[bump]]))?;
 put(&mut d,160,new_used);put(&mut d,184,new_rent);put(&mut d,200,nonce.checked_add(1).ok_or(fail())?);d[192..196].copy_from_slice(&(operations+1).to_le_bytes());p.try_borrow_mut_data()?.copy_from_slice(&d);Ok(())
}

const BUY: [u8;8] = [113, 142, 149, 246, 22, 115, 156, 154];

const OPEN: [u8;8] = [12, 111, 61, 24, 137, 92, 68, 218];

const CLOSE: [u8;8] = [176, 43, 35, 160, 16, 96, 31, 154];

const FAUCET: [u8;8] = [0, 98, 59, 30, 144, 142, 113, 12];
