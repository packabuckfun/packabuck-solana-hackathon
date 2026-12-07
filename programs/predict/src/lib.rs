use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, MintTo, Token, TokenAccount, TransferChecked};
pub mod randomness;
pub mod state;
pub use state::*;
include!("program_id.rs");

#[program]
pub mod packabuck_predict {
    use super::*;
    pub fn initialize(ctx: Context<Initialize>) -> Result<()> {
        ctx.accounts.config.set_inner(Config {
            admin: ctx.accounts.admin.key(),
            mint: ctx.accounts.mint.key(),
            paused: false,
            bump: ctx.bumps.config,
        });
        Ok(())
    }
    pub fn set_paused(ctx: Context<AdminConfig>, paused: bool) -> Result<()> {
        ctx.accounts.config.paused = paused;
        Ok(())
    }
    pub fn create_week(
        ctx: Context<CreateWeek>,
        number: u64,
        count: u8,
        times: [Times; DAYS],
        references: [[u8; 32]; 5],
    ) -> Result<()> {
        validate_week(count, &times, &references, Clock::get()?.unix_timestamp)?;
        let request_end = times[count as usize - 1]
            .observe
            .checked_add(7 * 86_400)
            .ok_or(PredictError::Overflow)?;
        ctx.accounts.week.set_inner(Week {
            config: ctx.accounts.config.key(),
            number,
            count,
            times,
            references,
            request_end,
            bump: ctx.bumps.week,
        });
        Ok(())
    }
    pub fn create_pool(
        ctx: Context<CreatePool>,
        index: u8,
        opening: u64,
        observed: i64,
        evidence: [u8; 32],
    ) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        require!(
            index < 5 && opening > 0 && evidence != [0; 32],
            PredictError::Evidence
        );
        require!(
            now < ctx.accounts.week.times[0].open
                && observed <= now
                && observed >= now.saturating_sub(86_400),
            PredictError::Time
        );
        ctx.accounts.pool.set_inner(Pool::new(
            ctx.accounts.week.key(),
            index,
            ctx.bumps.pool,
            opening,
            observed,
            evidence,
        ));
        Ok(())
    }
    pub fn faucet(ctx: Context<Faucet>) -> Result<()> {
        let config = &ctx.accounts.config;
        require!(!config.paused, PredictError::Paused);
        let week = &ctx.accounts.week;
        let now = Clock::get()?.unix_timestamp;
        require!(
            now >= week.times[0].open && now < week.times[week.count as usize - 1].close,
            PredictError::Time
        );
        ctx.accounts.receipt.set_inner(FaucetReceipt {
            week: week.key(),
            user: ctx.accounts.user.key(),
        });
        let seeds: &[&[u8]] = &[b"config", config.admin.as_ref(), &[config.bump]];
        token::mint_to(
            CpiContext::new(
                ctx.accounts.token_program.key(),
                MintTo {
                    mint: ctx.accounts.mint.to_account_info(),
                    to: ctx.accounts.user_tokens.to_account_info(),
                    authority: config.to_account_info(),
                },
            )
            .with_signer(&[seeds]),
            WEEKLY_CAP,
        )?;
        Ok(())
    }
    pub fn enter(ctx: Context<TransferPosition>, day: u8, side: u8, amount: u64) -> Result<()> {
        require!(!ctx.accounts.config.paused, PredictError::Paused);
        ctx.accounts.pool.enter(
            &ctx.accounts.week,
            ctx.accounts.user.key(),
            day,
            side,
            amount,
            Clock::get()?.unix_timestamp,
        )?;
        token::transfer_checked(
            CpiContext::new(
                ctx.accounts.token_program.key(),
                TransferChecked {
                    from: ctx.accounts.user_tokens.to_account_info(),
                    mint: ctx.accounts.mint.to_account_info(),
                    to: ctx.accounts.vault.to_account_info(),
                    authority: ctx.accounts.user.to_account_info(),
                },
            ),
            amount,
            2,
        )?;
        emit!(Participation {
            pool: ctx.accounts.pool.key(),
            user: ctx.accounts.user.key(),
            day,
            side,
            amount
        });
        Ok(())
    }
    pub fn resolve_day(
        ctx: Context<PoolAdmin>,
        day: u8,
        price: u64,
        observed: i64,
        evidence: [u8; 32],
    ) -> Result<()> {
        require!(price > 0, PredictError::Evidence);
        let clock = Clock::get()?;
        ctx.accounts.pool.settle(
            &ctx.accounts.week,
            day,
            price,
            observed,
            evidence,
            clock.unix_timestamp,
            clock.slot,
        )?;
        emit!(DailyResult {
            pool: ctx.accounts.pool.key(),
            day,
            outcome: ctx.accounts.pool.rounds[day as usize].outcome,
            price,
            evidence
        });
        Ok(())
    }
    // Operator-attested public source evidence, bound to the exact frozen pool/day.
    // This hash authenticates the envelope, not the truth of the external price.
    pub fn resolve_evidence(ctx:Context<PoolAdmin>,day:u8,price:u64,observed:i64,source_hash:[u8;32])->Result<()>{
        require!(day<ctx.accounts.week.count && price>0 && source_hash!=[0;32],PredictError::Evidence);
        let index=ctx.accounts.pool.index;
        let evidence=solana_sha256_hasher::hashv(&[b"pab-price-close-v1",ctx.accounts.week.key().as_ref(),&[index,day],
            &ctx.accounts.week.references[index as usize],&price.to_le_bytes(),&observed.to_le_bytes(),&source_hash]).to_bytes();
        let clock=Clock::get()?;
        ctx.accounts.pool.settle(&ctx.accounts.week,day,price,observed,evidence,clock.unix_timestamp,clock.slot)?;
        emit!(DailyResult{pool:ctx.accounts.pool.key(),day,outcome:ctx.accounts.pool.rounds[day as usize].outcome,price,evidence});
        Ok(())
    }
    pub fn cancel_missing(ctx: Context<PoolAction>, day: u8) -> Result<()> {
        let clock = Clock::get()?;
        ctx.accounts.pool.settle(
            &ctx.accounts.week,
            day,
            0,
            0,
            [0; 32],
            clock.unix_timestamp,
            clock.slot,
        )?;
        emit!(DailyResult {
            pool: ctx.accounts.pool.key(),
            day,
            outcome: CANCELLED,
            price: 0,
            evidence: [0; 32]
        });
        Ok(())
    }
    pub fn claim_units(ctx: Context<TransferPosition>, day: u8) -> Result<()> {
        let amount = ctx.accounts.pool.claim(ctx.accounts.user.key(), day)?;
        let pool = &ctx.accounts.pool;
        let seeds: &[&[u8]] = &[b"pool", pool.week.as_ref(), &[pool.index], &[pool.bump]];
        if amount > 0 {
            token::transfer_checked(
                CpiContext::new(
                    ctx.accounts.token_program.key(),
                    TransferChecked {
                        from: ctx.accounts.vault.to_account_info(),
                        mint: ctx.accounts.mint.to_account_info(),
                        to: ctx.accounts.user_tokens.to_account_info(),
                        authority: pool.to_account_info(),
                    },
                )
                .with_signer(&[seeds]),
                amount,
                2,
            )?;
        }
        emit!(UnitsClaimed {
            pool: pool.key(),
            user: ctx.accounts.user.key(),
            day,
            amount
        });
        Ok(())
    }
    pub fn finalize_points(ctx: Context<PoolAction>) -> Result<()> {
        ctx.accounts.pool.award_top(&ctx.accounts.week)?;
        emit!(WeeklyRecipient {
            pool: ctx.accounts.pool.key(),
            recipient: ctx.accounts.pool.winner
        });
        Ok(())
    }
    pub fn finalize_empty(ctx: Context<PoolAction>) -> Result<()> {
        let p = &mut ctx.accounts.pool;
        require!(
            p.next_day == ctx.accounts.week.count && p.award == 0 && p.eligible().is_empty(),
            PredictError::Phase
        );
        p.award = 2;
        Ok(())
    }
    pub fn commit_draw(ctx: Context<CommitDraw>) -> Result<()> {
        let (seed, reveal, _) = randomness::read_randomness(
            &ctx.accounts.randomness.to_account_info(),
            ctx.accounts.admin.key(),
        )?;
        randomness::commit(
            &mut ctx.accounts.pool,
            &ctx.accounts.week,
            ctx.accounts.randomness.key(),
            seed,
            reveal,
            Clock::get()?.slot,
        )
    }
    pub fn reveal_draw(ctx: Context<RevealDraw>) -> Result<()> {
        let (seed, reveal, value) = randomness::read_randomness(
            &ctx.accounts.randomness.to_account_info(),
            ctx.accounts.config.admin,
        )?;
        randomness::reveal(
            &mut ctx.accounts.pool,
            &ctx.accounts.week,
            ctx.accounts.randomness.key(),
            seed,
            reveal,
            value,
            Clock::get()?.slot,
        )?;
        emit!(WeeklyRecipient {
            pool: ctx.accounts.pool.key(),
            recipient: ctx.accounts.pool.winner
        });
        Ok(())
    }
    pub fn request_card(ctx: Context<PoolAction>) -> Result<()> {
        ctx.accounts.pool.request(
            &ctx.accounts.week,
            ctx.accounts.user.key(),
            Clock::get()?.unix_timestamp,
        )?;
        emit!(CardRequested {
            pool: ctx.accounts.pool.key(),
            recipient: ctx.accounts.user.key()
        });
        Ok(())
    }
}

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(init,payer=admin,space=8+66,seeds=[b"config",admin.key().as_ref()],bump)]
    pub config: Account<'info, Config>,
    #[account(init,payer=admin,seeds=[b"mint",config.key().as_ref()],bump,mint::decimals=2,mint::authority=config)]
    pub mint: Account<'info, Mint>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}
#[derive(Accounts)]
pub struct AdminConfig<'info> {
    pub admin: Signer<'info>,
    #[account(mut,seeds=[b"config",admin.key().as_ref()],bump=config.bump,has_one=admin)]
    pub config: Account<'info, Config>,
}
#[derive(Accounts)]
#[instruction(number:u64)]
pub struct CreateWeek<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(seeds=[b"config",admin.key().as_ref()],bump=config.bump,has_one=admin)]
    pub config: Account<'info, Config>,
    #[account(init,payer=admin,space=512,seeds=[b"week",config.key().as_ref(),&number.to_le_bytes()],bump)]
    pub week: Account<'info, Week>,
    pub system_program: Program<'info, System>,
}
#[derive(Accounts)]
#[instruction(index:u8)]
pub struct CreatePool<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(seeds=[b"config",admin.key().as_ref()],bump=config.bump,has_one=admin,has_one=mint)]
    pub config: Account<'info, Config>,
    #[account(seeds=[b"week",config.key().as_ref(),&week.number.to_le_bytes()],bump=week.bump,has_one=config)]
    pub week: Account<'info, Week>,
    #[account(init,payer=admin,space=POOL_SPACE,seeds=[b"pool",week.key().as_ref(),&[index]],bump)]
    pub pool: Box<Account<'info, Pool>>,
    pub mint: Account<'info, Mint>,
    #[account(init,payer=admin,seeds=[b"vault",pool.key().as_ref()],bump,token::mint=mint,token::authority=pool)]
    pub vault: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}
#[derive(Accounts)]
pub struct Faucet<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(seeds=[b"config",config.admin.as_ref()],bump=config.bump,has_one=mint)]
    pub config: Account<'info, Config>,
    #[account(seeds=[b"week",config.key().as_ref(),&week.number.to_le_bytes()],bump=week.bump,has_one=config)]
    pub week: Account<'info, Week>,
    #[account(mut,mint::authority=config,mint::decimals=2)]
    pub mint: Account<'info, Mint>,
    #[account(mut,token::mint=mint,token::authority=user)]
    pub user_tokens: Account<'info, TokenAccount>,
    #[account(init,payer=user,space=72,seeds=[b"faucet",week.key().as_ref(),user.key().as_ref()],bump)]
    pub receipt: Account<'info, FaucetReceipt>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}
#[derive(Accounts)]
pub struct TransferPosition<'info> {
    pub user: Signer<'info>,
    #[account(seeds=[b"config",config.admin.as_ref()],bump=config.bump,has_one=mint)]
    pub config: Account<'info, Config>,
    #[account(seeds=[b"week",config.key().as_ref(),&week.number.to_le_bytes()],bump=week.bump,has_one=config)]
    pub week: Account<'info, Week>,
    #[account(mut,seeds=[b"pool",week.key().as_ref(),&[pool.index]],bump=pool.bump,has_one=week)]
    pub pool: Box<Account<'info, Pool>>,
    pub mint: Account<'info, Mint>,
    #[account(mut,seeds=[b"vault",pool.key().as_ref()],bump,token::mint=mint,token::authority=pool)]
    pub vault: Account<'info, TokenAccount>,
    #[account(mut,token::mint=mint,token::authority=user)]
    pub user_tokens: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
}
#[derive(Accounts)]
pub struct PoolAdmin<'info> {
    pub admin: Signer<'info>,
    #[account(seeds=[b"config",admin.key().as_ref()],bump=config.bump,has_one=admin)]
    pub config: Account<'info, Config>,
    #[account(seeds=[b"week",config.key().as_ref(),&week.number.to_le_bytes()],bump=week.bump,has_one=config)]
    pub week: Account<'info, Week>,
    #[account(mut,seeds=[b"pool",week.key().as_ref(),&[pool.index]],bump=pool.bump,has_one=week)]
    pub pool: Box<Account<'info, Pool>>,
}
#[derive(Accounts)]
pub struct PoolAction<'info> {
    pub user: Signer<'info>,
    #[account(seeds=[b"config",config.admin.as_ref()],bump=config.bump)]
    pub config: Account<'info, Config>,
    #[account(seeds=[b"week",config.key().as_ref(),&week.number.to_le_bytes()],bump=week.bump,has_one=config)]
    pub week: Account<'info, Week>,
    #[account(mut,seeds=[b"pool",week.key().as_ref(),&[pool.index]],bump=pool.bump,has_one=week)]
    pub pool: Box<Account<'info, Pool>>,
}

#[event]
pub struct Participation {
    pub pool: Pubkey,
    pub user: Pubkey,
    pub day: u8,
    pub side: u8,
    pub amount: u64,
}
#[event]
pub struct DailyResult {
    pub pool: Pubkey,
    pub day: u8,
    pub outcome: u8,
    pub price: u64,
    pub evidence: [u8; 32],
}
#[event]
pub struct UnitsClaimed {
    pub pool: Pubkey,
    pub user: Pubkey,
    pub day: u8,
    pub amount: u64,
}
#[event]
pub struct WeeklyRecipient {
    pub pool: Pubkey,
    pub recipient: Pubkey,
}
#[event]
pub struct CardRequested {
    pub pool: Pubkey,
    pub recipient: Pubkey,
}

#[derive(Accounts)]
pub struct CommitDraw<'info> {
    pub admin: Signer<'info>,
    #[account(seeds=[b"config",admin.key().as_ref()],bump=config.bump,has_one=admin)]
    pub config: Account<'info, Config>,
    #[account(seeds=[b"week",config.key().as_ref(),&week.number.to_le_bytes()],bump=week.bump,has_one=config)]
    pub week: Account<'info, Week>,
    #[account(mut,seeds=[b"pool",week.key().as_ref(),&[pool.index]],bump=pool.bump,has_one=week)]
    pub pool: Box<Account<'info, Pool>>,
    /// CHECK: The official devnet owner, discriminator, queue, authority and commitment are validated in read_randomness and commit.
    pub randomness: UncheckedAccount<'info>,
}
#[derive(Accounts)]
pub struct RevealDraw<'info> {
    pub user: Signer<'info>,
    #[account(seeds=[b"config",config.admin.as_ref()],bump=config.bump)]
    pub config: Account<'info, Config>,
    #[account(seeds=[b"week",config.key().as_ref(),&week.number.to_le_bytes()],bump=week.bump,has_one=config)]
    pub week: Account<'info, Week>,
    #[account(mut,seeds=[b"pool",week.key().as_ref(),&[pool.index]],bump=pool.bump,has_one=week)]
    pub pool: Box<Account<'info, Pool>>,
    /// CHECK: The official devnet owner, discriminator, queue, authority and locked commitment are validated before use.
    pub randomness: UncheckedAccount<'info>,
}

// Dependency compatibility only: a Solana program must never invent local entropy.
// All draw values come exclusively from the validated, locked Switchboard account.
#[cfg(target_os = "solana")]
fn unavailable_local_entropy(_: &mut [u8]) -> core::result::Result<(), getrandom::Error> {
    Err(getrandom::Error::UNSUPPORTED)
}
#[cfg(target_os = "solana")]
getrandom::register_custom_getrandom!(unavailable_local_entropy);
