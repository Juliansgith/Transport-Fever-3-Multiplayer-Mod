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

use tpf3mp_bridge::ai::{AiCompany, MAX_AI_LOANS};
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
    pub fn reserve(self, company: &AiCompany) -> f64 {
        self.reserve_with(company, Books::of(company))
    }

    /// The same company survey can price many routes. Total its
    /// income and payments only once for the survey.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn reserve_with(self, company: &AiCompany, books: Books) -> f64 {
        self.reserve_on(company.month, books, |months| {
            company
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
                .sum::<f64>()
        })
    }

    /// The proposed loan is the first and only debt of a new
    /// company. Use the same construction time and wait for fares
    /// as the actual purchase. Do not count unearned income.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn starter_reserve(self, month: u32, term: &LoanTerms, payment: i64) -> f64 {
        let books = Books {
            earning: 0,
            owing: payment,
        };
        let duration = term.duration as f64 / f64::from(month.max(1));
        self.reserve_on(month, books, |months| months.min(duration) * payment as f64)
    }

    #[allow(clippy::cast_precision_loss)]
    fn reserve_on(self, month: u32, books: Books, due: impl Fn(f64) -> f64) -> f64 {
        let month = if month > 0 {
            f64::from(month) / 1000.0
        } else {
            econ::YEAR / 12.0
        };
        let existing = books.earning as f64;
        let shortfall = |seconds: f64| {
            let months = ((self.build_seconds + seconds) / month).ceil() + 1.0;
            let debt = due(months);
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
    /// One twelfth of the lines' trailing profit less the current
    /// annual station and depot charges, billed outside those lines.
    pub earning: i64,
    /// What its loans take a month: each one's payment.
    pub owing: i64,
}

/// Net receipts attributable to a new project by each loan's due
/// date. One slot per loan, even where two fall due in the same month.
pub(crate) type Proceeds = [f64; MAX_AI_LOANS];

#[derive(Debug, Clone, Copy, Default)]
struct Due {
    years: f64,
    balance: i128,
}

/// All payment changes, not just the lowest balance in today's
/// accounts. The new route itself can move the low point earlier.
#[derive(Debug)]
pub(crate) struct Schedule {
    due: Vec<Due>,
}

impl Schedule {
    /// Costs begin now. Tickets and cargo can only pay on arrival.
    pub(crate) fn contribution(
        &self,
        capital: f64,
        running: f64,
        income: f64,
        lag: f64,
    ) -> Proceeds {
        let mut result = Proceeds::default();
        for (sum, date) in result.iter_mut().zip(&self.due) {
            *sum =
                income * (date.years - lag / econ::YEAR).max(0.0) - running * date.years - capital;
        }
        result
    }

    /// A growing operator can improve a projected shortfall, but
    /// cannot spend it as available cash.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn margins(&self, receipts: Proceeds) -> impl Iterator<Item = f64> + '_ {
        self.due
            .iter()
            .zip(receipts)
            .map(|(d, net)| d.balance.max(0) as f64 + net)
    }

    pub(crate) fn permits(&self, receipts: Proceeds) -> bool {
        self.margins(receipts).all(|margin| margin >= 0.0)
    }

    /// A new business has no other lines to cover the fee.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn clears(&self, receipts: Proceeds) -> bool {
        self.due
            .iter()
            .zip(receipts)
            .all(|(d, net)| d.balance as f64 + net >= 0.0)
    }
}

impl Books {
    /// A count alone cannot say when the bank takes the money.
    pub(crate) fn complete_terms(c: &AiCompany) -> bool {
        usize::from(c.loans) == c.owed.len()
            && (c.owed.is_empty()
                || c.month > 0
                    && c.owed
                        .iter()
                        .all(|l| l.months_left > 0 && l.payment > 0 && l.remaining > 0))
    }

    /// A missing payment record is a zero balance due now.
    pub(crate) fn maturity(self, c: &AiCompany, available: i64) -> Option<Schedule> {
        if !Self::complete_terms(c) {
            return Some(Schedule {
                due: vec![Due::default()],
            });
        }
        if c.owed.is_empty() || self.covered() {
            return None;
        }
        let due = c
            .owed
            .iter()
            .map(|loan| {
                let months = loan.months_left;
                let income = i128::from(self.earning) * i128::from(months);
                let paid = c
                    .owed
                    .iter()
                    .map(|l| i128::from(l.payment) * i128::from(l.months_left.min(months)))
                    .sum::<i128>();
                Due {
                    years: f64::from(months) * f64::from(c.month) / (1_000.0 * econ::YEAR),
                    balance: i128::from(available) + income - paid,
                }
            })
            .collect();
        Some(Schedule { due })
    }

    /// A like-for-like replacement keeps the current service. Do
    /// not count a sale credit, extra fares or savings on the new
    /// vehicle. At each payment change the bank can collect before
    /// the last month's receipts, even on an otherwise sound line.
    pub(crate) fn renewal_limit(self, c: &AiCompany, available: i64) -> i64 {
        let Some(schedule) = self.maturity(c, available) else {
            return available;
        };
        let Some(annual) = c
            .lines
            .iter()
            .try_fold(0_i64, |sum, l| Some(sum.saturating_add(l.income?.max(0))))
        else {
            return 0;
        };
        let receipts = annual / 12 + i64::from(annual % 12 != 0);
        let limit = schedule
            .due
            .iter()
            .fold(i128::from(available), |cash, due| {
                cash.min(due.balance - i128::from(receipts))
            });
        i64::try_from(limit.max(0)).unwrap_or(0)
    }

    pub fn of(company: &AiCompany) -> Self {
        Self {
            earning: company
                .lines
                .iter()
                .map(|l| l.profit)
                .fold(0_i64, i64::saturating_add)
                .saturating_sub(company.infrastructure.map_or(0, |i| i.annual.max(0)))
                / 12,
            owing: company
                .owed
                .iter()
                .map(|l| l.payment.max(0))
                .fold(0_i64, i64::saturating_add),
        }
    }

    /// What it must keep in hand: its next months' payments, and what its
    /// lines lose over them where they lose money together. Its loans'
    /// payments alone left the long run's AIs spending what their losing
    /// lines then took, below nothing (2026-10-31).
    pub fn cushion(&self) -> i64 {
        self.owing
            .saturating_add(self.earning.saturating_neg().max(0))
            .saturating_mul(CUSHION_MONTHS)
    }

    /// One month of actual line and facility bills plus the next
    /// instalments. Fares are received on arrival and may be late.
    pub(crate) fn month_of_bills(self, company: &AiCompany) -> i64 {
        self.owing.saturating_add(Self::month_of_costs(company))
    }

    fn month_of_costs(company: &AiCompany) -> i64 {
        let fees = company.infrastructure.map_or(0, |i| i.annual.max(0));
        let annual = company.lines.iter().fold(fees, |sum, l| {
            let spent = l.income.unwrap_or(0).saturating_sub(l.profit).max(0);
            sum.saturating_add(spent)
        });
        annual / 12 + i64::from(annual % 12 != 0)
    }

    /// After the last payment a small company may be able to
    /// replace its only truck between receipts. Keep a full year
    /// of bills plus the debit while placing the order. The new
    /// quote cannot make the service more expensive to run.
    pub(crate) fn keep_truck(c: &AiCompany, price: i64, running: i64) -> bool {
        let [line] = &c.lines[..] else {
            return false;
        };
        let Some(fees) = c.infrastructure else {
            return false;
        };
        let Some(income) = line.income else {
            return false;
        };
        if c.loans != 0
            || !c.owed.is_empty()
            || c.vehicles.len() != 1
            || fees.maintenance_scale == 0
            || fees.annual <= 0
            || price <= 0
            || running <= 0
            || line.round == 0
            || u64::from(line.round) * 1000 > u64::from(c.month) * 12
            || income.saturating_sub(line.profit) < running
            || Self::of(c).earning <= 0
            || Self::recent(c).is_none_or(|net| net <= 0)
        {
            return false;
        }
        // The bank can round the vehicle and facilities separately.
        let bills = Self::month_of_costs(c).saturating_add(1).saturating_mul(13);
        c.money.saturating_sub(price) >= bills && proven_fleet(c)
    }

    /// Cash to get through each of the next twelve months without
    /// another fare. Repaying the bank leaves every operating bill
    /// intact. A newly debt-free company can still run out of cash
    /// between clustered arrivals.
    pub(crate) fn bills_before_fares(company: &AiCompany) -> [i64; 12] {
        let mut bills = [0; 12];
        let running = Self::month_of_costs(company);
        let mut due = 0_i64;
        for (i, total) in (0_u32..).zip(&mut bills) {
            due = due.saturating_add(running);
            for l in company.owed.iter() {
                if l.months_left == 0 || l.months_left > i {
                    due = due.saturating_add(l.payment.max(0));
                }
            }
            *total = due;
        }
        bills
    }

    /// A temporary dip under the borrowing threshold need not trigger
    /// a long loan. Require both the annual and recent run rate, and
    /// enough cash to get through the next month without any fares.
    pub(crate) fn recovers(self, company: &AiCompany, threshold: i64) -> bool {
        if company.lines.is_empty()
            || usize::from(company.loans) != company.owed.len()
            || company.lines.iter().any(|line| line.income.is_none())
            || company.money < self.month_of_bills(company)
        {
            return false;
        }
        let Some(recent) = Self::recent(company) else {
            return false;
        };
        let surplus = self.earning.min(recent).saturating_sub(self.owing);
        surplus > 0 && company.money.saturating_add(surplus) >= threshold
    }

    /// The last three months after facility bills, per month.
    fn recent(company: &AiCompany) -> Option<i64> {
        let quarter = company
            .lines
            .iter()
            .try_fold(0i64, |sum, l| Some(sum.saturating_add(l.recent?)))?;
        let fees = company.infrastructure.map_or(0, |i| i.annual.max(0));
        Some((quarter / 3).saturating_sub(fees / 12))
    }

    /// Largest cumulative gap between receipts and monthly payments
    /// over the year ahead, assuming current earnings continue. Later
    /// surpluses cannot pay instalments already due.
    pub(crate) fn annual_shortfall(self, company: &AiCompany) -> i64 {
        if self.covered() {
            return 0;
        }
        let mut gap = 0_i64;
        for month in 1..=12 {
            let due = company
                .owed
                .iter()
                .filter(|l| l.months_left == 0 || l.months_left >= month)
                .map(|l| l.payment)
                .fold(0_i64, i64::saturating_add);
            // The instalments can only decrease.
            if due <= self.earning {
                break;
            }
            gap = gap.saturating_add(due.saturating_sub(self.earning));
        }
        gap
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
    if usize::from(company.loans) != company.owed.len() {
        return None;
    }
    if company.lines.is_empty() && company.owed.is_empty() {
        // Closing the last line after a loss does not turn an
        // overdraft into a fresh company with starting credit.
        if company.money < 0 {
            return None;
        }
        // No usable opening offer means wait. Falling through to the
        // ordinary size preference used to bypass every term check.
        return start_loan(company);
    }
    let spare = books.earning.saturating_sub(books.owing);
    let fits = |o: &&LoanTerms| {
        #[allow(clippy::cast_precision_loss)]
        payment(o, company.month).is_some_and(|p| p > 0 && spare as f64 >= cover * p as f64)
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
        .filter(|o| {
            o.duration / month >= START_MONTHS && payment(o, company.month).is_some_and(|p| p > 0)
        })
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

/// Without evidence of spare markets Easy does not enter the
/// upper tier of loans, even where the monthly payment is lower.
pub(crate) const LARGE_START: i64 = 40_000_000;

/// The term fee per year and the actual debit must both fall. A
/// smaller instalment alone can hide a much larger interest bill.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn lighter(candidate: &LoanTerms, usual: &LoanTerms, month: u32) -> bool {
    let annual = |o: &LoanTerms| o.amount as f64 * o.percentage as f64 / o.duration as f64;
    candidate.amount > LARGE_START
        && candidate.duration > usual.duration
        && payment(candidate, month)
            .zip(payment(usual, month))
            .is_some_and(|(new, old)| new > 0 && new < old)
        && annual(candidate) < annual(usual)
}

/// The evidence needed before an opening loan above the usual cap
/// can displace an ordinary offer.
#[derive(Clone, Copy)]
pub(crate) enum LargeLoan {
    Exclude,
    OneLine,
    TwoLines,
}

#[allow(clippy::cast_precision_loss)]
pub(crate) fn term_fee(t: &LoanTerms) -> f64 {
    t.amount as f64 * t.percentage as f64 / 1e6
}

/// Earnings per month needed after a year to open the services.
#[allow(clippy::cast_precision_loss)]
fn hurdle(t: &LoanTerms, spend: f64, month: u32) -> f64 {
    (spend + term_fee(t)) / (t.duration as f64 / f64::from(month) - 12.0).max(1.0)
}

/// Cover construction and the first twelve instalments in cash.
/// Keep the term and fee bounds even in modded markets.
#[allow(clippy::cast_precision_loss)]
fn openings(c: &AiCompany, spend: f64) -> impl Iterator<Item = (&LoanTerms, i64)> {
    c.offers.iter().filter_map(move |o| {
        let p = payment(o, c.month)?;
        ((START_NEED / 2..=60_000_000).contains(&o.amount)
            && (START_MONTHS..=24 * 12).contains(&(o.duration / i64::from(c.month)))
            && (0..=120_000).contains(&o.percentage)
            && p > 0
            && o.amount as f64 >= spend + 12.0 * p as f64)
            .then_some((o, p))
    })
}

/// When rail is the only prospect, even the ordinary loan must
/// reach the survey threshold after withholding the cash reserve.
/// Prefer the usual offer. Compare smaller eligible fees if it fails.
pub(crate) fn for_minimum(
    c: &AiCompany,
    usual: LoanTerms,
    minimum: i64,
    reserve: i64,
) -> Option<LoanTerms> {
    let enough = |o: &LoanTerms, p: i64| {
        let cash = c.money.saturating_add(o.amount);
        let held = (cash.max(0) / 100 * reserve).max(p.saturating_mul(CUSHION_MONTHS));
        cash.saturating_sub(held) >= minimum
    };
    for_opening(c, usual, enough)
}

/// Preserve the original financing if it fits. If it cannot
/// get service started, compare fees within the ordinary tiers.
pub(crate) fn for_opening(
    c: &AiCompany,
    usual: LoanTerms,
    enough: impl Fn(&LoanTerms, i64) -> bool,
) -> Option<LoanTerms> {
    if payment(&usual, c.month).is_some_and(|p| enough(&usual, p)) {
        return Some(usual);
    }
    least_fee(c, enough)
}

/// A lone delivery earns nothing on unused capital. Require a year
/// of payments beside the construction margin and running costs.
/// A long round can need even more before the second receipt.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn for_delivery(
    c: &AiCompany,
    usual: LoanTerms,
    choices: impl Iterator<Item = (f64, Opening)> + Clone,
    margin: f64,
) -> Option<LoanTerms> {
    let enough = |term: &LoanTerms, p: i64| {
        let cash = c.money.saturating_add(term.amount) as f64;
        choices.clone().any(|(capital, forecast)| {
            // The bank can also collect between station and depot.
            let reserve = forecast.starter_reserve(c.month, term, p) + p as f64;
            cash >= capital + reserve
                && cash >= margin * capital + forecast.annual_running + 12.0 * p as f64
        })
    };
    let best = least_fee(c, enough);
    if best
        .as_ref()
        .is_none_or(|o| term_fee(o) >= term_fee(&usual))
        && payment(&usual, c.month).is_some_and(|p| enough(&usual, p))
    {
        Some(usual)
    } else {
        best
    }
}

fn least_fee(c: &AiCompany, enough: impl Fn(&LoanTerms, i64) -> bool) -> Option<LoanTerms> {
    openings(c, 0.0)
        .filter(|(o, p)| o.amount <= LARGE_START && enough(o, *p))
        .map(|(o, _)| o)
        .min_by(|a, b| {
            term_fee(a)
                .total_cmp(&term_fee(b))
                .then(a.amount.cmp(&b.amount))
        })
        .cloned()
}

/// With few independent markets the company may
/// never use a large loan. Save over a third of the fee,
/// reduce the monthly bill and leave at least three years after
/// construction to recover the investment.
pub(crate) fn modest_start(c: &AiCompany, usual: &LoanTerms, spend: f64) -> Option<LoanTerms> {
    if usual.amount <= START_MOST || !c.lines.is_empty() || c.loans != 0 || !c.owed.is_empty() {
        return None;
    }
    let old = payment(usual, c.month)?;
    openings(c, spend)
        .filter(|(o, p)| {
            (START_NEED..=START_MOST).contains(&o.amount)
                && o.duration / i64::from(c.month) >= 48
                && *p < old
                && term_fee(o) * 1.5 < term_fee(usual)
        })
        .map(|(o, _)| o)
        .min_by(|a, b| {
            hurdle(a, spend, c.month)
                .total_cmp(&hurdle(b, spend, c.month))
                .then(a.amount.cmp(&b.amount))
        })
        .cloned()
}

/// The sole AI usually takes the ordinary loan. Two priced,
/// unserved markets can justify a longer term. The fee itself
/// must cost less than opening the two services, and the annual
/// earnings needed to repay the bank must fall.
pub(crate) fn for_pair(c: &AiCompany, usual: &LoanTerms, spend: f64) -> Option<LoanTerms> {
    if c.month == 0 || !c.lines.is_empty() || c.loans != 0 || !c.owed.is_empty() {
        return None;
    }
    let target = hurdle(usual, spend, c.month);
    openings(c, spend)
        .map(|(o, _)| o)
        .filter(|o| {
            (START_NEED..=LARGE_START).contains(&o.amount)
                && o.duration > usual.duration
                && term_fee(o) < spend
                && hurdle(o, spend, c.month) < target
        })
        .min_by(|a, b| {
            hurdle(a, spend, c.month)
                .total_cmp(&hurdle(b, spend, c.month))
                .then(a.amount.cmp(&b.amount))
        })
        .cloned()
}

pub(crate) struct OpeningIncome {
    pub annual: f64,
    /// Optional shorter outlook in game seconds and annual profit.
    pub before_renewal: Option<(u32, f64)>,
}

/// A longer schedule can cost more in extra interest than the
/// additional years of service could earn. Allow a year for the
/// first fares. Where the company has to rely on the original
/// buses, count their income only up to the first renewal.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn for_small_market(
    c: &AiCompany,
    usual: &LoanTerms,
    spend: f64,
    three_years: bool,
    forecast: impl FnOnce() -> OpeningIncome,
) -> Option<LoanTerms> {
    if c.month == 0 || !c.lines.is_empty() || c.loans != 0 || !c.owed.is_empty() {
        return None;
    }
    let months = if three_years { 36 } else { 48 };
    let alternatives = || {
        openings(c, spend).map(|(o, _)| o).filter(|o| {
            (START_NEED..=LARGE_START).contains(&o.amount)
                && o.amount < usual.amount
                && o.duration / i64::from(c.month) >= months
                && term_fee(o) < term_fee(usual)
        })
    };
    alternatives().next()?;
    let income = forecast();
    let choose = |annual: f64, life: Option<u32>| {
        if annual <= 0.0 {
            return None;
        }
        let gap = |terms: &LoanTerms| {
            let years = terms.duration as f64 / f64::from(c.month) / 12.0;
            let until = life.map_or(years, |s| years.min(f64::from(s) / crate::econ::YEAR));
            (spend + term_fee(terms) - (until - 1.0).max(0.0) * annual).max(0.0)
        };
        let original = gap(usual);
        alternatives()
            .filter(|o| life.is_none() || term_fee(o) < spend)
            .filter(|o| gap(o) < original)
            .min_by(|a, b| {
                gap(a)
                    .total_cmp(&gap(b))
                    .then_with(|| term_fee(a).total_cmp(&term_fee(b)))
                    .then(a.amount.cmp(&b.amount))
            })
            .cloned()
    };
    // Only trade a long repayment schedule for protection against
    // renewal costs if the new fee is below the cost of opening.
    // If both fees are high, compare them over their full terms.
    income
        .before_renewal
        .and_then(|(life, annual)| choose(annual, Some(life)))
        .or_else(|| choose(income.annual, None))
}

/// Rival startups can initially chase the same travellers. Compare the
/// surplus needed to pay for two lines and the full fee after allowing
/// one year for construction and the first receipts. Unspent principal
/// is available for repayments. Never count it as income.
pub(crate) fn contested_start(
    company: &AiCompany,
    usual: LoanTerms,
    opening: f64,
    large: LargeLoan,
) -> LoanTerms {
    let month = i64::from(company.month);
    if month == 0 || !company.lines.is_empty() || company.loans != 0 || !company.owed.is_empty() {
        return usual;
    }
    let target = hurdle(&usual, opening, company.month);
    // Some later starts only offer long terms above 40 million.
    // Usually require the lower hurdle even if a rival takes our
    // second market. A two-line comparison is only a candidate for
    // a separate check of the actual markets before borrowing.
    let small = hurdle(&usual, opening * 0.5, company.month);
    openings(company, opening)
        .map(|(o, _)| o)
        .filter(|o| {
            (o.amount <= LARGE_START
                || match large {
                    LargeLoan::Exclude => false,
                    LargeLoan::OneLine => hurdle(o, opening * 0.5, company.month) < small,
                    LargeLoan::TwoLines => true,
                })
                && hurdle(o, opening, company.month) < target
        })
        .min_by(|a, b| {
            hurdle(a, opening, company.month)
                .total_cmp(&hurdle(b, opening, company.month))
                .then(a.amount.cmp(&b.amount))
        })
        .cloned()
        .unwrap_or(usual)
}

/// A small, mature fleet can cost much less than the usual 3 million
/// spare. Clear the last debt if the fee still to pay exceeds a full
/// year of operating costs, the company can keep that year in the bank
/// and both recent and annual earnings are positive. Never use a few
/// months of partial running costs to price a full year.
fn retire_expensive_debt(c: &AiCompany, loan: &tpf3mp_bridge::ai::AiLoan) -> bool {
    let year = Books::month_of_costs(c).saturating_mul(12);
    year > 0
        && loan.months_left > 0
        && loan.terms.percentage > 0
        && c.money.saturating_sub(loan.remaining) >= year
        && loan
            .payment
            .saturating_mul(i64::from(loan.months_left))
            .saturating_sub(loan.remaining)
            > year
        && Books::recent(c).is_some_and(|net| net > 0)
        && proven_fleet(c)
}

/// Line assignments and vehicle details can come from different
/// frames. Match every vehicle once before relying on the smaller
/// reserve. Parked vehicles have no line journal for their expenses.
fn proven_fleet(c: &AiCompany) -> bool {
    if c.vehicles.is_empty() || c.vehicles.iter().any(|v| v.idle || v.age < 12) {
        return false;
    }
    let mut assigned = std::collections::BTreeMap::new();
    for v in c.vehicles.iter() {
        let Some(line) = v.line else {
            return false;
        };
        if assigned.insert(v.id.0, line).is_some() {
            return false;
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    c.lines.iter().all(|l| {
        seen.insert(l.id.0)
            && l.income
                .is_some_and(|income| income >= 0 && income >= l.profit)
            && l.problems == 0
            && !l.vehicles.is_empty()
            && l.vehicles
                .iter()
                .all(|v| assigned.remove(&v.0) == Some(l.id))
    }) && assigned.is_empty()
}

/// Return the most expensive affordable loan. A profitable company
/// that can retire its *last* loan still benefits if its earnings fall
/// short of the instalment. That instalment disappears on repayment.
pub fn loan_to_repay(company: &AiCompany, books: &Books) -> Option<LoanTerms> {
    if !books.covered() && (books.earning <= 0 || company.owed.len() != 1 || company.loans != 1) {
        return None;
    }
    company
        .owed
        .iter()
        .filter(|l| {
            l.remaining > 0
                && (company
                    .money
                    .saturating_sub(books.cushion())
                    .saturating_sub(l.remaining)
                    >= REPAY_SPARE
                    || (!books.covered() && retire_expensive_debt(company, l)))
        })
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
            infrastructure: None,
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
    fn only_earnings_before_the_tightest_payment_can_fund_expansion() {
        let mut c = company(
            4_000_000,
            &[1_200_000],
            &[(1_800_000, 160_000), (4_560_000, 40_000)],
        );
        let mut loans = c.owed.to_vec();
        loans[0].months_left = 12;
        loans[1].months_left = 120;
        c.owed = BoundedVec::new(loans).unwrap();
        let maturity = Books::of(&c).maturity(&c, 1_300_000).unwrap();
        // 1.3 million after reservations. At month twelve the loan
        // terms change and the company starts to rebuild its balance.
        assert!(maturity.permits(maturity.contribution(
            200_000.0,
            100_000.0,
            400_000.0,
            econ::YEAR * 0.5
        )));
        assert!(!maturity.permits(maturity.contribution(
            200_001.0,
            100_000.0,
            400_000.0,
            econ::YEAR * 0.5
        )));
        assert!(!maturity.permits(maturity.contribution(
            1.0,
            100_000.0,
            9_000_000.0,
            econ::YEAR * 2.0
        )));
        let gap = Books::of(&c).maturity(&c, 0).unwrap();
        assert!(gap.permits(gap.contribution(100_000.0, 100_000.0, 400_000.0, econ::YEAR * 0.5)));
        assert!(!gap.permits(gap.contribution(100_001.0, 100_000.0, 400_000.0, econ::YEAR * 0.5)));
        c.month = 0;
        let unknown = Books::of(&c).maturity(&c, c.money).unwrap();
        assert!(!unknown.permits(unknown.contribution(1.0, 0.0, 5_000_000.0, 0.0)));
    }

    #[test]
    fn one_month_of_bills_includes_unprofitable_lines_the_depot_and_the_loan() {
        let mut c = company(240_000, &[2_880_000, -240_000], &[(1_200_000, 20_000)]);
        c.infrastructure = Some(tpf3mp_bridge::ai::AiInfrastructure {
            annual: 240_000,
            construction_scale: 1000,
            maintenance_scale: 1000,
        });
        let mut rows = c.lines.into_inner();
        rows[0].income = Some(4_200_005);
        rows[0].recent = Some(660_000);
        rows[1].income = Some(120_000);
        rows[1].recent = Some(-60_000);
        c.lines = BoundedVec::new(rows).unwrap();
        let books = Books::of(&c);
        // 1,920,005 a year, rounded up to 160,001, and 20,000 due.
        assert_eq!(books.month_of_bills(&c), 180_001);
        assert!(books.recovers(&c, 400_000));
        // The recent surplus is only 160,000 against an annual 180,000 per month.
        c.money -= 1;
        assert!(!books.recovers(&c, 400_000));
        c.money += 1;
        c.loans = 2;
        assert!(!books.recovers(&c, 400_000), "one instalment is unknown");
        c.loans = 1;
        let mut rows = c.lines.into_inner();
        rows[0].income = None;
        c.lines = BoundedVec::new(rows).unwrap();
        assert!(!books.recovers(&c, 400_000), "operating costs unknown");
        let mut rows = c.lines.into_inner();
        rows[0].income = Some(4_200_005);
        rows[0].recent = None;
        c.lines = BoundedVec::new(rows).unwrap();
        assert!(!books.recovers(&c, 400_000), "recent earnings unknown");
    }

    #[test]
    fn operating_costs_outlast_the_loan_and_maturities_can_differ() {
        let mut c = company(520_000, &[120_000], &[(70_000, 40_000), (120_000, 10_000)]);
        let mut lines = c.lines.into_inner();
        lines[0].income = Some(480_000);
        c.lines = BoundedVec::new(lines).unwrap();
        let mut loans = c.owed.into_inner();
        loans[0].months_left = 2;
        loans[1].months_left = 0; // No known maturity, keep its payments.
        c.owed = BoundedVec::new(loans).unwrap();
        let bills = Books::bills_before_fares(&c);
        assert_eq!(&bills[..4], &[80_000, 160_000, 200_000, 240_000]);
        assert_eq!(bills[11], 560_000);
        assert_eq!(bills[0], Books::of(&c).month_of_bills(&c));
    }

    #[test]
    fn bad_payment_data_cannot_invert_a_cash_reserve() {
        let c = company(100, &[i64::MIN], &[(i64::MAX, i64::MAX), (i64::MAX, 1)]);
        let b = Books::of(&c);
        assert_eq!(b.owing, i64::MAX);
        assert_eq!(b.cushion(), i64::MAX);
        assert_eq!(b.month_of_bills(&c), i64::MAX);
        assert_eq!(Books::bills_before_fares(&c), [i64::MAX; 12]);
        assert!(offer_to_take(&c, &b, true, 1.0).is_none());
        let c = company(-5, &[12_000], &[(i64::MAX, i64::MAX)]);
        assert!(loan_to_repay(&c, &Books::of(&c)).is_none());
    }

    #[test]
    fn money_earned_after_the_last_payment_cannot_make_it_on_time() {
        // Earnings 80k/month. The larger payment ends after four
        // months. By December the annual total has a 40k shortfall,
        // but the balance first falls 280k by April.
        let mut c = company(
            390_000,
            &[960_000],
            &[(400_000, 100_000), (600_000, 50_000)],
        );
        let mut owed = c.owed.into_inner();
        owed[0].months_left = 4;
        owed[1].months_left = 12;
        c.owed = BoundedVec::new(owed).unwrap();
        assert_eq!(Books::of(&c).annual_shortfall(&c), 280_000);
    }

    #[test]
    fn four_paying_lines_can_still_fall_short_after_station_and_depot_bills() {
        // Ordinary 1960 start, month 35. The loan is still due every
        // month. Four positive line journals hid a real overdraft.
        let mut c = company(
            -114_922,
            &[761_957, 390_479, 22_075, 437_381],
            &[(1_458_322, 108_334)],
        );
        c.infrastructure = Some(tpf3mp_bridge::ai::AiInfrastructure {
            annual: 448_000,
            construction_scale: 3_200,
            maintenance_scale: 3_200,
        });
        let books = Books::of(&c);
        assert_eq!(books.earning, (1_611_892 - 448_000) / 12);
        assert!(!books.covered());
        assert_eq!(offer_to_take(&c, &books, true, 1.0), None);
        c.infrastructure.as_mut().unwrap().annual = 200_000;
        assert!(Books::of(&c).covered());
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
    fn closing_the_last_line_does_not_make_an_overdraft_a_fresh_start() {
        let mut c = company(-1, &[], &[]);
        let offer = |c: &AiCompany| offer_to_take(c, &Books::of(c), false, 3.0);
        assert!(offer(&c).is_none());
        c.money = 0;
        assert!(offer(&c).is_some());
        // A missing schedule does not make us debt free.
        c.loans = 1;
        assert!(offer(&c).is_none());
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
    fn a_contested_opening_allows_a_year_for_the_first_fares_and_counts_the_full_fee() {
        let mut c = company(0, &[], &[]);
        let usual = terms(6_000_000, 36, 3);
        let patient = terms(23_000_000, 168, 10);
        let quote =
            |c: &AiCompany| contested_start(c, usual.clone(), 1_025_334.0, LargeLoan::Exclude);
        // A longer term alone is no reason to pay a higher fee.
        for candidate in [
            terms(27_000_000, 72, 10), // too little time to recover its fee
            terms(6_000_000, 40, 10),  // lower payment, higher required earnings
            terms(26_000_000, 300, 30),
            terms(80_000_000, 720, 1),
        ] {
            c.offers = BoundedVec::new(vec![usual.clone(), candidate]).unwrap();
            assert_eq!(quote(&c), usual);
        }
        c.offers = BoundedVec::new(vec![usual.clone(), patient.clone()]).unwrap();
        assert_eq!(quote(&c), patient);
        // The bank can offer a long term with higher monthly payments.
        // Its unspent principal can pay the bank during the first year.
        // A shorter, dear offer must not win on the nominal rate alone.
        let expensive = terms(25_000_000, 60, 9);
        let longer = terms(26_000_000, 240, 12);
        c.offers = BoundedVec::new(vec![expensive.clone(), longer.clone()]).unwrap();
        assert_eq!(
            contested_start(&c, expensive, 1_025_334.0, LargeLoan::Exclude),
            longer
        );
        let bigger = terms(27_000_000, 144, 10);
        c.offers = BoundedVec::new(vec![usual.clone(), bigger.clone()]).unwrap();
        assert!(payment(&bigger, c.month) > payment(&usual, c.month));
        assert_eq!(quote(&c), bigger);
        // Conversely a small, long-lived loan can be plenty.
        let small = terms(3_000_000, 60, 4);
        c.offers = BoundedVec::new(vec![usual.clone(), small.clone()]).unwrap();
        assert_eq!(quote(&c), small);
        c.loans = 1;
        assert_eq!(quote(&c), usual);
        c.loans = 0;
        c.month = 0;
        assert_eq!(quote(&c), usual);
    }

    #[test]
    fn an_unknown_month_or_only_unusable_terms_do_not_trigger_a_fallback_loan() {
        let mut c = company(0, &[], &[]);
        let books = Books::of(&c);
        c.month = 0;
        assert!(offer_to_take(&c, &books, true, 1.25).is_none());
        c.month = 121_750;
        c.offers = BoundedVec::new(vec![
            terms(5_000_000, 12, 4),
            terms(0, 120, 0),
            terms(3_000_000, 60, -1),
        ])
        .unwrap();
        assert!(offer_to_take(&c, &books, false, 2.0).is_none());
        c.offers = BoundedVec::new(vec![terms(5_000_000, 12, 4)]).unwrap();
        assert!(offer_to_take(&c, &books, true, 1.25).is_none());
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
    fn only_a_proven_fleet_may_retire_its_last_loan_on_a_years_costs() {
        use tpf3mp_bridge::ai::{AiInfrastructure, AiVehicle};
        use tpf3mp_proto::action::VehicleId;
        // The outstanding fee exceeds a year of actual running costs.
        // Leave that whole year in cash even after paying off the bank.
        let mut c = company(8_000_000 + 210_000, &[510_000], &[(8_000_000, 175_000)]);
        c.owed = BoundedVec::new(vec![AiLoan {
            terms: terms(16_000_000, 96, 5),
            remaining: 8_000_000,
            payment: 175_000,
            months_left: 48,
        }])
        .unwrap();
        c.infrastructure = Some(AiInfrastructure {
            annual: 60_000,
            construction_scale: 1000,
            maintenance_scale: 1000,
        });
        let mut l = c.lines[0].clone();
        l.income = Some(660_000);
        l.recent = Some(100_000);
        l.vehicles = BoundedVec::new(vec![VehicleId(7)]).unwrap();
        c.lines = BoundedVec::new(vec![l.clone()]).unwrap();
        let v = AiVehicle {
            id: VehicleId(7),
            line: Some(l.id),
            model: Text::new("bus.mdl").unwrap(),
            worn: 20,
            idle: false,
            age: 12,
        };
        c.vehicles = BoundedVec::new(vec![v.clone()]).unwrap();
        let retires = |c: &AiCompany| loan_to_repay(c, &Books::of(c)).is_some();
        assert!(retires(&c));
        c.money -= 1;
        assert!(!retires(&c));
        c.money += 1;
        for weak in [
            AiLine {
                income: None,
                ..l.clone()
            },
            AiLine {
                recent: Some(14_000),
                ..l.clone()
            },
            AiLine {
                problems: 1,
                ..l.clone()
            },
        ] {
            c.lines = BoundedVec::new(vec![weak]).unwrap();
            assert!(!retires(&c));
        }
        // A vehicle can disappear from the second half of a sliced
        // report, or be awaiting assignment in the depot. Neither
        // supplies a full year of costs to the listed line.
        c.lines = BoundedVec::new(vec![AiLine {
            vehicles: BoundedVec::new(vec![v.id, VehicleId(8)]).unwrap(),
            ..l.clone()
        }])
        .unwrap();
        assert!(!retires(&c));
        c.lines = BoundedVec::new(vec![l]).unwrap();
        for other in [
            AiVehicle {
                id: VehicleId(8),
                ..v.clone()
            },
            AiVehicle {
                line: Some(LineId(4)),
                ..v.clone()
            },
            AiVehicle {
                idle: true,
                line: None,
                ..v.clone()
            },
        ] {
            c.vehicles = BoundedVec::new(vec![other]).unwrap();
            assert!(!retires(&c));
        }
        c.vehicles = BoundedVec::new(vec![v.clone(), v.clone()]).unwrap();
        assert!(!retires(&c));
        c.vehicles = BoundedVec::new(vec![AiVehicle { age: 11, ..v }]).unwrap();
        assert!(!retires(&c));
        c.vehicles = BoundedVec::default();
        assert!(!retires(&c));
    }

    #[test]
    fn retiring_the_last_debt_stops_the_instalments_that_earnings_cannot_yet_cover() {
        let c = company(19_000_000, &[1_200_000], &[(15_000_000, 150_000)]);
        assert!(!Books::of(&c).covered());
        assert!(loan_to_repay(&c, &Books::of(&c)).is_some());
        // Still leave the entire payment cushion plus the operating reserve.
        let tight = company(18_500_000, &[1_200_000], &[(15_000_000, 150_000)]);
        assert!(loan_to_repay(&tight, &Books::of(&tight)).is_none());
        let several = company(
            19_000_000,
            &[1_200_000],
            &[(15_000_000, 150_000), (1_000_000, 200_000)],
        );
        assert!(loan_to_repay(&several, &Books::of(&several)).is_none());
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

    #[test]
    fn new_income_can_move_the_lowest_balance_to_an_earlier_instalment() {
        let mut c = company(
            6_200_000,
            &[600_000],
            &[(4_500_000, 200_000), (11_000_000, 100_000)],
        );
        let mut loans = c.owed.to_vec();
        loans[0].months_left = 24;
        loans[1].months_left = 120;
        for reverse in [false, true] {
            if reverse {
                loans.reverse();
            }
            c.owed = BoundedVec::new(loans.clone()).unwrap();
            let bank = Books::of(&c).maturity(&c, c.money).unwrap();
            // The company still needs to grow to meet its last loan.
            // A delayed route improves year ten but at year two there
            // is only 200,000 left, plus one year of sales less two
            // years of costs. Nobody at the bank waits for year ten.
            let project = |cost| bank.contribution(cost, 60_000.0, 360_000.0, econ::YEAR);
            assert!(bank.permits(project(440_000.0)));
            assert!(!bank.permits(project(440_001.0)));
            assert!(!bank.clears(project(440_000.0)));
        }
    }
}
