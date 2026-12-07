use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, TransferChecked};
use crate::{Config,Card,CONVERTED,DECIMALS,LaunchError};

#[cfg(all(feature="devnet-perps",any(feature="local-perps",feature="local-randomness")))]
compile_error!("devnet-perps cannot include simulator price/randomness features");

pub const FUND_SCALE:i128=1_000_000_000_000;
pub const MAX_OI:u64=100_000_000;
pub const MAX_AGE:i64=60;
pub const CAMPAIGN_CLOSE:i64=1797354000; // End of Dec 15 Bangkok, exclusive.
fn trading_open()->Result<()>{require!(Clock::get()?.unix_timestamp<CAMPAIGN_CLOSE,PerpError::CampaignClosed);Ok(())}
fn final_price_valid(m:&PerpMarket)->bool{m.price>0&&m.price_time<CAMPAIGN_CLOSE&&CAMPAIGN_CLOSE-m.price_time<=MAX_AGE}
fn settlement_time(m:&PerpMarket)->Result<i64>{let now=Clock::get()?.unix_timestamp;if now<CAMPAIGN_CLOSE{fresh(m)?;return Ok(now)}require!(final_price_valid(m),PerpError::MissingFinalPrice);Ok(CAMPAIGN_CLOSE)}
#[account]
pub struct PerpMarket {
 pub config:Pubkey, pub card:Pubkey, pub price_authority:Pubkey,
 pub price:u64,pub price_time:i64,pub sequence:u64,pub long_oi:u64,pub short_oi:u64,pub reserved:u64,
 pub funding_index:i128,pub funding_remainder:i128,pub funding_time:i64,pub next_position:u64,pub bump:u8,
}
#[account]
pub struct PerpPosition {
 pub market:Pubkey,pub trader:Pubkey,pub nonce:u64,pub margin:u64,pub notional:u64,pub entry_price:u64,
 pub entry_funding:i128,pub opened_at:i64,pub side:u8,pub status:u8,pub paid:u64,pub closed_at:i64,pub bump:u8,
}
fn local()->Result<()>{require!(cfg!(feature="local-perps")||cfg!(feature="devnet-perps"),PerpError::LocalOnly);Ok(())}
fn fresh(m:&PerpMarket)->Result<()>{let now=Clock::get()?.unix_timestamp;require!(m.price>0&&m.price_time<=now&&now-m.price_time<=MAX_AGE,PerpError::Stale);Ok(())}
pub fn accrue(m:&mut PerpMarket,now:i64)->Result<()> {
 require!(now>=m.funding_time,PerpError::Clock);
 let total=m.long_oi+m.short_oi;
 let rate=if total==0{0}else{(m.long_oi as i128-m.short_oi as i128)*10/total as i128};
 let numerator=rate*(now-m.funding_time) as i128*FUND_SCALE+m.funding_remainder;
 let divisor=10_000i128*3600;
 m.funding_index=m.funding_index.checked_add(numerator/divisor).ok_or(PerpError::Arithmetic)?;
 m.funding_remainder=numerator%divisor;m.funding_time=now;Ok(())
}
pub fn value(p:&PerpPosition,m:&PerpMarket)->Result<(u64,bool,bool)> {
 let direction=if p.side==0{1i128}else{-1i128};
 let movement=direction*(m.price as i128-p.entry_price as i128);
 let product=p.notional as i128*movement;
 // Positive amounts round down; losses round away from zero.
 let pnl=if product>=0{product/p.entry_price as i128}else{-((-product+p.entry_price as i128-1)/p.entry_price as i128)};
 let funding_product=p.notional as i128*(m.funding_index-p.entry_funding)*direction;
 let funding=if funding_product>=0{(funding_product+FUND_SCALE-1)/FUND_SCALE}else{-((-funding_product)/FUND_SCALE)};
 let equity=(p.margin as i128).checked_add(pnl).and_then(|x|x.checked_sub(funding)).ok_or(PerpError::Arithmetic)?;
 let ceiling=p.margin+p.notional;let maintenance=(p.notional+19)/20;
 Ok((equity.clamp(0,ceiling as i128) as u64,equity<=maintenance as i128,equity>=ceiling as i128))
}
pub fn initialize_market(ctx:Context<InitializePerps>)->Result<()> {
 local()?;trading_open()?;require!(!ctx.accounts.config.paused,LaunchError::Paused);require!(ctx.accounts.card.phase==CONVERTED,LaunchError::Phase);
 ctx.accounts.market.set_inner(PerpMarket{config:ctx.accounts.config.key(),card:ctx.accounts.card.key(),price_authority:ctx.accounts.admin.key(),price:0,price_time:0,sequence:0,long_oi:0,short_oi:0,reserved:0,funding_index:0,funding_remainder:0,funding_time:Clock::get()?.unix_timestamp,next_position:0,bump:ctx.bumps.market});Ok(())
}
pub fn publish(ctx:Context<PublishPerpPrice>,price:u64,observed_at:i64,sequence:u64)->Result<()> {
 local()?;trading_open()?;let now=Clock::get()?.unix_timestamp;let m=&mut ctx.accounts.market;
 require!(price>0&&price<=1_000_000_000_000_000&&observed_at<=now&&now-observed_at<=MAX_AGE&&observed_at>=m.price_time,PerpError::Stale);
 require!(sequence==m.sequence.checked_add(1).ok_or(PerpError::Arithmetic)?,PerpError::Sequence);
 accrue(m,now)?;m.price=price;m.price_time=observed_at;m.sequence=sequence;Ok(())
}
pub fn fund(ctx:Context<FundPerps>,amount:u64)->Result<()> {
 local()?;trading_open()?;
 if cfg!(feature="devnet-perps"){require_keys_eq!(ctx.accounts.user.key(),ctx.accounts.config.admin,PerpError::ReserveAuthority);}
 require!(amount>0&&amount<=100_000_000,PerpError::Limits);
 token::transfer_checked(CpiContext::new(ctx.accounts.token_program.key(),TransferChecked{from:ctx.accounts.user_quote.to_account_info(),mint:ctx.accounts.quote_mint.to_account_info(),to:ctx.accounts.vault.to_account_info(),authority:ctx.accounts.user.to_account_info()}),amount,DECIMALS)
}
pub fn open_position(ctx:Context<OpenPerp>,nonce:u64,side:u8,margin:u64,leverage:u8,expected_price:u64)->Result<()> {
 local()?;trading_open()?;require!(!ctx.accounts.config.paused,LaunchError::Paused);let m=&mut ctx.accounts.market;fresh(m)?;
 require!(m.price==expected_price,PerpError::Price);require!(nonce==m.next_position,PerpError::Sequence);
 require!(side<=1&&(1..=3).contains(&leverage)&&(1_000_000..=20_000_000).contains(&margin),PerpError::Limits);
 let notional=margin*leverage as u64;require!(m.long_oi+m.short_oi+notional<=MAX_OI,PerpError::Limits);
 let liability=margin+notional;require!(ctx.accounts.vault.amount.checked_add(margin).ok_or(PerpError::Arithmetic)?>=m.reserved.checked_add(liability).ok_or(PerpError::Arithmetic)?,PerpError::Reserve);
 accrue(m,Clock::get()?.unix_timestamp)?;
 ctx.accounts.position.set_inner(PerpPosition{market:m.key(),trader:ctx.accounts.user.key(),nonce,margin,notional,entry_price:m.price,entry_funding:m.funding_index,opened_at:Clock::get()?.unix_timestamp,side,status:0,paid:0,closed_at:0,bump:ctx.bumps.position});
 token::transfer_checked(CpiContext::new(ctx.accounts.token_program.key(),TransferChecked{from:ctx.accounts.user_quote.to_account_info(),mint:ctx.accounts.quote_mint.to_account_info(),to:ctx.accounts.vault.to_account_info(),authority:ctx.accounts.user.to_account_info()}),margin,DECIMALS)?;
 if side==0{m.long_oi+=notional}else{m.short_oi+=notional};m.reserved+=liability;m.next_position+=1;Ok(())
}
pub fn settle(ctx:Context<SettlePerp>,expected_price:u64,keeper:bool)->Result<()> {
 let m=&mut ctx.accounts.market;let p=&mut ctx.accounts.position;require!(p.status==0,PerpError::Closed);
 // Zero is an explicit request to void a demo position only when the final
 // reference is absent. It is never accepted as a fabricated market price.
 let voided=Clock::get()?.unix_timestamp>=CAMPAIGN_CLOSE&&!final_price_valid(m)&&expected_price==0&&!keeper;
 let effective_at=if voided{CAMPAIGN_CLOSE}else{settlement_time(m)?};
 if !voided{require!(m.price==expected_price,PerpError::Price);}
 accrue(m,effective_at)?;let (paid,liquidated,capped)=if voided{(p.margin,false,false)}else{value(p,m)?};
 if keeper{require!(liquidated||capped,PerpError::Healthy)}else{require_keys_eq!(ctx.accounts.caller.key(),p.trader,PerpError::Owner)};
 let seeds:&[&[u8]]=&[b"perp-market",m.card.as_ref(),&[m.bump]];
 token::transfer_checked(CpiContext::new(ctx.accounts.token_program.key(),TransferChecked{from:ctx.accounts.vault.to_account_info(),mint:ctx.accounts.quote_mint.to_account_info(),to:ctx.accounts.trader_quote.to_account_info(),authority:m.to_account_info()}).with_signer(&[seeds]),paid,DECIMALS)?;
 if p.side==0{m.long_oi=m.long_oi.checked_sub(p.notional).ok_or(PerpError::Arithmetic)?}else{m.short_oi=m.short_oi.checked_sub(p.notional).ok_or(PerpError::Arithmetic)?};m.reserved=m.reserved.checked_sub(p.margin+p.notional).ok_or(PerpError::Arithmetic)?;
 p.status=if voided{4}else if liquidated{2}else if capped{3}else{1};p.paid=paid;p.closed_at=Clock::get()?.unix_timestamp;Ok(())
}
#[derive(Accounts)]
pub struct InitializePerps<'info>{
 #[account(mut,address=config.admin)]pub admin:Signer<'info>,
 #[account(seeds=[b"config"],bump=config.bump,has_one=quote_mint)]pub config:Box<Account<'info,Config>>,
 #[account(seeds=[b"card",config.key().as_ref(),&card.index.to_le_bytes()],bump=card.bump,has_one=config)]pub card:Box<Account<'info,Card>>,
 pub quote_mint:Box<Account<'info,Mint>>,
 #[account(init,payer=admin,space=320,seeds=[b"perp-market",card.key().as_ref()],bump)]pub market:Box<Account<'info,PerpMarket>>,
 #[account(init,payer=admin,seeds=[b"perp-vault",market.key().as_ref()],bump,token::mint=quote_mint,token::authority=market)]pub vault:Box<Account<'info,TokenAccount>>,
 pub token_program:Program<'info,Token>,pub system_program:Program<'info,System>,
}
#[derive(Accounts)]
pub struct PublishPerpPrice<'info>{
 #[account(address=market.price_authority)]pub authority:Signer<'info>,
 #[account(mut,seeds=[b"perp-market",market.card.as_ref()],bump=market.bump)]pub market:Box<Account<'info,PerpMarket>>,
}
#[derive(Accounts)]
pub struct FundPerps<'info>{
 pub user:Signer<'info>,
 #[account(seeds=[b"config"],bump=config.bump,has_one=quote_mint)]pub config:Box<Account<'info,Config>>,
 #[account(seeds=[b"perp-market",market.card.as_ref()],bump=market.bump,has_one=config)]pub market:Box<Account<'info,PerpMarket>>,
 pub quote_mint:Box<Account<'info,Mint>>,
 #[account(mut,seeds=[b"perp-vault",market.key().as_ref()],bump,token::mint=quote_mint,token::authority=market)]pub vault:Box<Account<'info,TokenAccount>>,
 #[account(mut,token::mint=quote_mint,token::authority=user)]pub user_quote:Box<Account<'info,TokenAccount>>,
 pub token_program:Program<'info,Token>,
}
#[derive(Accounts)]
#[instruction(nonce:u64)]
pub struct OpenPerp<'info>{
 #[account(mut)]pub user:Signer<'info>,
 #[account(seeds=[b"config"],bump=config.bump,has_one=quote_mint)]pub config:Box<Account<'info,Config>>,
 #[account(mut,seeds=[b"perp-market",market.card.as_ref()],bump=market.bump,has_one=config)]pub market:Box<Account<'info,PerpMarket>>,
 pub quote_mint:Box<Account<'info,Mint>>,
 #[account(mut,seeds=[b"perp-vault",market.key().as_ref()],bump,token::mint=quote_mint,token::authority=market)]pub vault:Box<Account<'info,TokenAccount>>,
 #[account(mut,token::mint=quote_mint,token::authority=user)]pub user_quote:Box<Account<'info,TokenAccount>>,
 #[account(init,payer=user,space=224,seeds=[b"perp-position",market.key().as_ref(),&nonce.to_le_bytes()],bump)]pub position:Box<Account<'info,PerpPosition>>,
 pub token_program:Program<'info,Token>,pub system_program:Program<'info,System>,
}
#[derive(Accounts)]
pub struct SettlePerp<'info>{
 pub caller:Signer<'info>,
 #[account(seeds=[b"config"],bump=config.bump,has_one=quote_mint)]pub config:Box<Account<'info,Config>>,
 #[account(mut,seeds=[b"perp-market",market.card.as_ref()],bump=market.bump,has_one=config)]pub market:Box<Account<'info,PerpMarket>>,
 #[account(mut,seeds=[b"perp-position",market.key().as_ref(),&position.nonce.to_le_bytes()],bump=position.bump,has_one=market)]pub position:Box<Account<'info,PerpPosition>>,
 pub quote_mint:Box<Account<'info,Mint>>,
 #[account(mut,seeds=[b"perp-vault",market.key().as_ref()],bump,token::mint=quote_mint,token::authority=market)]pub vault:Box<Account<'info,TokenAccount>>,
 #[account(mut,token::mint=quote_mint,constraint=trader_quote.owner==position.trader @ PerpError::Owner)]pub trader_quote:Box<Account<'info,TokenAccount>>,
 pub token_program:Program<'info,Token>,
}

// The devnet reserve is project-funded. Its remainder can return only to the
// configuration treasury, after the deadline, without touching reserved payouts.
pub fn withdraw_reserve(ctx:Context<WithdrawPerpReserve>,amount:u64)->Result<()>{
 require!(cfg!(feature="devnet-perps"),PerpError::LocalOnly);
 require!(Clock::get()?.unix_timestamp>=CAMPAIGN_CLOSE,PerpError::ReserveLocked);
 let m=&ctx.accounts.market;
 let free=ctx.accounts.vault.amount.checked_sub(m.reserved).ok_or(PerpError::Reserve)?;
 require!(amount>0&&amount<=free,PerpError::Reserve);
 let seeds:&[&[u8]]=&[b"perp-market",m.card.as_ref(),&[m.bump]];
 token::transfer_checked(CpiContext::new(ctx.accounts.token_program.key(),TransferChecked{
 from:ctx.accounts.vault.to_account_info(),mint:ctx.accounts.quote_mint.to_account_info(),
 to:ctx.accounts.treasury.to_account_info(),authority:ctx.accounts.market.to_account_info()
 }).with_signer(&[seeds]),amount,DECIMALS)
}
#[derive(Accounts)]
pub struct WithdrawPerpReserve<'info>{
 #[account(address=config.admin)]pub admin:Signer<'info>,
 #[account(seeds=[b"config"],bump=config.bump,has_one=quote_mint)]pub config:Box<Account<'info,Config>>,
 #[account(seeds=[b"perp-market",market.card.as_ref()],bump=market.bump,has_one=config)]pub market:Box<Account<'info,PerpMarket>>,
 pub quote_mint:Box<Account<'info,Mint>>,
 #[account(mut,seeds=[b"perp-vault",market.key().as_ref()],bump,token::mint=quote_mint,token::authority=market)]pub vault:Box<Account<'info,TokenAccount>>,
 #[account(mut,seeds=[b"treasury",config.key().as_ref()],bump,token::mint=quote_mint,token::authority=config)]pub treasury:Box<Account<'info,TokenAccount>>,
 pub token_program:Program<'info,Token>,
}

#[error_code]
pub enum PerpError{
 #[msg("Local price adapter is disabled in this build")]LocalOnly=300,
 #[msg("A fresh price is required")]Stale,
 #[msg("Review the changed reference price")]Price,
 #[msg("Position or price sequence changed")]Sequence,
 #[msg("Position limits exceeded")]Limits,
 #[msg("Insufficient free reserve for maximum payout")]Reserve,
 #[msg("Position is already settled")]Closed,
 #[msg("Only the position owner can close it")]Owner,
 #[msg("Position does not require settlement")]Healthy,
 #[msg("Clock must not go backwards")]Clock,
 #[msg("Checked arithmetic failed")]Arithmetic,
 #[msg("This demo market is closed for new risk and price updates")]CampaignClosed,
 #[msg("No valid final price was published before campaign close")]MissingFinalPrice,
 #[msg("Only the project authority funds the devnet reserve")]ReserveAuthority,
 #[msg("Reserve remainder stays locked until the campaign closes")]ReserveLocked,
}
