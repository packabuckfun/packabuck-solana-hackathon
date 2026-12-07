use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, TransferChecked};
use crate::{Config, Card, ASSIGNED, DECIMALS, FAUCET_UNITS, LaunchError};

pub const SALE: u8 = 0;
pub const EXCHANGE: u8 = 1;
pub const OPEN: u8 = 0;
pub const FILLED: u8 = 1;
pub const CANCELLED: u8 = 2;

#[account]
pub struct CardOffer {
    pub config: Pubkey,
    pub card: Pubkey,
    pub maker: Pubkey,
    pub taker: Pubkey,
    pub wanted_card: Pubkey,
    pub nonce: u64,
    pub price: u64,
    pub expires_at: i64,
    pub kind: u8,
    pub status: u8,
    pub bump: u8,
}

pub fn open(ctx: Context<OpenCardOffer>, nonce: u64, kind: u8, price: u64, wanted_card: Pubkey, taker: Pubkey, expires_at: i64) -> Result<()> {
    require!(!ctx.accounts.config.paused, LaunchError::Paused);
    require!(ctx.accounts.card.phase == ASSIGNED && ctx.accounts.maker_nft.amount == 1, LaunchError::Nft);
    require!(kind == SALE || kind == EXCHANGE, MarketError::Terms);
    require!(taker != ctx.accounts.maker.key(), MarketError::SelfTrade);
    let now = Clock::get()?.unix_timestamp;
    require!(expires_at > now && expires_at <= now.checked_add(604800).ok_or(MarketError::Terms)?, MarketError::Deadline);
    if kind == SALE {
        require!(price > 0 && price <= FAUCET_UNITS && wanted_card == Pubkey::default(), MarketError::Terms);
    } else {
        require!(price == 0 && wanted_card != Pubkey::default() && wanted_card != ctx.accounts.card.key(), MarketError::Terms);
    }
    ctx.accounts.offer.set_inner(CardOffer {
        config: ctx.accounts.config.key(), card: ctx.accounts.card.key(), maker: ctx.accounts.maker.key(),
        taker, wanted_card, nonce, price, expires_at, kind, status: OPEN, bump: ctx.bumps.offer,
    });
    token::transfer_checked(CpiContext::new(ctx.accounts.token_program.key(), TransferChecked {
        from: ctx.accounts.maker_nft.to_account_info(), mint: ctx.accounts.nft_mint.to_account_info(),
        to: ctx.accounts.escrow.to_account_info(), authority: ctx.accounts.maker.to_account_info(),
    }), 1, 0)?;
    emit!(CardOfferChanged { offer: ctx.accounts.offer.key(), card: ctx.accounts.card.key(), maker: ctx.accounts.maker.key(), taker: Pubkey::default(), status: OPEN });
    Ok(())
}
fn check_taker(offer: &CardOffer, taker: Pubkey, kind: u8) -> Result<()> {
    require!(offer.status == OPEN && offer.kind == kind, MarketError::Closed);
    require!(Clock::get()?.unix_timestamp < offer.expires_at, MarketError::Expired);
    require!(taker != offer.maker, MarketError::SelfTrade);
    require!(offer.taker == Pubkey::default() || offer.taker == taker, MarketError::Taker);
    Ok(())
}
fn release<'info>(offer: &Account<'info,CardOffer>, escrow: &Account<'info,TokenAccount>, mint: &Account<'info,Mint>, destination: &Account<'info,TokenAccount>, program: &Program<'info,Token>) -> Result<()> {
    require!(escrow.amount == 1, LaunchError::Nft);
    let nonce=offer.nonce.to_le_bytes();
    let seeds: &[&[u8]]=&[b"card-offer",offer.card.as_ref(),offer.maker.as_ref(),&nonce,&[offer.bump]];
    token::transfer_checked(CpiContext::new(program.key(),TransferChecked {
        from:escrow.to_account_info(),mint:mint.to_account_info(),to:destination.to_account_info(),authority:offer.to_account_info(),
    }).with_signer(&[seeds]),1,0)
}
pub fn buy(ctx: Context<BuyCardOffer>, expected_price: u64) -> Result<()> {
    require!(!ctx.accounts.config.paused, LaunchError::Paused);
    require!(ctx.accounts.card.phase == ASSIGNED, LaunchError::Phase);
    check_taker(&ctx.accounts.offer,ctx.accounts.buyer.key(),SALE)?;
    require!(ctx.accounts.offer.price == expected_price, MarketError::Terms);
    token::transfer_checked(CpiContext::new(ctx.accounts.token_program.key(),TransferChecked {
        from:ctx.accounts.buyer_quote.to_account_info(),mint:ctx.accounts.quote_mint.to_account_info(),
        to:ctx.accounts.maker_quote.to_account_info(),authority:ctx.accounts.buyer.to_account_info(),
    }),expected_price,DECIMALS)?;
    release(&ctx.accounts.offer,&ctx.accounts.escrow,&ctx.accounts.nft_mint,&ctx.accounts.buyer_nft,&ctx.accounts.token_program)?;
    ctx.accounts.offer.status=FILLED;
    emit!(CardOfferChanged {offer:ctx.accounts.offer.key(),card:ctx.accounts.card.key(),maker:ctx.accounts.offer.maker,taker:ctx.accounts.buyer.key(),status:FILLED});
    Ok(())
}
pub fn exchange(ctx: Context<AcceptCardExchange>) -> Result<()> {
    require!(!ctx.accounts.config.paused, LaunchError::Paused);
    require!(ctx.accounts.card.phase == ASSIGNED && ctx.accounts.wanted_card.phase == ASSIGNED, LaunchError::Phase);
    check_taker(&ctx.accounts.offer,ctx.accounts.taker.key(),EXCHANGE)?;
    require!(ctx.accounts.taker_wanted_nft.amount == 1, LaunchError::Nft);
    token::transfer_checked(CpiContext::new(ctx.accounts.token_program.key(),TransferChecked {
        from:ctx.accounts.taker_wanted_nft.to_account_info(),mint:ctx.accounts.wanted_mint.to_account_info(),
        to:ctx.accounts.maker_wanted_nft.to_account_info(),authority:ctx.accounts.taker.to_account_info(),
    }),1,0)?;
    release(&ctx.accounts.offer,&ctx.accounts.escrow,&ctx.accounts.nft_mint,&ctx.accounts.taker_nft,&ctx.accounts.token_program)?;
    ctx.accounts.offer.status=FILLED;
    emit!(CardOfferChanged {offer:ctx.accounts.offer.key(),card:ctx.accounts.card.key(),maker:ctx.accounts.offer.maker,taker:ctx.accounts.taker.key(),status:FILLED});
    Ok(())
}
pub fn cancel(ctx: Context<ReturnCardOffer>) -> Result<()> {
    require!(ctx.accounts.offer.status == OPEN, MarketError::Closed);
    // A pause blocks new trades, but never prevents the owner recovering escrow.
    require!(ctx.accounts.caller.key() == ctx.accounts.offer.maker || Clock::get()?.unix_timestamp >= ctx.accounts.offer.expires_at, MarketError::Taker);
    release(&ctx.accounts.offer,&ctx.accounts.escrow,&ctx.accounts.nft_mint,&ctx.accounts.maker_nft,&ctx.accounts.token_program)?;
    ctx.accounts.offer.status=CANCELLED;
    emit!(CardOfferChanged {offer:ctx.accounts.offer.key(),card:ctx.accounts.card.key(),maker:ctx.accounts.offer.maker,taker:Pubkey::default(),status:CANCELLED});
    Ok(())
}

#[derive(Accounts)]
#[instruction(nonce:u64)]
pub struct OpenCardOffer<'info> {
    #[account(mut)] pub maker: Signer<'info>,
    #[account(seeds=[b"config"],bump=config.bump)] pub config: Account<'info,Config>,
    #[account(seeds=[b"card",config.key().as_ref(),&card.index.to_le_bytes()],bump=card.bump,has_one=config,has_one=nft_mint)] pub card: Account<'info,Card>,
    pub nft_mint: Account<'info,Mint>,
    #[account(mut,token::mint=nft_mint,token::authority=maker)] pub maker_nft: Account<'info,TokenAccount>,
    #[account(init,payer=maker,space=256,seeds=[b"card-offer",card.key().as_ref(),maker.key().as_ref(),&nonce.to_le_bytes()],bump)] pub offer: Account<'info,CardOffer>,
    #[account(init,payer=maker,seeds=[b"offer-vault",offer.key().as_ref()],bump,token::mint=nft_mint,token::authority=offer)] pub escrow: Account<'info,TokenAccount>,
    pub token_program: Program<'info,Token>,
    pub system_program: Program<'info,System>,
}
#[derive(Accounts)]
pub struct BuyCardOffer<'info> {
    pub buyer: Signer<'info>,
    #[account(seeds=[b"config"],bump=config.bump,has_one=quote_mint)] pub config: Account<'info,Config>,
    #[account(seeds=[b"card",config.key().as_ref(),&card.index.to_le_bytes()],bump=card.bump,has_one=config,has_one=nft_mint)] pub card: Account<'info,Card>,
    #[account(mut,seeds=[b"card-offer",card.key().as_ref(),offer.maker.as_ref(),&offer.nonce.to_le_bytes()],bump=offer.bump,has_one=config,has_one=card)] pub offer: Account<'info,CardOffer>,
    pub nft_mint: Account<'info,Mint>,
    #[account(mut,seeds=[b"offer-vault",offer.key().as_ref()],bump,token::mint=nft_mint,token::authority=offer)] pub escrow: Account<'info,TokenAccount>,
    #[account(mut,token::mint=nft_mint,token::authority=buyer)] pub buyer_nft: Account<'info,TokenAccount>,
    pub quote_mint: Account<'info,Mint>,
    #[account(mut,token::mint=quote_mint,token::authority=buyer)] pub buyer_quote: Account<'info,TokenAccount>,
    #[account(mut,token::mint=quote_mint,token::authority=offer.maker)] pub maker_quote: Account<'info,TokenAccount>,
    pub token_program: Program<'info,Token>,
}
#[derive(Accounts)]
pub struct AcceptCardExchange<'info> {
    pub taker: Signer<'info>,
    #[account(seeds=[b"config"],bump=config.bump)] pub config: Box<Account<'info,Config>>,
    #[account(seeds=[b"card",config.key().as_ref(),&card.index.to_le_bytes()],bump=card.bump,has_one=config,has_one=nft_mint)] pub card: Box<Account<'info,Card>>,
    #[account(mut,seeds=[b"card-offer",card.key().as_ref(),offer.maker.as_ref(),&offer.nonce.to_le_bytes()],bump=offer.bump,has_one=config,has_one=card,has_one=wanted_card)] pub offer: Box<Account<'info,CardOffer>>,
    pub nft_mint: Box<Account<'info,Mint>>,
    #[account(mut,seeds=[b"offer-vault",offer.key().as_ref()],bump,token::mint=nft_mint,token::authority=offer)] pub escrow: Box<Account<'info,TokenAccount>>,
    #[account(mut,token::mint=nft_mint,token::authority=taker)] pub taker_nft: Box<Account<'info,TokenAccount>>,
    #[account(seeds=[b"card",config.key().as_ref(),&wanted_card.index.to_le_bytes()],bump=wanted_card.bump,has_one=config,constraint=wanted_card.nft_mint==wanted_mint.key())] pub wanted_card: Box<Account<'info,Card>>,
    pub wanted_mint: Box<Account<'info,Mint>>,
    #[account(mut,token::mint=wanted_mint,token::authority=taker)] pub taker_wanted_nft: Box<Account<'info,TokenAccount>>,
    #[account(mut,token::mint=wanted_mint,token::authority=offer.maker)] pub maker_wanted_nft: Box<Account<'info,TokenAccount>>,
    pub token_program: Program<'info,Token>,
}
#[derive(Accounts)]
pub struct ReturnCardOffer<'info> {
    pub caller: Signer<'info>,
    #[account(seeds=[b"config"],bump=config.bump)] pub config: Account<'info,Config>,
    #[account(seeds=[b"card",config.key().as_ref(),&card.index.to_le_bytes()],bump=card.bump,has_one=config,has_one=nft_mint)] pub card: Account<'info,Card>,
    #[account(mut,seeds=[b"card-offer",card.key().as_ref(),offer.maker.as_ref(),&offer.nonce.to_le_bytes()],bump=offer.bump,has_one=config,has_one=card)] pub offer: Account<'info,CardOffer>,
    pub nft_mint: Account<'info,Mint>,
    #[account(mut,seeds=[b"offer-vault",offer.key().as_ref()],bump,token::mint=nft_mint,token::authority=offer)] pub escrow: Account<'info,TokenAccount>,
    #[account(mut,token::mint=nft_mint,token::authority=offer.maker)] pub maker_nft: Account<'info,TokenAccount>,
    pub token_program: Program<'info,Token>,
}
#[event]
pub struct CardOfferChanged {pub offer:Pubkey,pub card:Pubkey,pub maker:Pubkey,pub taker:Pubkey,pub status:u8}
#[error_code]
pub enum MarketError {
    #[msg("Invalid immutable offer terms")] Terms,
    #[msg("Offer is already closed or has a different type")] Closed,
    #[msg("Offer has expired")] Expired,
    #[msg("Use an expiry within seven days")] Deadline,
    #[msg("This account cannot accept or cancel the offer")] Taker,
    #[msg("Cannot trade with the same account")] SelfTrade,
}
