use anchor_lang::prelude::*;
use anchor_spl::token::{self, FreezeAccount, Mint, MintTo, SetAuthority, Token, TokenAccount, TransferChecked};
use token::spl_token::instruction::AuthorityType;
use anchor_lang::solana_program::program_option::COption;
pub mod coin_metadata;
pub mod fees;
pub use fees::*;
pub mod perps;
pub use perps::*;
pub mod gacha;
pub use gacha::*;
pub mod marketplace;
pub use marketplace::*;
pub mod state;
pub use state::*;
include!("program_id.rs");

#[program]
pub mod packabuck_card_launch {
    use super::*;
    pub fn initialize_fees(ctx:Context<InitializeFees>,fee_nft:Pubkey,mode:u8)->Result<()>{fees::initialize_policy(ctx,fee_nft,mode)}
    pub fn harvest_fees<'info>(ctx:Context<'info, HarvestFees<'info>>)->Result<()>{fees::harvest(ctx)}
    pub fn distribute_fees<'info>(ctx:Context<'info, DistributeFees<'info>>)->Result<()>{fees::distribute(ctx)}
    pub fn initialize_perps(ctx: Context<InitializePerps>) -> Result<()> {perps::initialize_market(ctx)}
    pub fn publish_perp_price(ctx: Context<PublishPerpPrice>, price:u64, observed_at:i64, sequence:u64) -> Result<()> {perps::publish(ctx,price,observed_at,sequence)}
    pub fn fund_perps(ctx:Context<FundPerps>, amount:u64) -> Result<()> {perps::fund(ctx,amount)}
    pub fn withdraw_perp_reserve(ctx:Context<WithdrawPerpReserve>,amount:u64)->Result<()> {perps::withdraw_reserve(ctx,amount)}
    pub fn open_perp(ctx:Context<OpenPerp>,nonce:u64,side:u8,margin:u64,leverage:u8,expected_price:u64)->Result<()> {perps::open_position(ctx,nonce,side,margin,leverage,expected_price)}
    pub fn settle_perp(ctx:Context<SettlePerp>,expected_price:u64,keeper:bool)->Result<()> {perps::settle(ctx,expected_price,keeper)}
    pub fn request_draw(ctx: Context<RequestDraw>, nonce: u64) -> Result<()> {gacha::request(ctx,nonce)}
    pub fn fulfill_local_draw(ctx: Context<FulfillLocalDraw>, randomness: [u8;32]) -> Result<()> {gacha::fulfill_local(ctx,randomness)}
    pub fn request_oracle_draw(ctx: Context<RequestDraw>, nonce:u64)->Result<()> {gacha::request_oracle(ctx,nonce)}
    pub fn fulfill_oracle_draw(ctx: Context<FulfillLocalDraw>)->Result<()> {gacha::fulfill_oracle(ctx)}
    pub fn refund_draw(ctx: Context<RefundDraw>) -> Result<()> {gacha::refund(ctx)}
    pub fn open_card_offer(ctx: Context<OpenCardOffer>, nonce: u64, kind: u8, price: u64, wanted_card: Pubkey, taker: Pubkey, expires_at: i64) -> Result<()> {marketplace::open(ctx,nonce,kind,price,wanted_card,taker,expires_at)}
    pub fn buy_card_offer(ctx: Context<BuyCardOffer>, expected_price: u64) -> Result<()> {marketplace::buy(ctx,expected_price)}
    pub fn accept_card_exchange(ctx: Context<AcceptCardExchange>) -> Result<()> {marketplace::exchange(ctx)}
    pub fn return_card_offer(ctx: Context<ReturnCardOffer>) -> Result<()> {marketplace::cancel(ctx)}
    pub fn initialize(ctx: Context<Initialize>) -> Result<()> {
        ctx.accounts.config.set_inner(Config {
            admin: ctx.accounts.admin.key(), quote_mint: ctx.accounts.quote_mint.key(),
            registered: 0, faucet_count: 0, paused: false, bump: ctx.bumps.config,
            available: 0, draw_sequence: 0, active_draw: Pubkey::default(),
        });
        Ok(())
    }
    pub fn set_paused(ctx: Context<AdminConfig>, paused: bool) -> Result<()> {
        ctx.accounts.config.paused = paused;
        Ok(())
    }
    pub fn register_card(ctx: Context<Register>, index: u16, copy_hash: [u8;32], image_hash: [u8;32], name: String, image_uri: String, price: u64) -> Result<()> {
        require!(!ctx.accounts.config.paused, LaunchError::Paused);
        require!(ctx.accounts.config.active_draw == Pubkey::default(), GachaError::Busy);
        validate_registration(index, ctx.accounts.config.registered, &copy_hash, &image_hash, &name, &image_uri, price)?;
        let card = &mut ctx.accounts.card;
        card.set_inner(Card {
            config: ctx.accounts.config.key(), nft_mint: ctx.accounts.nft_mint.key(), copy_hash,
            image_hash, index, phase: AVAILABLE, bump: ctx.bumps.card, price,
            original_name: name, image_uri, first_recipient: Pubkey::default(), acquisition: 0,
            coin_mint: Pubkey::default(),
        });
        ctx.accounts.copy_record.card = card.key();
        let config_key = ctx.accounts.config.key();
        let slot = index.to_le_bytes();
        let seeds: &[&[u8]] = &[b"card", config_key.as_ref(), &slot, &[card.bump]];
        token::mint_to(CpiContext::new(ctx.accounts.token_program.key(), MintTo {
            mint: ctx.accounts.nft_mint.to_account_info(), to: ctx.accounts.nft_vault.to_account_info(),
            authority: card.to_account_info(),
        }).with_signer(&[seeds]), 1)?;
        token::set_authority(CpiContext::new(ctx.accounts.token_program.key(), SetAuthority {
            account_or_mint: ctx.accounts.nft_mint.to_account_info(), current_authority: card.to_account_info(),
        }).with_signer(&[seeds]), AuthorityType::MintTokens, None)?;
        ctx.accounts.config.registered += 1;
        ctx.accounts.config.available |= 1u128 << index;
        emit!(CardRegistered { card: card.key(), nft: card.nft_mint, index });
        Ok(())
    }
    // Release-candidate registration binds immutable Token Metadata before revoking mint authority.
    pub fn register_card_nft<'info>(ctx: Context<'info, Register<'info>>, index: u16, copy_hash: [u8;32], image_hash: [u8;32], name: String, image_uri: String, price: u64) -> Result<()> {
        require!(!ctx.accounts.config.paused, LaunchError::Paused);
        require!(ctx.accounts.config.active_draw == Pubkey::default(), GachaError::Busy);
        validate_registration(index, ctx.accounts.config.registered, &copy_hash, &image_hash, &name, &image_uri, price)?;
        let card = &mut ctx.accounts.card;
        card.set_inner(Card {
            config: ctx.accounts.config.key(), nft_mint: ctx.accounts.nft_mint.key(), copy_hash,
            image_hash, index, phase: AVAILABLE, bump: ctx.bumps.card, price,
            original_name: name, image_uri, first_recipient: Pubkey::default(), acquisition: 0,
            coin_mint: Pubkey::default(),
        });
        ctx.accounts.copy_record.card = card.key();
        let config_key = ctx.accounts.config.key();
        let slot = index.to_le_bytes();
        let seeds: &[&[u8]] = &[b"card", config_key.as_ref(), &slot, &[card.bump]];
        token::mint_to(CpiContext::new(ctx.accounts.token_program.key(), MintTo {
            mint: ctx.accounts.nft_mint.to_account_info(), to: ctx.accounts.nft_vault.to_account_info(),
            authority: card.to_account_info(),
        }).with_signer(&[seeds]), 1)?;
        require!(ctx.remaining_accounts.len() == 3, LaunchError::Metadata);
        let metadata = &ctx.remaining_accounts[0];
        let program = &ctx.remaining_accounts[1];
        let rent = &ctx.remaining_accounts[2];
        let (expected, _) = Pubkey::find_program_address(&[b"metadata", coin_metadata::PROGRAM.as_ref(), card.nft_mint.as_ref()], &coin_metadata::PROGRAM);
        require!(metadata.key() == expected && metadata.is_writable && program.key() == coin_metadata::PROGRAM && program.executable && rent.key() == pubkey!("SysvarRent111111111111111111111111111111111"), LaunchError::Metadata);
        let metadata_json = coin_metadata::card_json(card, card.key());
        coin_metadata::create(metadata.clone(), ctx.accounts.nft_mint.to_account_info(), card.to_account_info(), ctx.accounts.admin.to_account_info(), ctx.accounts.system_program.to_account_info(), rent.clone(), program.clone(), &card.original_name, "CARDNFT", &coin_metadata::uri(&metadata_json), seeds)?;
        token::set_authority(CpiContext::new(ctx.accounts.token_program.key(), SetAuthority {
            account_or_mint: ctx.accounts.nft_mint.to_account_info(), current_authority: card.to_account_info(),
        }).with_signer(&[seeds]), AuthorityType::MintTokens, None)?;
        ctx.accounts.config.registered += 1;
        ctx.accounts.config.available |= 1u128 << index;
        emit!(CardRegistered { card: card.key(), nft: card.nft_mint, index });
        Ok(())
    }
    pub fn faucet(ctx: Context<Faucet>) -> Result<()> {
        let cfg = &mut ctx.accounts.config;
        require!(!cfg.paused, LaunchError::Paused);
        require!(cfg.faucet_count < CAPACITY, LaunchError::Capacity);
        ctx.accounts.receipt.user = ctx.accounts.user.key();
        let seeds: &[&[u8]] = &[b"config", &[cfg.bump]];
        token::mint_to(CpiContext::new(ctx.accounts.token_program.key(), MintTo {
            mint: ctx.accounts.quote_mint.to_account_info(), to: ctx.accounts.user_quote.to_account_info(),
            authority: cfg.to_account_info(),
        }).with_signer(&[seeds]), FAUCET_UNITS)?;
        cfg.faucet_count += 1;
        Ok(())
    }
    pub fn buy_card(ctx: Context<Buy>) -> Result<()> {
        require!(!ctx.accounts.config.paused, LaunchError::Paused);
        require!(ctx.accounts.card.phase == AVAILABLE, LaunchError::Unavailable);
        require!(ctx.accounts.config.active_draw == Pubkey::default(), GachaError::Busy);
        token::transfer_checked(CpiContext::new(ctx.accounts.token_program.key(), TransferChecked {
            from: ctx.accounts.user_quote.to_account_info(), mint: ctx.accounts.quote_mint.to_account_info(),
            to: ctx.accounts.treasury.to_account_info(), authority: ctx.accounts.user.to_account_info(),
        }), ctx.accounts.card.price, DECIMALS)?;
        assign_nft(&mut ctx.accounts.card, &ctx.accounts.nft_mint, &ctx.accounts.nft_vault,
            &ctx.accounts.user_nft, &ctx.accounts.token_program, ctx.accounts.user.key(), 1)?;
        ctx.accounts.config.available &= !(1u128 << ctx.accounts.card.index);
        Ok(())
    }
    pub fn gift_card(ctx: Context<Gift>) -> Result<()> {
        require!(!ctx.accounts.config.paused, LaunchError::Paused);
        require!(ctx.accounts.card.phase == AVAILABLE, LaunchError::Unavailable);
        require!(ctx.accounts.config.active_draw == Pubkey::default(), GachaError::Busy);
        ctx.accounts.receipt.user = ctx.accounts.recipient.key();
        assign_nft(&mut ctx.accounts.card, &ctx.accounts.nft_mint, &ctx.accounts.nft_vault,
            &ctx.accounts.user_nft, &ctx.accounts.token_program, ctx.accounts.recipient.key(), 2)?;
        ctx.accounts.config.available &= !(1u128 << ctx.accounts.card.index);
        Ok(())
    }
    pub fn launch_coin(ctx: Context<Convert>, suffix: String, accept_permanent_lock: bool) -> Result<()> {
        require!(!ctx.accounts.config.paused, LaunchError::Paused);
        require!(accept_permanent_lock, LaunchError::Acceptance);
        let card = &mut ctx.accounts.card;
        require!(card.phase == ASSIGNED && card.coin_mint == Pubkey::default(), LaunchError::Phase);
        let name = display_name(&card.original_name, &suffix)?;
        require!(name.len()<=32,LaunchError::Metadata);
        let nft = &ctx.accounts.nft_mint;
        require!(nft.supply == 1 && nft.decimals == 0 && nft.mint_authority == COption::None
            && nft.freeze_authority == COption::Some(card.key()), LaunchError::Nft);
        require!(ctx.accounts.user_nft.amount == 1, LaunchError::Nft);
        require!(ctx.accounts.nft_vault.amount == 0 && ctx.accounts.nft_vault.delegate == COption::None
            && ctx.accounts.nft_vault.close_authority == COption::None, LaunchError::Vault);
        let slot = card.index.to_le_bytes();
        let seeds: &[&[u8]] = &[b"card", card.config.as_ref(), &slot, &[card.bump]];
        token::transfer_checked(CpiContext::new(ctx.accounts.token_program.key(), TransferChecked {
            from: ctx.accounts.user_nft.to_account_info(), mint: nft.to_account_info(),
            to: ctx.accounts.nft_vault.to_account_info(), authority: ctx.accounts.user.to_account_info(),
        }), 1, 0)?;
        // Freeze the NFT at the token-program level, then remove the only thaw authority.
        // Even a future upgrade of this program cannot transfer/burn this frozen NFT.
        token::freeze_account(CpiContext::new(ctx.accounts.token_program.key(), FreezeAccount {
            account: ctx.accounts.nft_vault.to_account_info(), mint: nft.to_account_info(),
            authority: card.to_account_info(),
        }).with_signer(&[seeds]))?;
        token::set_authority(CpiContext::new(ctx.accounts.token_program.key(), SetAuthority {
            account_or_mint: nft.to_account_info(), current_authority: card.to_account_info(),
        }).with_signer(&[seeds]), AuthorityType::FreezeAccount, None)?;
        let metadata_json=coin_metadata::json(card,card.key(),ctx.accounts.coin_mint.key(),&suffix,&name);
        let metadata_uri=coin_metadata::uri(&metadata_json);
        coin_metadata::create(ctx.accounts.coin_metadata.to_account_info(),ctx.accounts.coin_mint.to_account_info(),card.to_account_info(),ctx.accounts.user.to_account_info(),ctx.accounts.system_program.to_account_info(),ctx.accounts.metadata_rent.to_account_info(),ctx.accounts.metadata_program.to_account_info(),&name,&coin_metadata::symbol(&card.original_name),&metadata_uri,seeds)?;
        token::mint_to(CpiContext::new(ctx.accounts.token_program.key(), MintTo {
            mint: ctx.accounts.coin_mint.to_account_info(), to: ctx.accounts.user_coin.to_account_info(),
            authority: card.to_account_info(),
        }).with_signer(&[seeds]), COIN_SUPPLY)?;
        token::set_authority(CpiContext::new(ctx.accounts.token_program.key(), SetAuthority {
            account_or_mint: ctx.accounts.coin_mint.to_account_info(), current_authority: card.to_account_info(),
        }).with_signer(&[seeds]), AuthorityType::MintTokens, None)?;
        ctx.accounts.launch.set_inner(Launch {
            card: card.key(), creator: ctx.accounts.user.key(), coin_mint: ctx.accounts.coin_mint.key(),
            original_nft: nft.key(), image_hash: card.image_hash, created_at: Clock::get()?.unix_timestamp,
            suffix, display_name: name,
        });
        card.phase = CONVERTED;
        card.coin_mint = ctx.accounts.coin_mint.key();
        emit!(CoinLaunched { card: card.key(), nft: nft.key(), coin: card.coin_mint, creator: ctx.accounts.user.key() });
        Ok(())
    }
}
fn assign_nft<'info>(card: &mut Account<'info, Card>, mint: &Account<'info, Mint>,
    vault: &Account<'info, TokenAccount>, destination: &Account<'info, TokenAccount>,
    program: &Program<'info, Token>, recipient: Pubkey, method: u8) -> Result<()> {
    require!(vault.amount == 1 && mint.supply == 1 && mint.decimals == 0, LaunchError::Nft);
    let slot = card.index.to_le_bytes();
    let seeds: &[&[u8]] = &[b"card", card.config.as_ref(), &slot, &[card.bump]];
    token::transfer_checked(CpiContext::new(program.key(), TransferChecked {
        from: vault.to_account_info(), mint: mint.to_account_info(),
        to: destination.to_account_info(), authority: card.to_account_info(),
    }).with_signer(&[seeds]), 1, 0)?;
    card.phase = ASSIGNED;
    card.first_recipient = recipient;
    card.acquisition = method;
    emit!(CardAssigned { card: card.key(), recipient, method });
    Ok(())
}

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut, address=BOOTSTRAP_AUTHORITY)]
    pub admin: Signer<'info>,
    #[account(init,payer=admin,space=256,seeds=[b"config"],bump)]
    pub config: Account<'info, Config>,
    #[account(init,payer=admin,seeds=[b"quote",config.key().as_ref()],bump,mint::decimals=DECIMALS,mint::authority=config)]
    pub quote_mint: Account<'info, Mint>,
    #[account(init,payer=admin,seeds=[b"treasury",config.key().as_ref()],bump,token::mint=quote_mint,token::authority=config)]
    pub treasury: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}
#[derive(Accounts)]
pub struct AdminConfig<'info> {
    pub admin: Signer<'info>,
    #[account(mut,seeds=[b"config"],bump=config.bump,has_one=admin)]
    pub config: Account<'info, Config>,
}
#[derive(Accounts)]
#[instruction(index:u16, copy_hash:[u8;32])]
pub struct Register<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(mut,seeds=[b"config"],bump=config.bump,has_one=admin)]
    pub config: Account<'info, Config>,
    #[account(init,payer=admin,space=640,seeds=[b"card",config.key().as_ref(),&index.to_le_bytes()],bump)]
    pub card: Account<'info, Card>,
    #[account(init,payer=admin,space=40,seeds=[b"copy",copy_hash.as_ref()],bump)]
    pub copy_record: Account<'info, CopyRecord>,
    #[account(init,payer=admin,seeds=[b"nft",card.key().as_ref()],bump,mint::decimals=0,mint::authority=card,mint::freeze_authority=card)]
    pub nft_mint: Account<'info, Mint>,
    #[account(init,payer=admin,seeds=[b"nft-vault",card.key().as_ref()],bump,token::mint=nft_mint,token::authority=card)]
    pub nft_vault: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}
#[derive(Accounts)]
pub struct Faucet<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(mut,seeds=[b"config"],bump=config.bump,has_one=quote_mint)]
    pub config: Account<'info, Config>,
    #[account(mut,mint::authority=config,mint::decimals=DECIMALS)]
    pub quote_mint: Account<'info, Mint>,
    #[account(mut,token::mint=quote_mint,token::authority=user)]
    pub user_quote: Account<'info, TokenAccount>,
    #[account(init,payer=user,space=40,seeds=[b"faucet",config.key().as_ref(),user.key().as_ref()],bump)]
    pub receipt: Account<'info, Receipt>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}
#[derive(Accounts)]
pub struct Buy<'info> {
    pub user: Signer<'info>,
    #[account(mut,seeds=[b"config"],bump=config.bump,has_one=quote_mint)]
    pub config: Account<'info, Config>,
    #[account(mut,seeds=[b"card",config.key().as_ref(),&card.index.to_le_bytes()],bump=card.bump,has_one=config,has_one=nft_mint)]
    pub card: Account<'info, Card>,
    pub nft_mint: Account<'info, Mint>,
    #[account(mut,seeds=[b"nft-vault",card.key().as_ref()],bump,token::mint=nft_mint,token::authority=card)]
    pub nft_vault: Account<'info, TokenAccount>,
    #[account(mut,token::mint=nft_mint,token::authority=user)]
    pub user_nft: Account<'info, TokenAccount>,
    pub quote_mint: Account<'info, Mint>,
    #[account(mut,token::mint=quote_mint,token::authority=user)]
    pub user_quote: Account<'info, TokenAccount>,
    #[account(mut,seeds=[b"treasury",config.key().as_ref()],bump,token::mint=quote_mint,token::authority=config)]
    pub treasury: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
}
#[derive(Accounts)]
pub struct Gift<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(mut,seeds=[b"config"],bump=config.bump,has_one=admin)]
    pub config: Account<'info, Config>,
    #[account(mut,seeds=[b"card",config.key().as_ref(),&card.index.to_le_bytes()],bump=card.bump,has_one=config,has_one=nft_mint)]
    pub card: Account<'info, Card>,
    pub nft_mint: Account<'info, Mint>,
    #[account(mut,seeds=[b"nft-vault",card.key().as_ref()],bump,token::mint=nft_mint,token::authority=card)]
    pub nft_vault: Account<'info, TokenAccount>,
    pub recipient: SystemAccount<'info>,
    #[account(mut,token::mint=nft_mint,token::authority=recipient)]
    pub user_nft: Account<'info, TokenAccount>,
    #[account(init,payer=admin,space=40,seeds=[b"gift",config.key().as_ref(),recipient.key().as_ref()],bump)]
    pub receipt: Account<'info, Receipt>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}
#[derive(Accounts)]
pub struct Convert<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(seeds=[b"config"],bump=config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut,seeds=[b"card",config.key().as_ref(),&card.index.to_le_bytes()],bump=card.bump,has_one=config,has_one=nft_mint)]
    pub card: Account<'info, Card>,
    #[account(mut)]
    pub nft_mint: Account<'info, Mint>,
    #[account(mut,token::mint=nft_mint,token::authority=user)]
    pub user_nft: Account<'info, TokenAccount>,
    #[account(mut,seeds=[b"nft-vault",card.key().as_ref()],bump,token::mint=nft_mint,token::authority=card)]
    pub nft_vault: Account<'info, TokenAccount>,
    #[account(init,payer=user,space=384,seeds=[b"launch",card.key().as_ref()],bump)]
    pub launch: Account<'info, Launch>,
    #[account(init,payer=user,seeds=[b"coin",card.key().as_ref()],bump,mint::decimals=DECIMALS,mint::authority=card)]
    pub coin_mint: Account<'info, Mint>,
    #[account(init,payer=user,seeds=[b"coin-balance",card.key().as_ref(),user.key().as_ref()],bump,token::mint=coin_mint,token::authority=user)]
    pub user_coin: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    /// CHECK: exact Metaplex metadata PDA; initialized by the reviewed CPI.
    #[account(mut,seeds=[b"metadata",coin_metadata::PROGRAM.as_ref(),coin_mint.key().as_ref()],bump,seeds::program=coin_metadata::PROGRAM)]
    pub coin_metadata: UncheckedAccount<'info>,
    /// CHECK: fixed executable Metaplex Token Metadata program.
    #[account(address=coin_metadata::PROGRAM,executable)]
    pub metadata_program: UncheckedAccount<'info>,
    pub metadata_rent: Sysvar<'info, Rent>,
}
#[event]
pub struct CardRegistered { pub card: Pubkey, pub nft: Pubkey, pub index: u16 }
#[event]
pub struct CardAssigned { pub card: Pubkey, pub recipient: Pubkey, pub method: u8 }
#[event]
pub struct CoinLaunched { pub card: Pubkey, pub nft: Pubkey, pub coin: Pubkey, pub creator: Pubkey }
