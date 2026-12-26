//! The AI's money (docs/AI_PLAYERS.md, "Money"), as a player keeps it: what
//! its lines earn and its loans cost a month, what it keeps in hand for the
//! payments to come, whether a loan pays its way, and which loan to take.
//!
//! A room's loans are paid back each of the game's months, interest and a
//! part of what is owed together (tpf3mp/companies.lua, "loans"). An AI
//! that borrowed whenever it ran short, whatever its lines earned, owed
//! 86 million in the long run of 2026-10-30, paying 8 million in interest a
//! month on lines that earned under one (investigation/AI_PLAYERS_2026-10-29.md,
//! "Money").

use tpf3mp_bridge::ai::AiCompany;
use tpf3mp_proto::action::LoanTerms;

use crate::econ;

/// Cash required *in addition to* construction and vehicle purchases.
/// A freight train pays in lumps. Cover construction, the first trip and
/// the interval to the next load, including the month in which the bank
/// can debit the account before the train arrives. Credit no future
/// orders or extra loans. Positive earnings from existing lines get only
/// half credit until the new service has proved itself.
#[derive(Debug, Clone, Copy)]
pub struct Opening {
    pub build_seconds: f64,
    pub first_seconds: f64,
    pub round_seconds: f64,
    pub annual_fares: f64,
    pub annual_running: f64,
    pub vehicles: u32,
    pub departure_gap: f64,
}

impl Opening {
    #[allow(clippy::cast_precision_loss)]
    pub fn reserve(self, company: &AiCompany) -> f64 {
        let books = Books::of(company);
        let month = if company.month > 0 {
            f64::from(company.month) / 1000.0
        } else {
            econ::YEAR / 12.0
        };
        let existing = books.earning as f64;
        let shortfall = |seconds: f64| {
            let months = ((self.build_seconds + seconds) / month).ceil() + 1.0;
            let debt = company
                .owed
                .iter()
                .map(|loan| {
                    let due = if loan.months_left == 0 {
                        months
                    } else {
                        months.min(f64::from(loan.months_left))
                    };
                    due * loan.payment as f64
                })
                .sum::<f64>();
            // The first vehicle runs now, the others are bought as
            // they depart. Set aside every purchase price in full but
            // charge running costs only for time in service.
            let fleet = self.vehicles.max(1);
            let active = (0..fleet)
                .map(|i| (seconds - f64::from(i) * self.departure_gap).max(0.0))
                .sum::<f64>();
            debt - months * existing.min(0.0) - (months - 1.0) * existing.max(0.0) * 0.5
                + self.annual_running * active / f64::from(fleet) / econ::YEAR
        };
        let first = self.annual_fares * self.round_seconds / econ::YEAR;
        (books.cushion() as f64)
            .max(shortfall(self.first_seconds))
            .max(shortfall(self.first_seconds + self.round_seconds) - first * 0.75)
    }
}

/// How many months of loan payments it keeps in hand before it spends: the
/// payments fall due whatever its lines earn.
pub const CUSHION_MONTHS: i64 = 4;
/// Cash beyond its cushion and a loan's whole remainder by this much, it
/// pays that loan back early, the dearest first.
pub const REPAY_SPARE: i64 = 3_000_000;

/// Its money a month, from what the game says of its company.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Books {
    /// What its lines earn a month, their running costs taken off: their
    /// profit over the last twelve months, a twelfth of it.
    pub earning: i64,
    /// What its loans take a month: each one's payment.
    pub owing: i64,
}

impl Books {
    pub fn of(company: &AiCompany) -> Self {
        Self {
            earning: company.lines.iter().map(|l| l.profit).sum::<i64>() / 12,
            owing: company.owed.iter().map(|l| l.payment).sum(),
        }
    }

    /// What it must keep in hand: its next months' payments, and what its
    /// lines lose over them where they lose money together. Its loans'
    /// payments alone left the long run's AIs spending what their losing
    /// lines then took, below nothing (2026-10-31).
    pub fn cushion(&self) -> i64 {
        (self.owing + (-self.earning).max(0)) * CUSHION_MONTHS
    }

    /// Whether what its lines earn covers what its loans take.
    pub fn covered(&self) -> bool {
        self.earning >= self.owing
    }
}

/// The regular instalment in companies.lua. The fee covers the entire
/// term, and the game rounds principal and interest independently. Only
/// the last instalment corrects the residuals.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn payment(offer: &LoanTerms, month: u32) -> Option<i64> {
    if month == 0 || offer.amount <= 0 || offer.duration <= 0 || offer.percentage < 0 {
        return None;
    }
    let months = (offer.duration as f64 / f64::from(month)).round().max(1.0);
    let share = offer.amount as f64 / months;
    let interest = share * (offer.percentage as f64 / 1e6);
    Some((share.round() + interest.round()) as i64)
}

/// The loan to take, if any. To start, what its first lines need at the
/// least interest ([`start_loan`]). Once it runs lines,
/// only one whose payment what its lines earn over what its loans take
/// already covers `cover` times over, of those the largest (`big`) or the
/// smallest. A company whose lines do not pay borrows nothing more:
/// borrowing to pay its loans is how the AI ran into debt.
pub fn offer_to_take(
    company: &AiCompany,
    books: &Books,
    big: bool,
    cover: f64,
) -> Option<LoanTerms> {
    let starting = company.lines.is_empty() && company.owed.is_empty();
    if starting && let Some(offer) = start_loan(company) {
        return Some(offer);
    }
    let spare = books.earning - books.owing;
    let fits = |o: &&LoanTerms| {
        if starting {
            return true;
        }
        #[allow(clippy::cast_precision_loss)]
        payment(o, company.month).is_some_and(|p| spare as f64 >= cover * p as f64)
    };
    let fitting = company.offers.iter().filter(fits);
    if big {
        fitting.max_by_key(|o| o.amount)
    } else {
        fitting.min_by_key(|o| o.amount)
    }
    .cloned()
}

/// What its first lines need, at least: bus and truck lines of half a
/// million or so each, its railways waiting on its lines' earnings.
pub const START_NEED: i64 = 5_000_000;
/// The most it starts on where an offer within it lends what it needs:
/// what it does not build on in its first years it pays interest on.
pub const START_MOST: i64 = 15_000_000;
/// The fewest of the game's months a loan to start with is paid back over:
/// one paid back within the year takes so much a month no new line carries
/// it (the long run's 5 million over 12 months, 425,750 a month).
pub const START_MONTHS: i64 = 24;

/// The loan to start with: of those paid back over [`START_MONTHS`] or
/// more, the one at the least interest that lends what its first lines
/// need ([`START_NEED`]), the smallest of equals; else the least interest of
/// any. A loan can only be paid back whole, and what it does not build on
/// it pays interest on: run 52's AIs started on 27 and 23 million at 10 %,
/// built bus lines for about five, and by 1930 had paid some 13 and 9
/// million off their loans with all their lines in profit, 13.7 and 7.1
/// million below nothing, 13.6 and 14.3 million still owed. None where the
/// game's month is not known.
fn start_loan(company: &AiCompany) -> Option<LoanTerms> {
    let month = i64::from(company.month);
    if month == 0 {
        return None;
    }
    let long: Vec<&LoanTerms> = company
        .offers
        .iter()
        .filter(|o| o.duration / month >= START_MONTHS)
        .collect();
    let cheapest = |list: &mut dyn Iterator<Item = &&LoanTerms>| {
        list.min_by_key(|o| (o.percentage, o.amount))
            .map(|o| (*o).clone())
    };
    // Of those that lend what it needs and no more than it can put to
    // work, the one that takes least a month for what it lends: its first
    // lines earn little, and a loan paid back over many years leaves them
    // room (a line between two towns takes a year to show what it earns).
    #[allow(clippy::cast_precision_loss)]
    let lightest = long
        .iter()
        .filter(|o| (START_NEED..=START_MOST).contains(&o.amount))
        .filter_map(|o| {
            let pays = payment(o, company.month)?;
            Some((pays as f64 / o.amount as f64, *o))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.amount.cmp(&b.1.amount)))
        .map(|(_, o)| o.clone());
    lightest
        .or_else(|| cheapest(&mut long.iter().filter(|o| o.amount >= START_NEED)))
        .or_else(|| cheapest(&mut long.iter()))
}

/// The loan to pay back early, if any: the dearest whose whole remainder
/// its cash covers beyond its cushion by [`REPAY_SPARE`], while its lines
/// cover its loans.
pub fn loan_to_repay(company: &AiCompany, books: &Books) -> Option<LoanTerms> {
    if !books.covered() {
        return None;
    }
    company
        .owed
        .iter()
        .filter(|l| company.money - books.cushion() - l.remaining >= REPAY_SPARE)
        .max_by_key(|l| l.terms.percentage)
        .map(|l| l.terms.clone())
}

#[cfg(test)]
mod tests {
    use tpf3mp_bridge::ai::{AiLine, AiLoan};
    use tpf3mp_proto::{BoundedVec, Text, action::LineId};

    use super::*;

    fn terms(amount: i64, months: i64, term_percent: i64) -> LoanTerms {
        LoanTerms {
            kind: Text::new("Large").unwrap(),
            amount,
            duration: months * 121_750,
            percentage: term_percent * 10_000,
            birth_day: None,
            cooldown_until: None,
            last_pay_day: None,
            times_paid: None,
            id: Some(1),
        }
    }

    fn company(money: i64, profits: &[i64], owed: &[(i64, i64)]) -> AiCompany {
        AiCompany {
            company: Some(1),
            money,
            year: 1926,
            stations: BoundedVec::default(),
            depots: BoundedVec::default(),
            lines: BoundedVec::new(
                profits
                    .iter()
                    .enumerate()
                    .map(|(i, p)| AiLine {
                        id: LineId(u32::try_from(i).unwrap()),
                        name: Text::new("Line").unwrap(),
                        stops: BoundedVec::default(),
                        vehicles: BoundedVec::default(),
                        load: 50,
                        waiting: 0,
                        profit: *p,
                        income: None,
                        recent: None,
                        problems: 0,
                        round: 0,
                    })
                    .collect(),
            )
            .unwrap(),
            vehicles: BoundedVec::default(),
            offers: BoundedVec::new(vec![terms(500_000, 6, 5), terms(27_000_000, 144, 10)])
                .unwrap(),
            loans: u8::try_from(owed.len()).unwrap(),
            owed: BoundedVec::new(
                owed.iter()
                    .map(|(remaining, payment)| AiLoan {
                        terms: terms(27_000_000, 144, 10),
                        remaining: *remaining,
                        payment: *payment,
                        months_left: 100,
                    })
                    .collect(),
            )
            .unwrap(),
            month: 121_750,
        }
    }

    #[test]
    fn loans_cost_the_two_rounded_shares_shown_in_the_finance_window() {
        assert_eq!(payment(&terms(27_000_000, 144, 10), 121_750), Some(206_250));
        assert_eq!(payment(&terms(61_000_000, 216, 10), 121_750), Some(310_648));
        assert_eq!(payment(&terms(1_200, 12, 0), 121_750), Some(100));
        assert_eq!(payment(&terms(1_000, 3, 5), 121_750), Some(350));
        assert_eq!(payment(&terms(500_000, 6, 5), 121_750), Some(87_500));
        assert_eq!(payment(&terms(500_000, 6, 5), 0), None, "a month unknown");
    }

    #[test]
    fn it_borrows_to_start_and_then_only_what_its_lines_carry() {
        // Starting: no lines, no loans: the largest for Hard.
        let start = company(0, &[], &[]);
        let books = Books::of(&start);
        assert_eq!(
            offer_to_take(&start, &books, true, 1.25).map(|o| o.amount),
            Some(27_000_000)
        );
        // Its lines lose money: nothing more, however short it is.
        let losing = company(100_000, &[-1_200_000, -600_000], &[(20_000_000, 300_000)]);
        let books = Books::of(&losing);
        assert!(!books.covered());
        assert_eq!(offer_to_take(&losing, &books, true, 1.25), None);
        // Its lines earn 1.2 million a month over its loans' 300,000: the
        // small loan's 87,500 a month is carried, the large one's 206,250
        // too at 1.25 times over (900,000 spare).
        let earning = company(100_000, &[14_400_000], &[(20_000_000, 300_000)]);
        let books = Books::of(&earning);
        assert_eq!(books.earning, 1_200_000);
        assert_eq!(
            offer_to_take(&earning, &books, true, 1.25).map(|o| o.amount),
            Some(27_000_000)
        );
        // At three times over the large loan still fits. At five
        // times over only the small one fits.
        assert_eq!(
            offer_to_take(&earning, &books, true, 3.0).map(|o| o.amount),
            Some(27_000_000)
        );
        assert_eq!(
            offer_to_take(&earning, &books, true, 5.0).map(|o| o.amount),
            Some(500_000)
        );
    }

    #[test]
    fn it_starts_on_a_loan_its_first_lines_can_carry() {
        // The long run's offers: 5 million paid back in a year, 6 over
        // three years, 27 over twelve, 23 over fourteen.
        let mut start = company(0, &[], &[]);
        start.offers = BoundedVec::new(vec![
            terms(5_000_000, 12, 4),
            terms(6_000_000, 36, 3),
            terms(27_000_000, 144, 10),
            terms(23_000_000, 168, 10),
        ])
        .unwrap();
        let books = Books::of(&start);
        // Every difficulty: what its first lines need at the least interest,
        // 6 million over three years at 3 %, never the year's 433,334 a
        // month nor 27 million at 10 % it would not build on.
        for big in [true, false] {
            let offer = offer_to_take(&start, &books, big, 1.25).unwrap();
            assert_eq!(offer.amount, 6_000_000);
            assert!(payment(&offer, start.month).unwrap() < 200_000);
        }
        // Where no offer lends that much, the cheapest of the long ones;
        // never the year's.
        start.offers = BoundedVec::new(vec![
            terms(3_000_000, 12, 2),
            terms(4_000_000, 48, 6),
            terms(4_500_000, 60, 5),
        ])
        .unwrap();
        let offer = offer_to_take(&start, &books, false, 2.0).unwrap();
        assert_eq!(offer.amount, 4_500_000);
    }

    #[test]
    fn it_keeps_its_losses_in_hand_as_well_as_its_payments() {
        // Its lines lose 1.2 million a year together, 100,000 a month: four
        // months of that beside four of its loan's 300,000.
        let losing = company(5_000_000, &[-1_200_000], &[(20_000_000, 300_000)]);
        assert_eq!(Books::of(&losing).cushion(), 1_600_000);
        // Earning, only the payments.
        let earning = company(5_000_000, &[1_200_000], &[(20_000_000, 300_000)]);
        assert_eq!(Books::of(&earning).cushion(), 1_200_000);
    }

    #[test]
    fn it_keeps_its_next_payments_in_hand_and_pays_back_when_flush() {
        let flush = company(30_000_000, &[24_000_000], &[(10_000_000, 400_000)]);
        let books = Books::of(&flush);
        assert_eq!(books.cushion(), 1_600_000);
        // 30 million less 1.6 cushion less the 10 owed leaves over 3.
        assert!(loan_to_repay(&flush, &books).is_some());
        let tight = company(12_000_000, &[24_000_000], &[(10_000_000, 400_000)]);
        assert_eq!(loan_to_repay(&tight, &Books::of(&tight)), None);
        // Never while its lines do not cover its loans.
        let losing = company(30_000_000, &[-1_000_000], &[(10_000_000, 400_000)]);
        assert_eq!(loan_to_repay(&losing, &Books::of(&losing)), None);
    }
}
