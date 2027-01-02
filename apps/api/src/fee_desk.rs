//! The fee desk (module FeeRecords; the receipt pages are FeeReceipts), see `docs/FEES.md`: a payment
//! received in cash, by cheque, UPI or bank transfer outside the app, with a receipt; a reversal of one
//! entered by mistake; and reminders to the parents. Online payment is not built.
//!
//! A payment covers the oldest due first, each with its late fee on the day it was paid. Rows of
//! `payments` and `payment_allocations` are only ever added: a reversal is the same amount below zero,
//! at most once, and leaves the receipt cancelled. The idempotency key makes a double tap one payment.
//! Receipt numbers count per school and year without a gap: the counter row is held until the end.
//!
//! What is held, in this order: the year, the dues of the student by id, the counter, the logins. A
//! message names the child and never an amount, a reason or a number of money.

use crate::{
    auth::{Auth, lock_users, share_users},
    codes::parents_of_each,
    db::{PAGE_MAX, SchoolDb, held_in_order},
    error::*,
    fee_rules::{self, Owed},
    fees::{Due, amount, due_now, dues_of, my_child, reason_of, reminded_on, section_of, to_pay},
    models::*,
    notify::{About, TITLE_MAX, cut_both, tell},
    setup::shared_year,
    superadmin::today_in_india,
};
use axum::{
    Json,
    extract::{Path, Query},
    http::StatusCode,
};
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use sea_orm::{sea_query::Expr, *};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use utoipa::{IntoParams, ToSchema};

/// A payment entered later, such as a cheque from the weekend: so many days back at most
const DAYS_BACK: i64 = 60;
/// Letters
const REFERENCE_MAX: usize = 100;
const NOTE_MAX: usize = 300;
/// Students in one press of "Send reminders"
const REMIND_MAX: usize = 500;
/// A reminder goes for what is due now or within so many days
const REMIND_AHEAD: i64 = 7;

// ── The receipt ─────────────────────────────────────────────────────────────

#[derive(Serialize, ToSchema)]
pub struct ReceiptLine {
    pub head: String,
    pub head_hi: Option<String>,
    pub cycle: FeeCycle,
    pub period_start: NaiveDate,
    /// What of this payment went to it, its late fee included
    #[schema(value_type = f64)]
    pub amount: Decimal,
    /// The late fee of it that this payment covered
    #[schema(value_type = f64)]
    pub late_fee: Decimal,
}

#[derive(Serialize, ToSchema)]
pub struct Receipt {
    pub id: u64,
    pub receipt_no: String,
    pub payment_id: u64,
    pub student_id: u64,
    pub admission_no: String,
    pub name: String,
    pub name_hi: Option<String>,
    pub section_name: Option<String>,
    pub paid_on: NaiveDate,
    #[schema(value_type = f64)]
    pub amount: Decimal,
    pub mode: PaymentMode,
    /// Cheque no. or UTR
    pub reference: Option<String>,
    pub received_by: Option<String>,
    pub lines: Vec<ReceiptLine>,
    /// What the student has to pay today: worked out when the receipt is opened, not when it was made
    #[schema(value_type = f64)]
    pub to_pay_today: Decimal,
    pub cancelled_at: Option<DateTime<Utc>>,
    /// Only for the office
    pub cancel_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub(crate) async fn receipt_of(
    db: &SchoolDb,
    r: receipts::Model,
    for_office: bool,
) -> Res<Receipt> {
    let p = db
        .one(payments::Entity::find_by_id(r.payment_id))
        .await?
        .ok_or(NOT_FOUND)?;
    let s = db
        .one(students::Entity::find_by_id(p.student_id))
        .await?
        .ok_or(NOT_FOUND)?;
    let q =
        payment_allocations::Entity::find().filter(payment_allocations::Column::PaymentId.eq(p.id));
    let parts = db.all(q).await?;
    let q = student_fees::Entity::find()
        .filter(student_fees::Column::Id.is_in(parts.iter().map(|x| x.student_fee_id)));
    let dues: HashMap<u64, Due> = dues_of(db, q)
        .await?
        .into_iter()
        .map(|d| (d.row.id, d))
        .collect();
    // What earlier payments, and their reversals, covered of the same dues
    let q = payment_allocations::Entity::find()
        .filter(
            payment_allocations::Column::StudentFeeId.is_in(parts.iter().map(|x| x.student_fee_id)),
        )
        .filter(payment_allocations::Column::PaymentId.lt(p.id));
    let mut earlier: HashMap<u64, Decimal> = HashMap::new();
    for x in db.all(q).await? {
        *earlier.entry(x.student_fee_id).or_default() += x.amount;
    }
    let mut lines = vec![];
    for x in parts {
        let Some(d) = dues.get(&x.student_fee_id) else {
            continue;
        };
        // A due is covered fee first, then its late fee: what of this payment lies past the fee
        let fee = d.row.amount - d.row.concession;
        let from = earlier
            .get(&d.row.id)
            .copied()
            .unwrap_or_default()
            .max(Decimal::ZERO);
        let late = ((from + x.amount).min(fee + d.row.fine) - from.max(fee)).max(Decimal::ZERO);
        lines.push((
            (d.row.due_on, d.row.id),
            ReceiptLine {
                head: d.head.name.clone(),
                head_hi: d.head.name_hi.clone(),
                cycle: d.fee.cycle,
                period_start: d.row.period_start,
                amount: x.amount,
                late_fee: late,
            },
        ));
    }
    lines.sort_by_key(|l| l.0);
    let received_by = match p.received_by {
        Some(id) => db.one(users::Entity::find_by_id(id)).await?.map(|u| u.name),
        None => None,
    };
    let open = student_fees::Entity::find()
        .filter(student_fees::Column::StudentId.eq(s.id))
        .filter(crate::fees::open());
    let still = to_pay(&dues_of(db, open).await?, today_in_india()).now;
    Ok(Receipt {
        id: r.id,
        receipt_no: r.receipt_no,
        payment_id: p.id,
        student_id: s.id,
        admission_no: s.admission_no,
        section_name: section_of(db, s.id).await?,
        name: s.name,
        name_hi: s.name_hi,
        paid_on: p.paid_on,
        amount: p.amount,
        mode: p.mode,
        reference: p.reference,
        received_by,
        lines: lines.into_iter().map(|(_, l)| l).collect(),
        to_pay_today: still,
        cancelled_at: r.cancelled_at,
        cancel_reason: r.cancel_reason.filter(|_| for_office),
        created_at: r.created_at,
    })
}

async fn receipt_of_payment(db: &SchoolDb, payment: u64, for_office: bool) -> Res<Receipt> {
    let q = receipts::Entity::find().filter(receipts::Column::PaymentId.eq(payment));
    let r = db.one(q).await?.ok_or(NOT_FOUND)?;
    receipt_of(db, r, for_office).await
}

/// One receipt, also a cancelled one
#[utoipa::path(get, path = "/fee-receipts/{id}", tag = "fees", params(("id" = u64, Path)),
    responses((status = 200, body = Receipt), (status = 404, body = ApiError)))]
pub async fn get_receipt(a: Auth, Path(id): Path<u64>) -> Res<Json<Receipt>> {
    let r =
        a.db.one(receipts::Entity::find_by_id(id))
            .await?
            .ok_or(NOT_FOUND)?;
    Ok(Json(receipt_of(&a.db, r, true).await?))
}

/// One receipt of a child of mine
///
/// 404 for a receipt of another child.
#[utoipa::path(get, path = "/me/fee-receipts/{id}", tag = "fees", params(("id" = u64, Path)),
    responses((status = 200, body = Receipt), (status = 404, body = ApiError)))]
pub async fn my_receipt(a: Auth, Path(id): Path<u64>) -> Res<Json<Receipt>> {
    let db = &a.db;
    let r = db
        .one(receipts::Entity::find_by_id(id))
        .await?
        .ok_or(NOT_FOUND)?;
    let p = db
        .one(payments::Entity::find_by_id(r.payment_id))
        .await?
        .ok_or(NOT_FOUND)?;
    my_child(&a, Some(p.student_id)).await?;
    Ok(Json(receipt_of(db, r, false).await?))
}

// ── Taking a payment ────────────────────────────────────────────────────────

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TakePayment {
    student_id: u64,
    #[schema(value_type = f64)]
    amount: Decimal,
    /// CASH, CHEQUE, UPI or BANK: received outside the app
    mode: PaymentMode,
    /// Empty: today. Up to 60 days back
    paid_on: Option<NaiveDate>,
    /// Cheque no. or UTR, needed for all but cash
    reference: Option<String>,
    note: Option<String>,
    /// Made by the app or panel for each payment, 8 to 100 letters: the same one again records nothing
    idempotency_key: String,
}

fn text_of(typed: Option<String>, max: usize) -> Res<Option<String>> {
    let t = typed
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    match t.as_ref().is_some_and(|t| t.chars().count() > max) {
        true => Err(bad("too_long")),
        false => Ok(t),
    }
}

fn key_of(typed: &str) -> Res<String> {
    let fits = (8..=100).contains(&typed.len())
        && typed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    match fits {
        true => Ok(typed.into()),
        false => Err(bad("key_wrong")),
    }
}

/// The next receipt number of this year. The counter row stays held until the transaction ends, so
/// two desks at once get two numbers and a payment that is undone leaves no gap.
async fn next_receipt_no(db: &SchoolDb, year: &academic_years::Model) -> Res<String> {
    use number_sequences::Column as N;
    let name = format!("receipt:{}", year.name);
    let row = number_sequences::ActiveModel {
        name: Set(name.clone()),
        next_value: Set(1),
        ..Default::default()
    };
    db.insert_or_keep(row, N::NextValue).await?;
    let q = number_sequences::Entity::find()
        .filter(N::Name.eq(name.clone()))
        .lock_exclusive();
    let counter = db.one(q).await?.ok_or(NOT_FOUND)?;
    let q = number_sequences::Entity::update_many()
        .col_expr(N::NextValue, Expr::col(N::NextValue).add(1))
        .filter(N::Name.eq(name));
    db.update(q).await?;
    Ok(fee_rules::receipt_no(&year.name, counter.next_value))
}

/// The two languages of a child's name for a title with so much room besides.
fn child_names(s: &students::Model, fixed: usize) -> (String, String) {
    let hi = s.name_hi.clone().unwrap_or(s.name.clone());
    cut_both(&s.name, &hi, TITLE_MAX - fixed)
}

/// The active parents' logins of a student, held for the message.
async fn parents_to_tell(db: &SchoolDb, student: u64, me: u64) -> Res<Vec<u64>> {
    let parents = parents_of_each(db, &[student]).await?;
    let parents: Vec<u64> = parents
        .get(&student)
        .into_iter()
        .flatten()
        .copied()
        .collect();
    let held = share_users(db, parents.iter().copied().chain([me])).await?;
    let active: HashSet<u64> = held.iter().filter(|u| u.is_active).map(|u| u.id).collect();
    Ok(parents.into_iter().filter(|p| active.contains(p)).collect())
}

/// Take a payment at the fee desk
///
/// It covers the oldest open due first, each with its late fee on the day it was paid, and gets the
/// next receipt number. The parents get a message with the receipt number, never the amount. Sent again
/// with the same `idempotency_key`, it records nothing and answers the same receipt.
///
/// 422 `amount_wrong`, `more_than_due`, `nothing_to_pay`, `mode_wrong`, `reference_needed`,
/// `key_wrong`, `day_ahead`, `day_too_old`, `too_long`; 409 `key_used` for a key of another payment.
#[utoipa::path(post, path = "/fee-payments", tag = "fees", request_body = TakePayment,
    responses((status = 200, body = Receipt), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn take_payment(a: Auth, Json(b): Json<TakePayment>) -> Res<Json<Receipt>> {
    use student_fees::Column as Sf;
    let db = &a.db;
    let money = amount(b.amount)?;
    let key = key_of(&b.idempotency_key)?;
    if b.mode == PaymentMode::Online {
        return Err(bad("mode_wrong"));
    }
    let reference = text_of(b.reference, REFERENCE_MAX)?;
    if b.mode != PaymentMode::Cash && reference.is_none() {
        return Err(bad("reference_needed"));
    }
    let note = text_of(b.note, NOTE_MAX)?;
    let today = today_in_india();
    let paid_on = b.paid_on.unwrap_or(today);
    if paid_on > today {
        return Err(bad("day_ahead"));
    }
    if paid_on < today - TimeDelta::days(DAYS_BACK) {
        return Err(bad("day_too_old"));
    }
    let year = shared_year(db).await?;
    let student = db
        .one(students::Entity::find_by_id(b.student_id))
        .await?
        .ok_or(NOT_FOUND)?;
    // The dues of the student, held: a double tap waits here, and then finds the first
    let q = student_fees::Entity::find()
        .filter(Sf::StudentId.eq(student.id))
        .order_by_asc(Sf::Id)
        .lock_exclusive();
    db.all(held_in_order(q)).await?;
    let q = payments::Entity::find().filter(payments::Column::IdempotencyKey.eq(key.clone()));
    if let Some(p) = db.one(q).await? {
        let same =
            p.student_id == student.id && p.amount == money && p.kind == PaymentKind::Payment;
        return match same {
            true => Ok(Json(receipt_of_payment(db, p.id, true).await?)),
            false => Err(err(StatusCode::CONFLICT, "key_used")),
        };
    }
    let q = student_fees::Entity::find()
        .filter(Sf::StudentId.eq(student.id))
        .filter(crate::fees::open());
    let dues = dues_of(db, q).await?;
    let owed: Vec<Owed> = dues
        .iter()
        .map(|d| Owed {
            id: d.row.id,
            owed: d.owed(paid_on),
        })
        .collect();
    if owed.iter().all(|o| o.owed <= Decimal::ZERO) {
        return Err(bad("nothing_to_pay"));
    }
    let parts = fee_rules::spread(&owed, money).ok_or(bad("more_than_due"))?;
    let made = db
        .insert(payments::ActiveModel {
            student_id: Set(student.id),
            kind: Set(PaymentKind::Payment),
            original_payment_id: Set(None),
            amount: Set(money),
            mode: Set(b.mode),
            paid_on: Set(paid_on),
            reference: Set(reference),
            note: Set(note),
            received_by: Set(Some(a.user.id)),
            idempotency_key: Set(key),
            ..Default::default()
        })
        .await;
    // The same key for another student at the same moment: it was not waiting on these dues
    let id = match made {
        Err(e) if matches!(e.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => {
            return Err(err(StatusCode::CONFLICT, "key_used"));
        }
        other => other?,
    };
    let by_id: HashMap<u64, &Due> = dues.iter().map(|d| (d.row.id, d)).collect();
    let mut rows = vec![];
    for (due, take) in &parts {
        let d = by_id.get(due).ok_or(NOT_FOUND)?;
        // The late fee is written with the payment that covers its due
        let fine = d.late_fee(paid_on);
        let q = student_fees::Entity::update_many()
            .col_expr(Sf::Paid, Expr::col(Sf::Paid).add(*take))
            .col_expr(Sf::Fine, Expr::value(fine))
            .filter(Sf::Id.eq(*due));
        db.update(q).await?;
        rows.push(payment_allocations::ActiveModel {
            payment_id: Set(id),
            student_fee_id: Set(*due),
            amount: Set(*take),
            ..Default::default()
        });
    }
    db.insert_many(rows).await?;
    // The year of the day it was paid, also when that year has just ended
    let of_day = crate::people::year_on(db, paid_on).await?.unwrap_or(year);
    let receipt_no = next_receipt_no(db, &of_day).await?;
    db.insert(receipts::ActiveModel {
        payment_id: Set(id),
        receipt_no: Set(receipt_no.clone()),
        ..Default::default()
    })
    .await?;
    let to = parents_to_tell(db, student.id, a.user.id).await?;
    if !to.is_empty() {
        let fixed = "Fees received:  / फ़ीस मिली: ".chars().count();
        let (name, name_hi) = child_names(&student, fixed);
        tell(
            db,
            vec![About {
                kind: "fee_receipt",
                title: format!("Fees received: {name} / फ़ीस मिली: {name_hi}"),
                body: format!(
                    "{name_hi} की फ़ीस मिल गई। रसीद {receipt_no} ऐप में देखें।\n\n\
                     The fees of {name} were received. Receipt {receipt_no} is in the app."
                ),
                student: Some(student.id),
                by: Some(a.user.id),
                to,
            }],
        )
        .await?;
    }
    let after = json!({ "student": student.id, "receipt_no": receipt_no, "mode": b.mode, "dues": parts.len() });
    db.audit(
        &a.actor,
        "fee_payment_taken",
        "payment",
        Some(id),
        None,
        Some(after),
    )
    .await?;
    let receipt = receipt_of_payment(db, id, true).await?;
    a.db.commit().await?;
    Ok(Json(receipt))
}

// ── Reversing one ───────────────────────────────────────────────────────────

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Reverse {
    /// Why, up to 300 letters. It stays with the receipt for the office, and goes into no message
    reason: String,
}

/// Reverse a payment entered by mistake
///
/// Adds the same amount below zero, takes it off the dues it covered, and cancels the receipt. The
/// payment and its receipt stay, and a payment is reversed at most once. The parents get a message that
/// the receipt was cancelled, without the reason.
///
/// 422 `already_reversed`, `reason_needed`, `reason_too_long`.
#[utoipa::path(post, path = "/fee-payments/{id}/reverse", tag = "fees", params(("id" = u64, Path)), request_body = Reverse,
    responses((status = 204), (status = 404, body = ApiError), (status = 422, body = ApiError)))]
pub async fn reverse_payment(
    a: Auth,
    Path(id): Path<u64>,
    Json(b): Json<Reverse>,
) -> Res<StatusCode> {
    use student_fees::Column as Sf;
    let db = &a.db;
    let reason = reason_of(&b.reason)?;
    shared_year(db).await?;
    let p = db
        .one(payments::Entity::find_by_id(id))
        .await?
        .filter(|p| p.kind == PaymentKind::Payment)
        .ok_or(NOT_FOUND)?;
    let q = student_fees::Entity::find()
        .filter(Sf::StudentId.eq(p.student_id))
        .order_by_asc(Sf::Id)
        .lock_exclusive();
    let held: HashMap<u64, student_fees::Model> = db
        .all(held_in_order(q))
        .await?
        .into_iter()
        .map(|r| (r.id, r))
        .collect();
    let q = payments::Entity::find()
        .filter(payments::Column::OriginalPaymentId.eq(id))
        .filter(payments::Column::Kind.eq(PaymentKind::Reversal));
    if db.one(q).await?.is_some() {
        return Err(bad("already_reversed"));
    }
    let q =
        payment_allocations::Entity::find().filter(payment_allocations::Column::PaymentId.eq(id));
    let parts = db.all(q).await?;
    let back = db
        .insert(payments::ActiveModel {
            student_id: Set(p.student_id),
            kind: Set(PaymentKind::Reversal),
            original_payment_id: Set(Some(id)),
            amount: Set(-p.amount),
            mode: Set(p.mode),
            paid_on: Set(today_in_india()),
            reference: Set(None),
            note: Set(None),
            received_by: Set(Some(a.user.id)),
            // A key that nobody can send: `key_of` takes no colon
            idempotency_key: Set(format!("reversal:{id}")),
            ..Default::default()
        })
        .await?;
    let mut rows = vec![];
    for x in &parts {
        let due = held.get(&x.student_fee_id).ok_or(NOT_FOUND)?;
        let paid = due.paid - x.amount;
        // Nothing paid on it any more: no late fee is written down either
        let fine = if paid.is_zero() {
            Decimal::ZERO
        } else {
            due.fine
        };
        let q = student_fees::Entity::update_many()
            .col_expr(Sf::Paid, Expr::value(paid))
            .col_expr(Sf::Fine, Expr::value(fine))
            .filter(Sf::Id.eq(due.id));
        db.update(q).await?;
        rows.push(payment_allocations::ActiveModel {
            payment_id: Set(back),
            student_fee_id: Set(x.student_fee_id),
            amount: Set(-x.amount),
            ..Default::default()
        });
    }
    db.insert_many(rows).await?;
    let q = receipts::Entity::find().filter(receipts::Column::PaymentId.eq(id));
    let receipt = db.one(q).await?.ok_or(NOT_FOUND)?;
    let q = receipts::Entity::update_many()
        .col_expr(receipts::Column::CancelledAt, Expr::value(Some(Utc::now())))
        .col_expr(receipts::Column::CancelledBy, Expr::value(Some(a.user.id)))
        .col_expr(receipts::Column::CancelReason, Expr::value(Some(reason)))
        .filter(receipts::Column::Id.eq(receipt.id));
    db.update(q).await?;
    let student = db
        .one(students::Entity::find_by_id(p.student_id))
        .await?
        .ok_or(NOT_FOUND)?;
    let to = parents_to_tell(db, student.id, a.user.id).await?;
    if !to.is_empty() {
        let fixed = "Receipt cancelled:  / रसीद रद्द: ".chars().count();
        let (name, name_hi) = child_names(&student, fixed);
        let no = &receipt.receipt_no;
        tell(
            db,
            vec![About {
                kind: "fee_receipt_cancelled",
                title: format!("Receipt cancelled: {name} / रसीद रद्द: {name_hi}"),
                body: format!(
                    "{name_hi} की रसीद {no} रद्द की गई। फ़ीस ऐप में देखें।\n\n\
                     Receipt {no} of {name} was cancelled. The fees are in the app."
                ),
                student: Some(student.id),
                by: Some(a.user.id),
                to,
            }],
        )
        .await?;
    }
    let after = json!({ "receipt_no": receipt.receipt_no, "reversal": back });
    db.audit(
        &a.actor,
        "fee_payment_reversed",
        "payment",
        Some(id),
        None,
        Some(after),
    )
    .await?;
    a.db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Payments of a day ───────────────────────────────────────────────────────

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct DayQuery {
    /// Empty: today
    day: Option<NaiveDate>,
    page: Option<u64>,
    size: Option<u64>,
}

#[derive(Serialize, ToSchema)]
pub struct DayPayment {
    pub id: u64,
    pub kind: PaymentKind,
    pub student_id: u64,
    pub admission_no: String,
    pub name: String,
    pub section_name: Option<String>,
    #[schema(value_type = f64)]
    pub amount: Decimal,
    pub mode: PaymentMode,
    pub reference: Option<String>,
    pub receipt_id: Option<u64>,
    pub receipt_no: Option<String>,
    pub cancelled: bool,
    pub received_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct DayPayments {
    pub day: NaiveDate,
    /// The newest first
    pub rows: Vec<DayPayment>,
    pub total: u64,
    /// Of the whole day, reversals taken off
    #[schema(value_type = f64)]
    pub taken: Decimal,
    /// By how it came, of the whole day
    pub by_mode: BTreeMap<String, f64>,
}

/// What was received on a day, with the receipts
#[utoipa::path(get, path = "/fee-payments", tag = "fees", params(DayQuery),
    responses((status = 200, body = DayPayments)))]
pub async fn day_payments(a: Auth, Query(q): Query<DayQuery>) -> Res<Json<DayPayments>> {
    use payments::Column as P;
    let db = &a.db;
    let day = q.day.unwrap_or(today_in_india());
    let all = payments::Entity::find()
        .filter(P::PaidOn.eq(day))
        .order_by_desc(P::Id);
    let whole = db.all(all.clone()).await?;
    let taken = whole.iter().map(|p| p.amount).sum();
    let mut by_mode: BTreeMap<String, Decimal> = BTreeMap::new();
    for p in &whole {
        let mode = serde_json::to_value(p.mode)
            .ok()
            .and_then(|v| v.as_str().map(String::from));
        *by_mode.entry(mode.unwrap_or_default()).or_default() += p.amount;
    }
    let size = q.size.unwrap_or(PAGE_MAX).clamp(1, PAGE_MAX) as usize;
    let page = q.page.unwrap_or(1).clamp(1, 1_000_000) as usize;
    let shown: Vec<_> = whole.iter().skip((page - 1) * size).take(size).collect();
    let q = receipts::Entity::find().filter(
        receipts::Column::PaymentId
            .is_in(shown.iter().map(|p| p.original_payment_id.unwrap_or(p.id))),
    );
    let receipts: HashMap<u64, receipts::Model> = db
        .all(q)
        .await?
        .into_iter()
        .map(|r| (r.payment_id, r))
        .collect();
    let q = students::Entity::find()
        .filter(students::Column::Id.is_in(shown.iter().map(|p| p.student_id)));
    let students: HashMap<u64, students::Model> =
        db.all(q).await?.into_iter().map(|s| (s.id, s)).collect();
    let q = users::Entity::find()
        .filter(users::Column::Id.is_in(shown.iter().filter_map(|p| p.received_by)));
    let users: HashMap<u64, String> = db
        .all(q)
        .await?
        .into_iter()
        .map(|u| (u.id, u.name))
        .collect();
    let ids: Vec<u64> = students.keys().copied().collect();
    let sections = crate::fees::sections_of(db, &ids).await?;
    let mut rows = vec![];
    for p in shown {
        let Some(s) = students.get(&p.student_id) else {
            continue;
        };
        let r = receipts.get(&p.original_payment_id.unwrap_or(p.id));
        rows.push(DayPayment {
            id: p.id,
            kind: p.kind,
            student_id: s.id,
            admission_no: s.admission_no.clone(),
            name: s.name.clone(),
            section_name: sections.get(&s.id).cloned(),
            amount: p.amount,
            mode: p.mode,
            reference: p.reference.clone(),
            receipt_id: r.map(|r| r.id),
            receipt_no: r.map(|r| r.receipt_no.clone()),
            cancelled: r.is_some_and(|r| r.cancelled_at.is_some()),
            received_by: p.received_by.and_then(|u| users.get(&u).cloned()),
            created_at: p.created_at,
        });
    }
    use rust_decimal::prelude::ToPrimitive;
    Ok(Json(DayPayments {
        day,
        rows,
        total: whole.len() as u64,
        taken,
        by_mode: by_mode
            .into_iter()
            .map(|(m, x)| (m, x.to_f64().unwrap_or(0.0)))
            .collect(),
    }))
}

// ── Reminders ───────────────────────────────────────────────────────────────

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Remind {
    /// These students. Empty with `late`: everybody past a last day
    #[serde(default)]
    student_ids: Vec<u64>,
    /// Everybody with a due past its last day
    #[serde(default)]
    late: bool,
}

#[derive(Serialize, ToSchema)]
pub struct Reminded {
    /// Parents who got a message
    pub parents: usize,
    pub students: usize,
    /// Their parents were reminded today already
    pub already: usize,
    /// Nothing due now or within 7 days, or no parent with a login
    pub left_out: usize,
}

/// Remind parents of the fees
///
/// A message in the app to the parents of each child with something due now or within 7 days: it names
/// the child and the last day, never an amount. A parent gets at most one a day; one with two children
/// gets one message for both.
///
/// 422 `nobody_to_send`, `too_many_rows`.
#[utoipa::path(post, path = "/fee-reminders", tag = "fees", request_body = Remind,
    responses((status = 200, body = Reminded), (status = 422, body = ApiError)))]
pub async fn remind(a: Auth, Json(b): Json<Remind>) -> Res<Json<Reminded>> {
    let db = &a.db;
    if b.student_ids.len() > REMIND_MAX {
        return Err(bad("too_many_rows"));
    }
    if b.student_ids.is_empty() && !b.late {
        return Err(bad("nobody_to_send"));
    }
    let today = today_in_india();
    shared_year(db).await?;
    let wanted = (!b.student_ids.is_empty()).then(|| b.student_ids.clone());
    let soon = today + TimeDelta::days(REMIND_AHEAD);
    let of = due_now(db, soon, wanted.clone()).await?;
    let mut due: BTreeMap<u64, NaiveDate> = BTreeMap::new();
    for (student, dues) in &of {
        let t = to_pay(dues, today);
        let late = t.late;
        if b.late && wanted.is_none() && !late {
            continue;
        }
        // The earliest last day of what is open, now or within 7 days
        let open = dues.iter().filter(|d| d.owed(today) > Decimal::ZERO);
        if let Some(day) = open.map(|d| d.last_day()).min() {
            due.insert(*student, day);
        }
    }
    let asked = wanted.as_ref().map_or(due.len(), |w| w.len());
    let ids: Vec<u64> = due.keys().copied().collect();
    let parents = parents_of_each(db, &ids).await?;
    // Held, so that two who remind at once do not both send
    let logins: BTreeSet<u64> = parents.values().flatten().copied().collect();
    let held = lock_users(db, logins.into_iter().collect()).await?;
    let active: HashSet<u64> = held.iter().filter(|u| u.is_active).map(|u| u.id).collect();
    // Who was reminded today: their children's parents
    let q = fee_reminders::Entity::find().filter(fee_reminders::Column::SentOn.eq(today));
    let before: Vec<u64> = db.all(q).await?.into_iter().map(|r| r.student_id).collect();
    let before_parents = parents_of_each(db, &before).await?;
    let told_today: HashSet<u64> = before_parents.values().flatten().copied().collect();
    let reminded = reminded_on(db, today, &ids).await?;
    let mut to_login: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let mut already = 0;
    let mut students = vec![];
    for student in &ids {
        if reminded.contains(student) {
            already += 1;
            continue;
        }
        let theirs: Vec<u64> = parents
            .get(student)
            .into_iter()
            .flatten()
            .filter(|p| active.contains(p))
            .copied()
            .collect();
        if theirs.is_empty() {
            continue;
        }
        let new: Vec<u64> = theirs
            .iter()
            .filter(|p| !told_today.contains(p))
            .copied()
            .collect();
        if new.is_empty() {
            already += 1;
            continue;
        }
        students.push(*student);
        for p in new {
            to_login.entry(p).or_default().push(*student);
        }
    }
    let q = students::Entity::find().filter(students::Column::Id.is_in(students.clone()));
    let named: HashMap<u64, students::Model> =
        db.all(q).await?.into_iter().map(|s| (s.id, s)).collect();
    // One message for the same children: brothers and sisters together
    let mut by_children: BTreeMap<Vec<u64>, Vec<u64>> = BTreeMap::new();
    for (login, children) in to_login {
        by_children.entry(children).or_default().push(login);
    }
    let mut messages = vec![];
    let parents_told: usize = by_children.values().map(|l| l.len()).sum();
    for (children, to) in by_children {
        let kids: Vec<&students::Model> = children.iter().filter_map(|c| named.get(c)).collect();
        let Some(first) = kids.first() else {
            continue;
        };
        let day = children
            .iter()
            .filter_map(|c| due.get(c))
            .min()
            .copied()
            .unwrap_or(today);
        let date = day.format("%d/%m/%Y");
        let en: Vec<&str> = kids.iter().map(|k| k.name.as_str()).collect();
        let hi: Vec<&str> = kids
            .iter()
            .map(|k| k.name_hi.as_deref().unwrap_or(k.name.as_str()))
            .collect();
        let (en, hi) = (en.join(", "), hi.join(", "));
        let fixed = "Fees:  / फ़ीस: ".chars().count();
        let (name, name_hi) = cut_both(&en, &hi, TITLE_MAX - fixed);
        let body = match day < today {
            true => format!(
                "{hi} की फ़ीस की अंतिम तिथि {date} निकल गई। कृपया ऐप में फ़ीस देखें।\n\n\
                 The last day for the fees of {en} was {date}. Please see Fees in the app."
            ),
            false => format!(
                "{hi} की फ़ीस की अंतिम तिथि {date} है। कृपया ऐप में फ़ीस देखें।\n\n\
                 The fees of {en} are due by {date}. Please see Fees in the app."
            ),
        };
        messages.push(About {
            kind: "fee_reminder",
            title: format!("Fees: {name} / फ़ीस: {name_hi}"),
            body,
            student: (kids.len() == 1).then_some(first.id),
            by: Some(a.user.id),
            to,
        });
    }
    let rows: Vec<_> = students
        .iter()
        .map(|s| fee_reminders::ActiveModel {
            student_id: Set(*s),
            sent_on: Set(today),
            sent_by: Set(a.user.id),
            ..Default::default()
        })
        .collect();
    db.insert_many(rows).await?;
    tell(db, messages).await?;
    let after = json!({ "students": students.len(), "parents": parents_told });
    db.audit(
        &a.actor,
        "fee_reminders_sent",
        "fee_reminder",
        None,
        None,
        Some(after),
    )
    .await?;
    a.db.commit().await?;
    Ok(Json(Reminded {
        parents: parents_told,
        students: students.len(),
        already,
        left_out: asked.saturating_sub(students.len() + already),
    }))
}
