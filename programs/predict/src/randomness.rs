use crate::{Pool, PredictError, Week};
use anchor_lang::prelude::*;
use switchboard_on_demand::{RandomnessAccountData, DEFAULT_DEVNET_QUEUE, ON_DEMAND_DEVNET_PID};

pub fn read_randomness(info: &AccountInfo, admin: Pubkey) -> Result<(u64, u64, [u8; 32])> {
    require_keys_eq!(
        *info.owner,
        Pubkey::new_from_array(ON_DEMAND_DEVNET_PID.to_bytes()),
        PredictError::Randomness
    );
    let bytes = info.try_borrow_data()?;
    let data = RandomnessAccountData::parse(bytes).map_err(|_| PredictError::Randomness)?;
    require!(
        data.queue.to_bytes() == DEFAULT_DEVNET_QUEUE.to_bytes(),
        PredictError::Randomness
    );
    require!(
        data.authority.to_bytes() == admin.to_bytes(),
        PredictError::Randomness
    );
    Ok((data.seed_slot, data.reveal_slot, data.value))
}
pub fn commit(
    pool: &mut Pool,
    week: &Week,
    key: Pubkey,
    seed: u64,
    reveal: u64,
    slot: u64,
) -> Result<()> {
    require!(
        pool.index > 0 && pool.next_day == week.count && pool.award == 0,
        PredictError::Phase
    );
    require!(
        !pool.eligible().is_empty() && pool.randomness == Pubkey::default(),
        PredictError::Randomness
    );
    require!(
        seed >= pool.finished_slot && seed.checked_add(1) == Some(slot) && reveal == 0,
        PredictError::Randomness
    );
    pool.randomness = key;
    pool.seed_slot = seed;
    Ok(())
}
pub fn reveal(
    pool: &mut Pool,
    week: &Week,
    key: Pubkey,
    seed: u64,
    reveal: u64,
    value: [u8; 32],
    slot: u64,
) -> Result<()> {
    require!(
        pool.randomness != Pubkey::default() && pool.randomness == key && pool.seed_slot == seed,
        PredictError::Randomness
    );
    // The request was bound before reveal. A delayed keeper may consume the same
    // committed result; a new seed, future reveal or zero result is rejected.
    require!(reveal <= slot && reveal > seed && value != [0; 32], PredictError::Randomness);
    let separated = solana_sha256_hasher::hashv(&[
        b"pab-predict-weekly-v1",
        pool.week.as_ref(),
        &[pool.index],
        &value,
    ])
    .to_bytes();
    pool.award_draw(week, separated)
}
