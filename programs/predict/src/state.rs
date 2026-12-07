use anchor_lang::prelude::*;

pub const DAYS: usize = 7;
pub const MAX_MEMBERS: usize = 64;
pub const WEEKLY_CAP: u64 = 10_000; // 100 valueless units, two decimals.
pub const POOL_SPACE: usize = 10_240;
pub const OPEN: u8 = 0;
pub const UP: u8 = 1;
pub const DOWN: u8 = 2;
pub const CANCELLED: u8 = 3;

#[account]
pub struct Config {
    pub admin: Pubkey,
    pub mint: Pubkey,
    pub paused: bool,
    pub bump: u8,
}
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Default)]
pub struct Times {
    pub open: i64,
    pub close: i64,
    pub observe: i64,
    pub end: i64,
}
#[account]
pub struct Week {
    pub config: Pubkey,
    pub number: u64,
    pub count: u8,
    pub times: [Times; DAYS],
    pub references: [[u8; 32]; 5],
    pub request_end: i64,
    pub bump: u8,
}
#[account]
pub struct FaucetReceipt {
    pub week: Pubkey,
    pub user: Pubkey,
}
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Default)]
pub struct Round {
    pub opening: u64,
    pub closing: u64,
    pub observed: i64,
    pub evidence: [u8; 32],
    pub up: u64,
    pub down: u64,
    pub paid: u64,
    pub claimed_weight: u64,
    pub outcome: u8,
    pub opening_observed: i64,
    pub opening_evidence: [u8; 32],
}
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Default)]
pub struct Member {
    pub wallet: Pubkey,
    pub contribution: u64,
    pub amounts: [u64; DAYS],
    pub sides: [u8; DAYS],
    pub orders: [u32; DAYS],
    pub claimed: u8,
    pub points: u8,
    pub first_correct: u32,
}
#[account]
pub struct Pool {
    pub week: Pubkey,
    pub index: u8,
    pub bump: u8,
    pub next_day: u8,
    pub serial: u32,
    pub rounds: [Round; DAYS],
    pub members: Vec<Member>,
    pub winner: Pubkey,
    pub award: u8, // 0 pending, 1 awarded, 2 unawarded
    pub requested: bool,
    pub finished_slot: u64,
    pub randomness: Pubkey,
    pub seed_slot: u64,
}

pub fn validate_week(
    count: u8,
    times: &[Times; DAYS],
    references: &[[u8; 32]; 5],
    now: i64,
) -> Result<()> {
    require!((1..=7).contains(&count), PredictError::Schedule);
    require!(times[0].open > now, PredictError::Schedule);
    for i in 0..count as usize {
        let t = times[i];
        require!(
            t.open < t.close && t.close < t.observe && t.observe < t.end,
            PredictError::Schedule
        );
        require!(
            t.end.checked_sub(t.open).ok_or(PredictError::Overflow)? <= 86_400,
            PredictError::Schedule
        );
        if i > 0 {
            require!(times[i - 1].end <= t.open, PredictError::Schedule);
        }
    }
    for i in 0..5 {
        require!(references[i] != [0; 32], PredictError::Evidence);
        for j in 0..i {
            require!(references[i] != references[j], PredictError::Evidence);
        }
    }
    Ok(())
}
impl Pool {
    pub fn new(
        week: Pubkey,
        index: u8,
        bump: u8,
        opening: u64,
        observed: i64,
        evidence: [u8; 32],
    ) -> Self {
        let mut rounds = [Round::default(); DAYS];
        rounds[0].opening = opening;
        rounds[0].opening_observed = observed;
        rounds[0].opening_evidence = evidence;
        Self {
            week,
            index,
            bump,
            next_day: 0,
            serial: 0,
            rounds,
            members: Vec::new(),
            winner: Pubkey::default(),
            award: 0,
            requested: false,
            finished_slot: 0,
            randomness: Pubkey::default(),
            seed_slot: 0,
        }
    }
    pub fn enter(
        &mut self,
        week: &Week,
        user: Pubkey,
        day: u8,
        side: u8,
        amount: u64,
        now: i64,
    ) -> Result<()> {
        require!(
            day < week.count && day == self.next_day && self.award == 0,
            PredictError::Phase
        );
        let d = day as usize;
        let t = week.times[d];
        require!(now >= t.open && now < t.close, PredictError::Time);
        require!(self.rounds[d].opening > 0, PredictError::MissingOpening);
        require!(side == UP || side == DOWN, PredictError::Side);
        require!(amount > 0 && amount <= WEEKLY_CAP, PredictError::Amount);
        let index = match self.members.iter().position(|m| m.wallet == user) {
            Some(i) => i,
            None => {
                require!(self.members.len() < MAX_MEMBERS, PredictError::Capacity);
                self.members.push(Member {
                    wallet: user,
                    ..Member::default()
                });
                self.members.len() - 1
            }
        };
        let m = &mut self.members[index];
        require!(m.sides[d] == 0 || m.sides[d] == side, PredictError::Side);
        let contribution = m
            .contribution
            .checked_add(amount)
            .ok_or(PredictError::Overflow)?;
        require!(contribution <= WEEKLY_CAP, PredictError::Cap);
        if m.sides[d] == 0 {
            self.serial = self.serial.checked_add(1).ok_or(PredictError::Overflow)?;
            m.orders[d] = self.serial;
        }
        m.sides[d] = side;
        m.contribution = contribution;
        m.amounts[d] = m.amounts[d]
            .checked_add(amount)
            .ok_or(PredictError::Overflow)?;
        let r = &mut self.rounds[d];
        if side == UP {
            r.up = r.up.checked_add(amount).ok_or(PredictError::Overflow)?;
        } else {
            r.down = r.down.checked_add(amount).ok_or(PredictError::Overflow)?;
        }
        Ok(())
    }
    pub fn settle(
        &mut self,
        week: &Week,
        day: u8,
        price: u64,
        observed: i64,
        evidence: [u8; 32],
        now: i64,
        slot: u64,
    ) -> Result<()> {
        require!(
            day < week.count && day == self.next_day,
            PredictError::Phase
        );
        let d = day as usize;
        let t = week.times[d];
        require!(now >= t.observe, PredictError::Time);
        if price == 0 {
            require!(now >= t.end, PredictError::Time);
            require!(observed == 0 && evidence == [0; 32], PredictError::Evidence);
        } else {
            require!(
                observed >= t.observe
                    && observed <= t.end
                    && observed <= now
                    && evidence != [0; 32],
                PredictError::Evidence
            );
        }
        let r = &mut self.rounds[d];
        r.closing = price;
        r.observed = observed;
        r.evidence = evidence;
        r.outcome = if price == 0 || r.opening == 0 || price == r.opening {
            CANCELLED
        } else if price > r.opening && r.up > 0 {
            UP
        } else if price < r.opening && r.down > 0 {
            DOWN
        } else {
            CANCELLED
        };
        if r.outcome != CANCELLED {
            for m in self.members.iter_mut().filter(|m| m.sides[d] == r.outcome) {
                m.points = m.points.checked_add(1).ok_or(PredictError::Overflow)?;
                if m.first_correct == 0 {
                    m.first_correct = m.orders[d];
                }
            }
        }
        self.next_day += 1;
        if self.next_day < week.count {
            self.rounds[d + 1].opening = price;
            self.rounds[d + 1].opening_observed = observed;
            self.rounds[d + 1].opening_evidence = evidence;
        } else {
            self.finished_slot = slot;
        }
        Ok(())
    }
    pub fn claim(&mut self, user: Pubkey, day: u8) -> Result<u64> {
        require!(day < self.next_day, PredictError::Phase);
        let d = day as usize;
        let m = self
            .members
            .iter_mut()
            .find(|m| m.wallet == user)
            .ok_or(PredictError::Participant)?;
        require!(m.amounts[d] > 0, PredictError::Participant);
        require!(m.claimed & (1u8 << day) == 0, PredictError::Duplicate);
        let r = &mut self.rounds[d];
        let total = r.up.checked_add(r.down).ok_or(PredictError::Overflow)?;
        let payout = if r.outcome == CANCELLED {
            m.amounts[d]
        } else if m.sides[d] == r.outcome {
            let weight = if r.outcome == UP { r.up } else { r.down };
            let claimed = r
                .claimed_weight
                .checked_add(m.amounts[d])
                .ok_or(PredictError::Overflow)?;
            require!(claimed <= weight, PredictError::Amount);
            let value = if claimed == weight {
                total.checked_sub(r.paid).ok_or(PredictError::Overflow)?
            } else {
                u64::try_from((total as u128) * (m.amounts[d] as u128) / (weight as u128))
                    .map_err(|_| PredictError::Overflow)?
            };
            r.claimed_weight = claimed;
            value
        } else {
            0
        };
        r.paid = r.paid.checked_add(payout).ok_or(PredictError::Overflow)?;
        require!(r.paid <= total, PredictError::Amount);
        m.claimed |= 1u8 << day;
        Ok(payout)
    }
    pub fn eligible(&self) -> Vec<usize> {
        self.members
            .iter()
            .enumerate()
            .filter(|(_, m)| m.points > 0)
            .map(|(i, _)| i)
            .collect()
    }
    pub fn award_top(&mut self, week: &Week) -> Result<()> {
        require!(
            self.index == 0 && self.next_day == week.count && self.award == 0,
            PredictError::Phase
        );
        let winner = self
            .members
            .iter()
            .filter(|m| m.points > 0)
            .min_by(|a, b| {
                b.points
                    .cmp(&a.points)
                    .then(a.first_correct.cmp(&b.first_correct))
                    .then(a.wallet.to_bytes().cmp(&b.wallet.to_bytes()))
            })
            .map(|m| m.wallet);
        self.winner = winner.unwrap_or_default();
        self.award = if winner.is_some() { 1 } else { 2 };
        Ok(())
    }
    pub fn award_draw(&mut self, week: &Week, value: [u8; 32]) -> Result<()> {
        require!(
            self.index > 0 && self.next_day == week.count && self.award == 0,
            PredictError::Phase
        );
        let candidates = self.eligible();
        if candidates.is_empty() {
            self.award = 2;
            return Ok(());
        }
        // Use rejection sampling on the independent 64-bit words, never biased modulo alone.
        let n = candidates.len() as u128;
        let span = 1u128 << 64;
        let cap = span - span % n;
        let random = value
            .chunks_exact(8)
            .map(|b| u64::from_le_bytes(b.try_into().unwrap()) as u128)
            .find(|v| *v < cap)
            .ok_or(PredictError::Randomness)?;
        self.winner = self.members[candidates[(random % n) as usize]].wallet;
        self.award = 1;
        Ok(())
    }
    pub fn request(&mut self, week: &Week, user: Pubkey, now: i64) -> Result<()> {
        require!(
            self.award == 1 && self.winner == user,
            PredictError::Recipient
        );
        require!(
            now >= week.times[week.count as usize - 1].observe && now <= week.request_end,
            PredictError::Time
        );
        require!(!self.requested, PredictError::Duplicate);
        self.requested = true;
        Ok(())
    }
}
#[error_code]
pub enum PredictError {
    #[msg("Invalid immutable schedule")]
    Schedule,
    #[msg("Outside the allowed time window")]
    Time,
    #[msg("Invalid source evidence")]
    Evidence,
    #[msg("Invalid phase or already finalized")]
    Phase,
    #[msg("Choose one side for this card and day")]
    Side,
    #[msg("Invalid amount")]
    Amount,
    #[msg("Weekly contribution limit reached")]
    Cap,
    #[msg("Missing valid opening reference")]
    MissingOpening,
    #[msg("Pool participant capacity reached")]
    Capacity,
    #[msg("Account has no position")]
    Participant,
    #[msg("Already claimed or requested")]
    Duplicate,
    #[msg("Only the selected recipient can request")]
    Recipient,
    #[msg("Arithmetic overflow")]
    Overflow,
    #[msg("New entries are paused")]
    Paused,
    #[msg("Invalid randomness proof or commitment")]
    Randomness,
}
