use anchor_lang::{prelude::*, AccountSerialize};
use packabuck_predict::{randomness, state::*};
fn key(n: u8) -> Pubkey {
    Pubkey::new_from_array([n; 32])
}
fn week() -> Week {
    let times = std::array::from_fn(|i| {
        let b = 1000 + i as i64 * 100;
        Times {
            open: b,
            close: b + 40,
            observe: b + 50,
            end: b + 60,
        }
    });
    Week {
        config: key(9),
        number: 1,
        count: 5,
        times,
        references: std::array::from_fn(|i| [i as u8 + 1; 32]),
        request_end: 7000,
        bump: 1,
    }
}
fn pool(index: u8) -> Pool {
    Pool::new(key(10), index, 1, 10000, 900, [1; 32])
}
fn enter(p: &mut Pool, w: &Week, who: u8, side: u8, amount: u64) {
    let d = p.next_day;
    p.enter(w, key(who), d, side, amount, w.times[d as usize].close - 1)
        .unwrap();
}
fn finish(p: &mut Pool, w: &Week, delta: i64) {
    let d = p.next_day;
    let price = (p.rounds[d as usize].opening as i64 + delta) as u64;
    p.settle(
        w,
        d,
        price,
        w.times[d as usize].observe,
        [2; 32],
        w.times[d as usize].observe,
        100 + d as u64,
    )
    .unwrap();
}
fn rest(p: &mut Pool, w: &Week) {
    while p.next_day < w.count {
        finish(p, w, 0)
    }
}
#[test]
fn schedule_requires_future_times_unique_references_and_order() {
    let w = week();
    assert!(validate_week(w.count, &w.times, &w.references, 999).is_ok());
    assert!(validate_week(w.count, &w.times, &w.references, 1000).is_err());
    for count in [0, 8] {
        assert!(validate_week(count, &w.times, &w.references, 999).is_err());
    }
    let mut times = w.times;
    times[1].open = 1059;
    assert!(validate_week(w.count, &times, &w.references, 999).is_err());
    let mut refs = w.references;
    refs[1] = refs[0];
    assert!(validate_week(w.count, &w.times, &refs, 999).is_err());
}
#[test]
fn entry_time_side_amount_and_phase_guards() {
    let w = week();
    for now in [999, 1040, 1050] {
        assert!(pool(0).enter(&w, key(1), 0, UP, 1, now).is_err());
    }
    for amount in [0, 10001, u64::MAX] {
        assert!(pool(0).enter(&w, key(1), 0, UP, amount, 1001).is_err());
    }
    for side in [0, 3, 255] {
        assert!(pool(0).enter(&w, key(1), 0, side, 1, 1001).is_err());
    }
    assert!(pool(0).enter(&w, key(1), 1, UP, 1, 1101).is_err());
}
#[test]
fn one_point_per_day_independent_of_amount() {
    let w = week();
    let mut p = pool(0);
    enter(&mut p, &w, 1, UP, 1);
    enter(&mut p, &w, 1, UP, 4000);
    enter(&mut p, &w, 2, UP, 100);
    assert!(p.enter(&w, key(1), 0, DOWN, 1, 1001).is_err());
    finish(&mut p, &w, 1);
    assert_eq!(p.members[0].points, 1);
    assert_eq!(p.members[1].points, 1);
    assert!(p.settle(&w, 0, 10001, 1050, [2; 32], 1050, 100).is_err());
    enter(&mut p, &w, 1, DOWN, 1);
    finish(&mut p, &w, -1);
    assert_eq!(p.members[0].points, 2);
}
#[test]
fn unchanged_refunds_both_sides_and_awards_no_points() {
    let w = week();
    let mut p = pool(0);
    enter(&mut p, &w, 1, UP, 200);
    enter(&mut p, &w, 2, DOWN, 300);
    finish(&mut p, &w, 0);
    assert_eq!(p.rounds[0].outcome, CANCELLED);
    assert!(p.members.iter().all(|m| m.points == 0));
    assert_eq!(p.claim(key(1), 0).unwrap(), 200);
    assert_eq!(p.claim(key(2), 0).unwrap(), 300);
    assert_eq!(p.rounds[0].paid, 500);
}
#[test]
fn missing_data_waits_until_end_and_does_not_reuse_opening() {
    let w = week();
    let mut p = pool(0);
    enter(&mut p, &w, 1, UP, 10);
    assert!(p.settle(&w, 0, 0, 0, [0; 32], 1059, 100).is_err());
    p.settle(&w, 0, 0, 0, [0; 32], 1060, 100).unwrap();
    assert_eq!(p.rounds[1].opening, 0);
    assert!(p.enter(&w, key(1), 1, UP, 1, 1101).is_err());
    p.settle(&w, 1, 10001, 1150, [2; 32], 1150, 101).unwrap();
    assert_eq!(p.rounds[1].outcome, CANCELLED);
    assert_eq!(p.rounds[2].opening, 10001);
    enter(&mut p, &w, 1, UP, 1);
}
#[test]
fn stale_future_and_missing_evidence_are_rejected() {
    let w = week();
    for observed in [1049, 1061] {
        assert!(pool(0)
            .settle(&w, 0, 10001, observed, [2; 32], 1060, 100)
            .is_err());
    }
    assert!(pool(0)
        .settle(&w, 0, 10001, 1051, [2; 32], 1050, 100)
        .is_err());
    assert!(pool(0)
        .settle(&w, 0, 10001, 1050, [0; 32], 1050, 100)
        .is_err());
    assert!(pool(0).settle(&w, 0, 0, 1050, [0; 32], 1060, 100).is_err());
}
#[test]
fn weekly_cap_survives_refunds_and_days() {
    let w = week();
    let mut p = pool(0);
    enter(&mut p, &w, 1, UP, WEEKLY_CAP);
    finish(&mut p, &w, 0);
    p.claim(key(1), 0).unwrap();
    assert!(p.enter(&w, key(1), 1, UP, 1, 1101).is_err());
    assert!(pool(1).enter(&w, key(1), 0, UP, 1, 1001).is_ok());
}
#[test]
fn proportional_claims_conserve_exact_units_in_both_orders() {
    let w = week();
    for order in [[1, 2], [2, 1]] {
        let mut p = pool(0);
        enter(&mut p, &w, 1, UP, 1);
        enter(&mut p, &w, 2, UP, 2);
        enter(&mut p, &w, 3, DOWN, 7);
        finish(&mut p, &w, 1);
        let a = p.claim(key(order[0]), 0).unwrap();
        let b = p.claim(key(order[1]), 0).unwrap();
        assert_eq!(a + b, 10);
        assert_eq!(p.claim(key(3), 0).unwrap(), 0);
        assert_eq!(p.rounds[0].paid, 10);
        assert!(p.claim(key(1), 0).is_err());
        assert!(p.claim(key(4), 0).is_err());
    }
}
#[test]
fn no_correct_positions_refund_and_cannot_claim_open_day() {
    let w = week();
    let mut p = pool(0);
    enter(&mut p, &w, 1, DOWN, 200);
    assert!(p.claim(key(1), 0).is_err());
    finish(&mut p, &w, 1);
    assert_eq!(p.rounds[0].outcome, CANCELLED);
    assert_eq!(p.claim(key(1), 0).unwrap(), 200);
}
#[test]
fn highest_points_beats_largest_amount_and_cannot_finalize_early() {
    let w = week();
    let mut p = pool(0);
    enter(&mut p, &w, 1, UP, 1);
    enter(&mut p, &w, 2, UP, 9000);
    finish(&mut p, &w, 1);
    assert!(p.award_top(&w).is_err());
    enter(&mut p, &w, 1, UP, 1);
    finish(&mut p, &w, 1);
    rest(&mut p, &w);
    p.award_top(&w).unwrap();
    assert_eq!(p.winner, key(1));
    assert!(p.award_top(&w).is_err());
}
#[test]
fn tied_points_use_first_correct_entry() {
    let w = week();
    let mut p = pool(0);
    enter(&mut p, &w, 2, UP, 1);
    enter(&mut p, &w, 1, UP, 1000);
    finish(&mut p, &w, 1);
    rest(&mut p, &w);
    p.award_top(&w).unwrap();
    assert_eq!(p.winner, key(2));
}
#[test]
fn draw_has_one_entry_per_account_despite_extra_days_or_units() {
    let w = week();
    let mut p = pool(1);
    for day in 0..5 {
        enter(&mut p, &w, 1, UP, 1);
        if day == 0 {
            enter(&mut p, &w, 2, UP, 8000)
        }
        finish(&mut p, &w, 1);
    }
    assert_eq!(p.eligible().len(), 2);
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(&1u64.to_le_bytes());
    p.award_draw(&w, bytes).unwrap();
    assert_eq!(p.winner, key(2));
    assert!(p.award_draw(&w, bytes).is_err());
}
#[test]
fn empty_week_has_no_award() {
    let w = week();
    let mut p = pool(0);
    rest(&mut p, &w);
    p.award_top(&w).unwrap();
    assert_eq!(p.award, 2);
    assert_eq!(p.winner, Pubkey::default());
}
#[test]
fn recipient_only_once_with_deadline_and_no_delivery_side_effect() {
    let w = week();
    let mut p = pool(0);
    enter(&mut p, &w, 1, UP, 1);
    finish(&mut p, &w, 1);
    rest(&mut p, &w);
    p.award_top(&w).unwrap();
    assert!(p.request(&w, key(2), 1500).is_err());
    assert!(p.request(&w, key(1), 1449).is_err());
    assert!(p.request(&w, key(1), 7001).is_err());
    p.request(&w, key(1), 7000).unwrap();
    assert!(p.request(&w, key(1), 7000).is_err());
}
#[test]
fn past_round_claim_after_week_finalization_is_kept() {
    let w = week();
    let mut p = pool(0);
    enter(&mut p, &w, 1, UP, 1);
    finish(&mut p, &w, 1);
    rest(&mut p, &w);
    p.award_top(&w).unwrap();
    assert_eq!(p.claim(key(1), 0).unwrap(), 1);
    assert_eq!(p.members[0].points, 1);
}
#[test]
fn max_participants_fit_account_and_capacity_rejected_before_tokens() {
    let w = week();
    let mut p = pool(0);
    for i in 1..=64 {
        enter(&mut p, &w, i, UP, 1);
    }
    assert!(p.enter(&w, key(65), 0, UP, 1, 1001).is_err());
    let mut data = Vec::new();
    p.try_serialize(&mut data).unwrap();
    assert!(data.len() <= POOL_SPACE, "{}", data.len());
}
#[test]
fn arithmetic_overflow_is_rejected() {
    let w = week();
    let mut p = pool(0);
    p.serial = u32::MAX;
    assert!(p.enter(&w, key(1), 0, UP, 1, 1001).is_err());
    let mut p = pool(0);
    p.rounds[0].up = u64::MAX;
    assert!(p.enter(&w, key(1), 0, UP, 1, 1001).is_err());
}
#[test]
fn randomness_commit_only_after_frozen_scores_with_fresh_unrevealed_seed() {
    let w = week();
    let mut p = pool(1);
    enter(&mut p, &w, 1, UP, 1);
    finish(&mut p, &w, 1);
    assert!(randomness::commit(&mut p, &w, key(70), 100, 0, 101).is_err());
    rest(&mut p, &w);
    for (seed, reveal, slot) in [(103, 0, 104), (104, 1, 105), (104, 0, 106)] {
        assert!(randomness::commit(&mut p, &w, key(70), seed, reveal, slot).is_err());
    }
    randomness::commit(&mut p, &w, key(70), 104, 0, 105).unwrap();
    assert!(randomness::commit(&mut p, &w, key(71), 105, 0, 106).is_err());
}
#[test]
fn reveal_rejects_foreign_reseeded_stale_and_repeated_randomness() {
    let w = week();
    let mut p = pool(1);
    enter(&mut p, &w, 1, UP, 1);
    finish(&mut p, &w, 1);
    rest(&mut p, &w);
    assert!(randomness::reveal(&mut p, &w, key(70), 104, 106, [0; 32], 106).is_err());
    randomness::commit(&mut p, &w, key(70), 104, 0, 105).unwrap();
    assert!(randomness::reveal(&mut p, &w, key(71), 104, 106, [0; 32], 106).is_err());
    assert!(randomness::reveal(&mut p, &w, key(70), 105, 106, [0; 32], 106).is_err());
    assert!(randomness::reveal(&mut p, &w, key(70), 104, 105, [0; 32], 106).is_err());
    randomness::reveal(&mut p, &w, key(70), 104, 106, [0; 32], 106).unwrap();
    assert_eq!(p.winner, key(1));
    assert!(randomness::reveal(&mut p, &w, key(70), 104, 106, [0; 32], 106).is_err());
}

#[test]
fn opening_proof_survives_settlement_and_links_the_next_day() {
    let w = week();
    let mut p = pool(0);
    enter(&mut p, &w, 1, UP, 1);
    finish(&mut p, &w, 1);
    assert_eq!(p.rounds[0].opening_observed, 900);
    assert_eq!(p.rounds[0].opening_evidence, [1; 32]);
    assert_eq!(p.rounds[0].evidence, [2; 32]);
    assert_eq!(p.rounds[1].opening_observed, 1050);
    assert_eq!(p.rounds[1].opening_evidence, [2; 32]);
}
