use anchor_lang::prelude::*;
use anchor_lang::solana_program::{instruction::{Instruction,AccountMeta},program::invoke_signed};
use anchor_spl::token::{self,Mint,Token,TokenAccount,Transfer};
use crate::{Config,Card,Launch,CONVERTED};
const CPMM:Pubkey=pubkey!("DRaycpLY18LhpbydsBWbVJtxpNv9oXPgjRSfpF2bWpYb");
const LOCK:Pubkey=pubkey!("DRay25Usp3YJAi7beckgpGUC7mGJ2cR1AVPxhYfwVCUX");
fn key_at(data:&[u8],offset:usize)->Result<Pubkey>{require!(data.len()>=offset+32,FeeError::Pool);Ok(Pubkey::new_from_array(data[offset..offset+32].try_into().unwrap()))}
pub fn initialize_policy(ctx:Context<InitializeFees>,fee_nft:Pubkey,mode:u8)->Result<()>{
 require!(!ctx.accounts.config.paused,FeeError::Paused);require!(mode<=1,FeeError::Mode);
 require!(ctx.accounts.card.phase==CONVERTED,FeeError::Pool);
 require_keys_eq!(ctx.accounts.launch.creator,ctx.accounts.creator.key(),FeeError::Owner);
 let data=ctx.accounts.pool.try_borrow_data()?;
 require_keys_eq!(key_at(&data,8)?,pubkey!("EsTevfacYXpuho5VBuzBjDZi8dtWidGnXoSYAr8krTvz"),FeeError::Pool);
 require_keys_eq!(key_at(&data,40)?,ctx.accounts.creator.key(),FeeError::Owner);
 require_keys_eq!(key_at(&data,168)?,ctx.accounts.mint_a.key(),FeeError::Pool);
 require_keys_eq!(key_at(&data,200)?,ctx.accounts.mint_b.key(),FeeError::Pool);
 let coin=ctx.accounts.card.coin_mint;let quote=ctx.accounts.config.quote_mint;
 let a=ctx.accounts.mint_a.key();let b=ctx.accounts.mint_b.key();
 require!((a==coin&&b==quote)||(a==quote&&b==coin),FeeError::Pool);
 ctx.accounts.policy.set_inner(FeePolicy{card:ctx.accounts.card.key(),creator:ctx.accounts.creator.key(),project:ctx.accounts.config.admin,pool:ctx.accounts.pool.key(),coin,coin_pool:key_at(&data,if a==coin{72}else{104})?,mint_a:a,mint_b:b,fee_nft,mode,bump:ctx.bumps.policy,total_a:0,total_b:0,project_paid_a:0,project_paid_b:0,beneficiary_paid_a:0,beneficiary_paid_b:0});Ok(())
}
pub fn harvest<'info>(ctx:Context<'info, HarvestFees<'info>>)->Result<()>{
 let r=ctx.remaining_accounts;require!(r.len()==18,FeeError::Accounts);
 let p=&ctx.accounts.policy;
 require_keys_eq!(r[1].key(),p.key(),FeeError::Owner);require_keys_eq!(r[6].key(),p.pool,FeeError::Pool);
 require_keys_eq!(r[8].key(),ctx.accounts.vault_a.key(),FeeError::Destination);require_keys_eq!(r[9].key(),ctx.accounts.vault_b.key(),FeeError::Destination);
 require_keys_eq!(r[12].key(),p.mint_a,FeeError::Pool);require_keys_eq!(r[13].key(),p.mint_b,FeeError::Pool);
 require_keys_eq!(*r[3].owner,LOCK,FeeError::Pool);let lock=r[3].try_borrow_data()?;
 require_keys_eq!(key_at(&lock,64)?,p.pool,FeeError::Pool);require_keys_eq!(key_at(&lock,96)?,p.fee_nft,FeeError::Pool);drop(lock);
 let before_a=ctx.accounts.vault_a.amount;let before_b=ctx.accounts.vault_b.amount;
 let mut data=vec![8,30,51,199,209,184,247,133];data.extend_from_slice(&u64::MAX.to_le_bytes());
 let ix=Instruction{program_id:LOCK,accounts:r.iter().enumerate().map(|(i,a)|AccountMeta{pubkey:a.key(),is_signer:i==1,is_writable:a.is_writable}).collect(),data};
 let card=p.card;let bump=[p.bump];let seeds:&[&[u8]]=&[b"fees",card.as_ref(),&bump];
 let mut infos=r.to_vec();infos.push(ctx.accounts.lock_program.to_account_info());invoke_signed(&ix,&infos,&[seeds])?;
 ctx.accounts.vault_a.reload()?;ctx.accounts.vault_b.reload()?;
 let a=ctx.accounts.vault_a.amount.checked_sub(before_a).ok_or(FeeError::Arithmetic)?;let b=ctx.accounts.vault_b.amount.checked_sub(before_b).ok_or(FeeError::Arithmetic)?;
 let p=&mut ctx.accounts.policy;p.total_a=p.total_a.checked_add(a).ok_or(FeeError::Arithmetic)?;p.total_b=p.total_b.checked_add(b).ok_or(FeeError::Arithmetic)?;
 emit!(FeesCollected{policy:p.key(),amount_a:a,amount_b:b});Ok(())
}
fn account(info:&AccountInfo)->Result<TokenAccount>{require_keys_eq!(*info.owner,token::ID,FeeError::Destination);TokenAccount::try_deserialize(&mut &info.try_borrow_data()?[..])}
fn transfer<'info>(program:AccountInfo<'info>,from:AccountInfo<'info>,to:AccountInfo<'info>,authority:AccountInfo<'info>,seeds:&[&[u8]],amount:u64)->Result<()>{if amount>0{token::transfer(CpiContext::new(program.key(),Transfer{from,to,authority}).with_signer(&[seeds]),amount)?;}Ok(())}
pub fn distribute<'info>(ctx:Context<'info, DistributeFees<'info>>)->Result<()>{
 let p=&ctx.accounts.policy;let target_a=(p.total_a as u128*6/100)as u64;let target_b=(p.total_b as u128*6/100)as u64;
 let project_a=target_a.checked_sub(p.project_paid_a).ok_or(FeeError::Arithmetic)?;let project_b=target_b.checked_sub(p.project_paid_b).ok_or(FeeError::Arithmetic)?;
 let available_a=p.total_a.checked_sub(target_a).and_then(|n|n.checked_sub(p.beneficiary_paid_a)).ok_or(FeeError::Arithmetic)?;
 let available_b=p.total_b.checked_sub(target_b).and_then(|n|n.checked_sub(p.beneficiary_paid_b)).ok_or(FeeError::Arithmetic)?;
 require!(ctx.accounts.vault_a.amount>=project_a+available_a&&ctx.accounts.vault_b.amount>=project_b+available_b,FeeError::Arithmetic);
 let r=ctx.remaining_accounts;let mut payouts:Vec<(usize,usize,u64,u64)>=vec![];
 if p.mode==0{
  require!(r.len()==2,FeeError::Accounts);
  for(i,mint)in[p.mint_a,p.mint_b].iter().enumerate(){let a=account(&r[i])?;require!(a.owner==p.creator&&a.mint==*mint,FeeError::Destination);}
  payouts.push((0,1,available_a,available_b));
 }else{
  require!(!r.is_empty()&&r.len()%3==0&&r.len()<=24,FeeError::Accounts);
  let held=if p.coin==p.mint_a{ctx.accounts.vault_a.amount}else{ctx.accounts.vault_b.amount};
  let free=ctx.accounts.coin_mint.supply.checked_sub(ctx.accounts.pool_coin.amount).and_then(|n|n.checked_sub(held)).ok_or(FeeError::Arithmetic)?;
  require!(free>0,FeeError::Holders);let mut sum=0u64;let mut seen=std::collections::BTreeSet::new();
  for i in(0..r.len()).step_by(3){
   require!(seen.insert(r[i].key())&&r[i].key()!=ctx.accounts.pool_coin.key()&&r[i].key()!=ctx.accounts.vault_a.key()&&r[i].key()!=ctx.accounts.vault_b.key(),FeeError::Holders);
   let holding=account(&r[i])?;require!(holding.mint==p.coin&&holding.amount>0,FeeError::Holders);sum=sum.checked_add(holding.amount).ok_or(FeeError::Arithmetic)?;
   for(j,mint)in[p.mint_a,p.mint_b].iter().enumerate(){let a=account(&r[i+1+j])?;require!(a.owner==holding.owner&&a.mint==*mint,FeeError::Destination);}
   payouts.push((i+1,i+2,(available_a as u128*holding.amount as u128/free as u128)as u64,(available_b as u128*holding.amount as u128/free as u128)as u64));
  }require!(sum==free,FeeError::Holders);
 }
 let card=p.card;let bump=[p.bump];let seeds:&[&[u8]]=&[b"fees",card.as_ref(),&bump];let authority=p.to_account_info();let program=ctx.accounts.token_program.to_account_info();
 transfer(program.clone(),ctx.accounts.vault_a.to_account_info(),ctx.accounts.project_a.to_account_info(),authority.clone(),seeds,project_a)?;
 transfer(program.clone(),ctx.accounts.vault_b.to_account_info(),ctx.accounts.project_b.to_account_info(),authority.clone(),seeds,project_b)?;
 let mut paid_a=0u64;let mut paid_b=0u64;
 for(a,b,amount_a,amount_b)in payouts{transfer(program.clone(),ctx.accounts.vault_a.to_account_info(),r[a].clone(),authority.clone(),seeds,amount_a)?;transfer(program.clone(),ctx.accounts.vault_b.to_account_info(),r[b].clone(),authority.clone(),seeds,amount_b)?;paid_a=paid_a.checked_add(amount_a).ok_or(FeeError::Arithmetic)?;paid_b=paid_b.checked_add(amount_b).ok_or(FeeError::Arithmetic)?;}
 let p=&mut ctx.accounts.policy;p.project_paid_a=target_a;p.project_paid_b=target_b;p.beneficiary_paid_a=p.beneficiary_paid_a.checked_add(paid_a).ok_or(FeeError::Arithmetic)?;p.beneficiary_paid_b=p.beneficiary_paid_b.checked_add(paid_b).ok_or(FeeError::Arithmetic)?;
 emit!(FeesDistributed{policy:p.key(),beneficiary_a:paid_a,beneficiary_b:paid_b,project_a,project_b});Ok(())
}
#[account]pub struct FeePolicy{pub card:Pubkey,pub creator:Pubkey,pub project:Pubkey,pub pool:Pubkey,pub coin:Pubkey,pub coin_pool:Pubkey,pub mint_a:Pubkey,pub mint_b:Pubkey,pub fee_nft:Pubkey,pub mode:u8,pub bump:u8,pub total_a:u64,pub total_b:u64,pub project_paid_a:u64,pub project_paid_b:u64,pub beneficiary_paid_a:u64,pub beneficiary_paid_b:u64}
#[derive(Accounts)]pub struct InitializeFees<'info>{
 #[account(mut)]pub creator:Signer<'info>,pub config:Account<'info,Config>,
 #[account(has_one=config)]pub card:Account<'info,Card>,
 #[account(seeds=[b"launch",card.key().as_ref()],bump)]pub launch:Account<'info,Launch>,
 /// CHECK: fixed devnet program owner and pool mints/vaults validated.
 #[account(owner=CPMM)]pub pool:UncheckedAccount<'info>,
 pub mint_a:Account<'info,Mint>,pub mint_b:Account<'info,Mint>,
 #[account(init,payer=creator,space=400,seeds=[b"fees",card.key().as_ref()],bump)]pub policy:Account<'info,FeePolicy>,
 #[account(init,payer=creator,seeds=[b"fee-vault-a",policy.key().as_ref()],bump,token::mint=mint_a,token::authority=policy)]pub vault_a:Account<'info,TokenAccount>,
 #[account(init,payer=creator,seeds=[b"fee-vault-b",policy.key().as_ref()],bump,token::mint=mint_b,token::authority=policy)]pub vault_b:Account<'info,TokenAccount>,
 pub token_program:Program<'info,Token>,pub system_program:Program<'info,System>,
}
#[derive(Accounts)]pub struct HarvestFees<'info>{
 pub caller:Signer<'info>,
 #[account(mut,seeds=[b"fees",policy.card.as_ref()],bump=policy.bump)]pub policy:Account<'info,FeePolicy>,
 #[account(mut,seeds=[b"fee-vault-a",policy.key().as_ref()],bump,token::authority=policy)]pub vault_a:Account<'info,TokenAccount>,
 #[account(mut,seeds=[b"fee-vault-b",policy.key().as_ref()],bump,token::authority=policy)]pub vault_b:Account<'info,TokenAccount>,
 /// CHECK: fixed executable Raydium devnet locking program.
 #[account(address=LOCK,executable)]pub lock_program:UncheckedAccount<'info>,
}
#[derive(Accounts)]pub struct DistributeFees<'info>{
 pub caller:Signer<'info>,
 #[account(mut,seeds=[b"fees",policy.card.as_ref()],bump=policy.bump)]pub policy:Account<'info,FeePolicy>,
 #[account(mut,seeds=[b"fee-vault-a",policy.key().as_ref()],bump,token::authority=policy)]pub vault_a:Account<'info,TokenAccount>,
 #[account(mut,seeds=[b"fee-vault-b",policy.key().as_ref()],bump,token::authority=policy)]pub vault_b:Account<'info,TokenAccount>,
 #[account(mut,constraint=project_a.owner==policy.project&&project_a.mint==policy.mint_a@FeeError::Destination)]pub project_a:Account<'info,TokenAccount>,
 #[account(mut,constraint=project_b.owner==policy.project&&project_b.mint==policy.mint_b@FeeError::Destination)]pub project_b:Account<'info,TokenAccount>,
 #[account(address=policy.coin)]pub coin_mint:Account<'info,Mint>,
 #[account(address=policy.coin_pool,token::mint=coin_mint)]pub pool_coin:Account<'info,TokenAccount>,
 pub token_program:Program<'info,Token>,
}
#[event]pub struct FeesCollected{pub policy:Pubkey,pub amount_a:u64,pub amount_b:u64}
#[event]pub struct FeesDistributed{pub policy:Pubkey,pub beneficiary_a:u64,pub beneficiary_b:u64,pub project_a:u64,pub project_b:u64}
#[error_code]pub enum FeeError{#[msg("Invalid pool or lock")]Pool,#[msg("Wrong fee owner")]Owner,#[msg("Invalid fee mode")]Mode,#[msg("Invalid fee destination")]Destination,#[msg("Invalid fee accounts")]Accounts,#[msg("All circulating coin accounts are required, once each")]Holders,#[msg("Invalid fee arithmetic")]Arithmetic,#[msg("New fee policy is paused")]Paused}
