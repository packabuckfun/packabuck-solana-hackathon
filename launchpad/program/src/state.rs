use anchor_lang::prelude::*;

pub const CAPACITY: u16 = 100;
pub const DECIMALS: u8 = 6;
pub const FAUCET_UNITS: u64 = 100_000_000;
// Fixed launch supply: 1 billion whole tokens, each with six decimals.
pub const COIN_SUPPLY: u64 = 1_000_000_000_000_000;
pub const AVAILABLE: u8 = 0;
pub const ASSIGNED: u8 = 1;
pub const CONVERTED: u8 = 2;

#[account]
pub struct Config {
    pub admin: Pubkey,
    pub quote_mint: Pubkey,
    pub registered: u16,
    pub faucet_count: u16,
    pub paused: bool,
    pub bump: u8,
    pub available: u128,
    pub draw_sequence: u64,
    pub active_draw: Pubkey,
}
#[account]
pub struct Card {
    pub config: Pubkey,
    pub nft_mint: Pubkey,
    pub copy_hash: [u8; 32],
    pub image_hash: [u8; 32],
    pub index: u16,
    pub phase: u8,
    pub bump: u8,
    pub price: u64,
    pub original_name: String,
    pub image_uri: String,
    pub first_recipient: Pubkey,
    pub acquisition: u8, // 0 pending, 1 paid in test units, 2 authorized gift, 3 local gacha.
    pub coin_mint: Pubkey,
}
#[account]
pub struct CopyRecord {
    pub card: Pubkey,
}
#[account]
pub struct Receipt {
    pub user: Pubkey,
}
#[account]
pub struct Launch {
    pub card: Pubkey,
    pub creator: Pubkey,
    pub coin_mint: Pubkey,
    pub original_nft: Pubkey,
    pub image_hash: [u8; 32],
    pub created_at: i64,
    pub suffix: String,
    pub display_name: String,
    // No perpetual market is created or activated by this instruction.
}

pub fn validate_text(value: &str, max_bytes: usize, empty_allowed: bool) -> Result<()> {
    require!(value.len() <= max_bytes, LaunchError::Metadata);
    require!(empty_allowed || !value.is_empty(), LaunchError::Metadata);
    require!(value.trim() == value, LaunchError::Metadata);
    require!(
        !value.chars().any(|c| c.is_control() || matches!(c,
            '<' | '>' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200b}' | '\u{feff}')),
        LaunchError::Metadata
    );
    Ok(())
}
pub fn validate_registration(index: u16, count: u16, copy: &[u8;32], image: &[u8;32], name: &str, uri: &str, price: u64) -> Result<()> {
    require!(index < CAPACITY && count < CAPACITY, LaunchError::Capacity);
    require!(*copy != [0;32] && *image != [0;32], LaunchError::Metadata);
    validate_text(name, 64, false)?;
    validate_text(uri, 200, false)?;
    require!(uri.starts_with("ipfs://") && uri.len() > 10 && !uri.chars().any(char::is_whitespace), LaunchError::Metadata);
    require!(price > 0 && price <= FAUCET_UNITS, LaunchError::Amount);
    Ok(())
}
pub fn display_name(original: &str, suffix: &str) -> Result<String> {
    validate_text(original, 64, false)?;
    validate_text(suffix, 24, true)?;
    Ok(if suffix.is_empty() { original.to_string() } else { format!("{original} — {suffix}") })
}
#[error_code]
pub enum LaunchError {
    #[msg("New actions are paused")]
    Paused,
    #[msg("The isolated lot has at most 100 slots")]
    Capacity,
    #[msg("Invalid immutable card metadata")]
    Metadata,
    #[msg("Invalid test-unit amount")]
    Amount,
    #[msg("Card is not available for assignment")]
    Unavailable,
    #[msg("Card is not eligible for conversion")]
    Phase,
    #[msg("Explicit permanent-lock acceptance is required")]
    Acceptance,
    #[msg("NFT ownership, supply or authority is invalid")]
    Nft,
    #[msg("The permanent NFT vault is invalid")]
    Vault,
}
