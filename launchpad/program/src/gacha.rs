use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, TransferChecked};
use switchboard_on_demand::{RandomnessAccountData, DEFAULT_DEVNET_QUEUE, ON_DEMAND_DEVNET_PID};
use crate::{Config, Card, AVAILABLE, CAPACITY, DECIMALS, LaunchError, assign_nft};

pub const DRAW_PRICE: u64 = 5_000_000;
pub const DRAW_TIMEOUT: i64 = 300;
pub const DRAW_PENDING: u8 = 0;
pub const DRAW_COMPLETE: u8 = 1;
pub const DRAW_REFUNDED: u8 = 2;

#[account]
pub struct DrawTicket {
    pub config: Pubkey,
    pub user: Pubkey,
    pub nonce: u64,
    pub available: u128,
    pub created_at: i64,
    pub expires_at: i64,
    pub status: u8,
    pub result_index: u16,
    pub randomness: [u8;32],
    pub bump: u8,
    pub oracle: Pubkey,
    pub seed_slot: u64,
}

// Uniform rank over the immutable request snapshot; rejection avoids modulo bias.
pub fn select_index(available:u128,randomness:&[u8;32]) -> Result<u16> {
    require!(available != 0 && available >> CAPACITY == 0, GachaError::Inventory);
    require!(*randomness != [0;32], GachaError::Randomness);
    let count=available.count_ones() as u64;
    let ceiling=u64::MAX-(u64::MAX % count);
    let mut rank=None;
    for word in randomness.chunks_exact(8) {
        let value=u64::from_le_bytes(word.try_into().map_err(|_|error!(GachaError::Randomness))?);
        if value<ceiling {rank=Some(value % count);break;}
    }
    let mut rank=rank.ok_or(GachaError::Randomness)?;
    for index in 0..CAPACITY {
        if available & (1u128 << index) != 0 {if rank==0 {return Ok(index)}rank-=1;}
    }
    err!(GachaError::Inventory)
}

pub fn request(ctx:Context<RequestDraw>,nonce:u64) -> Result<()> {
    // Fail closed in the default build until the verified network oracle adapter exists.
    require!(cfg!(feature="local-randomness"),GachaError::LocalOnly);
    request_bound(ctx,nonce,Pubkey::default(),0)
}

pub fn read_oracle(info:&AccountInfo,authority:Pubkey)->Result<(u64,u64,[u8;32])>{
    require_keys_eq!(*info.owner,Pubkey::new_from_array(ON_DEMAND_DEVNET_PID.to_bytes()),GachaError::Oracle);
    let bytes=info.try_borrow_data()?;
    let data=RandomnessAccountData::parse(bytes).map_err(|_|error!(GachaError::Oracle))?;
    require!(data.queue.to_bytes()==DEFAULT_DEVNET_QUEUE.to_bytes() && data.authority.to_bytes()==authority.to_bytes(),GachaError::Oracle);
    Ok((data.seed_slot,data.reveal_slot,data.value))
}
pub fn request_oracle(ctx:Context<RequestDraw>,nonce:u64)->Result<()>{
    let info=ctx.remaining_accounts.first().ok_or(GachaError::Oracle)?;
    let (seed,reveal,_)=read_oracle(info,ctx.accounts.config.admin)?;
    require!(seed.checked_add(1)==Some(Clock::get()?.slot) && reveal==0,GachaError::Oracle);
    let key=info.key();
    request_bound(ctx,nonce,key,seed)
}
fn request_bound(ctx:Context<RequestDraw>,nonce:u64,oracle:Pubkey,seed_slot:u64)->Result<()>{
    let cfg=&mut ctx.accounts.config;
    require!(!cfg.paused,LaunchError::Paused);
    require!(cfg.active_draw==Pubkey::default(),GachaError::Busy);
    require!(cfg.available!=0 && cfg.available >> CAPACITY == 0,GachaError::Inventory);
    require!(nonce==cfg.draw_sequence,GachaError::Sequence);
    let now=Clock::get()?.unix_timestamp;
    ctx.accounts.ticket.set_inner(DrawTicket {config:cfg.key(),user:ctx.accounts.user.key(),nonce,available:cfg.available,
        created_at:now,expires_at:now.checked_add(DRAW_TIMEOUT).ok_or(GachaError::Sequence)?,status:DRAW_PENDING,
        result_index:u16::MAX,randomness:[0;32],bump:ctx.bumps.ticket,oracle,seed_slot});
    token::transfer_checked(CpiContext::new(ctx.accounts.token_program.key(),TransferChecked {
        from:ctx.accounts.user_quote.to_account_info(),mint:ctx.accounts.quote_mint.to_account_info(),
        to:ctx.accounts.escrow.to_account_info(),authority:ctx.accounts.user.to_account_info(),
    }),DRAW_PRICE,DECIMALS)?;
    cfg.active_draw=ctx.accounts.ticket.key();cfg.draw_sequence=cfg.draw_sequence.checked_add(1).ok_or(GachaError::Sequence)?;
    emit!(DrawChanged {ticket:ctx.accounts.ticket.key(),user:ctx.accounts.user.key(),status:DRAW_PENDING,index:u16::MAX});
    Ok(())
}
fn pay<'info>(ticket:&Account<'info,DrawTicket>,escrow:&Account<'info,TokenAccount>,mint:&Account<'info,Mint>,to:&Account<'info,TokenAccount>,program:&Program<'info,Token>) -> Result<()> {
    let nonce=ticket.nonce.to_le_bytes();
    let seeds:&[&[u8]]=&[b"draw",ticket.config.as_ref(),&nonce,&[ticket.bump]];
    token::transfer_checked(CpiContext::new(program.key(),TransferChecked {from:escrow.to_account_info(),mint:mint.to_account_info(),to:to.to_account_info(),authority:ticket.to_account_info()}).with_signer(&[seeds]),DRAW_PRICE,DECIMALS)
}
pub fn fulfill_local(ctx:Context<FulfillLocalDraw>,randomness:[u8;32]) -> Result<()> {
    require!(cfg!(feature="local-randomness"),GachaError::LocalOnly);
    require!(ctx.accounts.ticket.oracle==Pubkey::default(),GachaError::Oracle);
    settle(ctx,randomness)
}
pub fn fulfill_oracle(ctx:Context<FulfillLocalDraw>)->Result<()>{
    let info=ctx.remaining_accounts.first().ok_or(GachaError::Oracle)?;
    let t=&ctx.accounts.ticket;
    require!(t.oracle!=Pubkey::default() && t.oracle==info.key(),GachaError::Oracle);
    let (seed,reveal,value)=read_oracle(info,ctx.accounts.config.admin)?;
    require!(seed==t.seed_slot && reveal>seed && reveal<=Clock::get()?.slot && value!=[0;32],GachaError::Oracle);
    let entropy=solana_sha256_hasher::hashv(&[b"pab-gacha-v1",t.key().as_ref(),&value]).to_bytes();
    settle(ctx,entropy)
}
fn settle(ctx:Context<FulfillLocalDraw>,randomness:[u8;32])->Result<()>{
    let t=&ctx.accounts.ticket;
    require!(t.status==DRAW_PENDING && ctx.accounts.config.active_draw==t.key(),GachaError::Closed);
    require!(Clock::get()?.unix_timestamp<t.expires_at,GachaError::Expired);
    require!(ctx.accounts.config.available==t.available,GachaError::Inventory);
    let index=select_index(t.available,&randomness)?;
    require!(ctx.accounts.card.index==index && ctx.accounts.card.phase==AVAILABLE,GachaError::Inventory);
    // NFT assignment and payment settle in the same transaction; any failure rolls both back.
    assign_nft(&mut ctx.accounts.card,&ctx.accounts.nft_mint,&ctx.accounts.nft_vault,&ctx.accounts.user_nft,&ctx.accounts.token_program,ctx.accounts.recipient.key(),3)?;
    pay(&ctx.accounts.ticket,&ctx.accounts.escrow,&ctx.accounts.quote_mint,&ctx.accounts.treasury,&ctx.accounts.token_program)?;
    ctx.accounts.config.available &= !(1u128<<index);ctx.accounts.config.active_draw=Pubkey::default();
    ctx.accounts.ticket.status=DRAW_COMPLETE;ctx.accounts.ticket.result_index=index;ctx.accounts.ticket.randomness=randomness;
    emit!(DrawChanged {ticket:ctx.accounts.ticket.key(),user:ctx.accounts.recipient.key(),status:DRAW_COMPLETE,index});
    Ok(())
}
pub fn refund(ctx:Context<RefundDraw>) -> Result<()> {
    let t=&ctx.accounts.ticket;
    require!(t.status==DRAW_PENDING && ctx.accounts.config.active_draw==t.key(),GachaError::Closed);
    require!(Clock::get()?.unix_timestamp>=t.expires_at,GachaError::TooEarly);
    pay(t,&ctx.accounts.escrow,&ctx.accounts.quote_mint,&ctx.accounts.user_quote,&ctx.accounts.token_program)?;
    ctx.accounts.config.active_draw=Pubkey::default();ctx.accounts.ticket.status=DRAW_REFUNDED;
    emit!(DrawChanged {ticket:ctx.accounts.ticket.key(),user:ctx.accounts.ticket.user,status:DRAW_REFUNDED,index:u16::MAX});
    Ok(())
}
#[derive(Accounts)]
#[instruction(nonce:u64)]
pub struct RequestDraw<'info> {
    #[account(mut)] pub user:Signer<'info>,
    #[account(mut,seeds=[b"config"],bump=config.bump,has_one=quote_mint)] pub config:Box<Account<'info,Config>>,
    #[account(init,payer=user,space=240,seeds=[b"draw",config.key().as_ref(),&nonce.to_le_bytes()],bump)] pub ticket:Box<Account<'info,DrawTicket>>,
    pub quote_mint:Box<Account<'info,Mint>>,
    #[account(mut,token::mint=quote_mint,token::authority=user)] pub user_quote:Box<Account<'info,TokenAccount>>,
    #[account(init,payer=user,seeds=[b"draw-vault",ticket.key().as_ref()],bump,token::mint=quote_mint,token::authority=ticket)] pub escrow:Box<Account<'info,TokenAccount>>,
    pub token_program:Program<'info,Token>,
    pub system_program:Program<'info,System>,
}
#[derive(Accounts)]
pub struct FulfillLocalDraw<'info> {
    pub admin:Signer<'info>,
    #[account(mut,seeds=[b"config"],bump=config.bump,has_one=admin,has_one=quote_mint)] pub config:Box<Account<'info,Config>>,
    #[account(mut,seeds=[b"draw",config.key().as_ref(),&ticket.nonce.to_le_bytes()],bump=ticket.bump,has_one=config)] pub ticket:Box<Account<'info,DrawTicket>>,
    #[account(mut,seeds=[b"card",config.key().as_ref(),&card.index.to_le_bytes()],bump=card.bump,has_one=config,has_one=nft_mint)] pub card:Box<Account<'info,Card>>,
    pub nft_mint:Box<Account<'info,Mint>>,
    #[account(mut,seeds=[b"nft-vault",card.key().as_ref()],bump,token::mint=nft_mint,token::authority=card)] pub nft_vault:Box<Account<'info,TokenAccount>>,
    #[account(address=ticket.user)] pub recipient:SystemAccount<'info>,
    #[account(mut,token::mint=nft_mint,token::authority=recipient)] pub user_nft:Box<Account<'info,TokenAccount>>,
    pub quote_mint:Box<Account<'info,Mint>>,
    #[account(mut,seeds=[b"draw-vault",ticket.key().as_ref()],bump,token::mint=quote_mint,token::authority=ticket)] pub escrow:Box<Account<'info,TokenAccount>>,
    #[account(mut,seeds=[b"treasury",config.key().as_ref()],bump,token::mint=quote_mint,token::authority=config)] pub treasury:Box<Account<'info,TokenAccount>>,
    pub token_program:Program<'info,Token>,
}
#[derive(Accounts)]
pub struct RefundDraw<'info> {
    pub caller:Signer<'info>,
    #[account(mut,seeds=[b"config"],bump=config.bump,has_one=quote_mint)] pub config:Box<Account<'info,Config>>,
    #[account(mut,seeds=[b"draw",config.key().as_ref(),&ticket.nonce.to_le_bytes()],bump=ticket.bump,has_one=config)] pub ticket:Box<Account<'info,DrawTicket>>,
    pub quote_mint:Box<Account<'info,Mint>>,
    #[account(mut,seeds=[b"draw-vault",ticket.key().as_ref()],bump,token::mint=quote_mint,token::authority=ticket)] pub escrow:Box<Account<'info,TokenAccount>>,
    #[account(mut,token::mint=quote_mint,token::authority=ticket.user)] pub user_quote:Box<Account<'info,TokenAccount>>,
    pub token_program:Program<'info,Token>,
}
#[event]
pub struct DrawChanged {pub ticket:Pubkey,pub user:Pubkey,pub status:u8,pub index:u16}
#[error_code]
pub enum GachaError {
    #[msg("Local randomness is disabled in this build")] LocalOnly=200,
    #[msg("Another opening is being completed")] Busy,
    #[msg("No eligible inventory or invalid selected card")] Inventory,
    #[msg("Invalid draw sequence")] Sequence,
    #[msg("This draw is already complete or refunded")] Closed,
    #[msg("The draw has expired; refund it instead")] Expired,
    #[msg("The refund deadline has not been reached")] TooEarly,
    #[msg("Invalid local randomness")] Randomness,
    #[msg("Invalid or unbound oracle commitment")] Oracle,
}
