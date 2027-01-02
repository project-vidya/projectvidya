//! Certificates: a Bonafide, a character certificate or the transfer certificate (TC). A parent asks in
//! the app, or the office makes one itself, such as a TC from the list of students; the office issues
//! it or says no (docs/CERTIFICATES.md). A number is given once, when it is issued, without gaps, one
//! counter in `number_sequences` for each kind and school year, such as TC-2026-27-001.
//!
//! A TC ends the student's place through `byhand::leaves`, the one way a student leaves. While the
//! school keeps its fees in Vidya and the student still owes some, the office sees so and issues it
//! only with a reason, which stays in the office.
//!
//! What is held, in this order: the year (the whole year for a TC), the certificate, its counter, the
//! student, then the logins. Neither the log nor a message has the purpose, a note or a reason.

use crate::{
    attendance::uuid,
    auth::{Auth, my_children, share_users},
    byhand::leaves,
    codes::parents_of_each,
    db::{Page, SchoolDb},
    error::*,
    fees,
    models::*,
    modules::{Module, Modules},
    notify::{About, TITLE_MAX, cut_both, tell},
    people::current_year,
    requests::{DeskStudent, desk_students, names_of, typed},
    setup::{Made, locked_year, shared_year},
    superadmin::today_in_india,
    timetable::{all_sections, version_of},
};
use axum::{
    Json,
    extract::{Path, Query},
    http::StatusCode,
};
use certificate_requests::{Column as Ce, Model as Certificate};
use chrono::{DateTime, NaiveDate, SubsecRound, Utc};
use sea_orm::{sea_query::Expr, *};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use utoipa::{IntoParams, ToSchema};

/// Letters
const PURPOSE_MAX: usize = 200;
const NOTE_MAX: usize = 300;

// ── Numbers ─────────────────────────────────────────────────────────────────

fn prefix(kind: CertificateKind) -> &'static str {
    match kind {
        CertificateKind::Bonafide => "BC",
        CertificateKind::Character => "CC",
        CertificateKind::Tc => "TC",
    }
}

/// Such as TC-2026-27-001. Past 999 the number simply gets longer.
pub(crate) fn number_text(kind: CertificateKind, year: &str, n: u32) -> String {
    format!("{}-{year}-{n:03}", prefix(kind))
}

/// The next number of this kind in this year. Its counter stays held until the end, so that two who
/// issue at once get two numbers one after the other.
async fn next_number(
    db: &SchoolDb,
    kind: CertificateKind,
    year: &academic_years::Model,
) -> Res<String> {
    use number_sequences::Column as N;
    let name = format!("{}:{}", prefix(kind).to_lowercase(), year.name);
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
    Ok(number_text(kind, &year.name, counter.next_value))
}

// ── Fees ────────────────────────────────────────────────────────────────────

/// Whether the school keeps its fees in Vidya and the student still has something to pay now, the late
/// fee included. Dues that come later do not count: the student leaves before them. Without the fee
/// records nothing is known, and so nothing is owed.
async fn fees_open(db: &SchoolDb, student: u64) -> Res<bool> {
    if !Modules::load(db).await?.on(Module::FeeRecords) {
        return Ok(false);
    }
    let today = today_in_india();
    let q = student_fees::Entity::find()
        .filter(student_fees::Column::StudentId.eq(student))
        .filter(student_fees::Column::DueOn.lte(today))
        .filter(fees::open());
    let dues = fees::dues_of(db, q).await?;
    Ok(dues
        .iter()
        .any(|d| d.owed(today) > rust_decimal::Decimal::ZERO))
}

// ── What is said about it ───────────────────────────────────────────────────

const READY: &str = "certificate_ready";
const REFUSED: &str = "certificate_refused";

fn kind_words(kind: CertificateKind) -> (&'static str, &'static str) {
    match kind {
        CertificateKind::Bonafide => ("Bonafide certificate", "बोनाफाइड प्रमाण पत्र"),
        CertificateKind::Character => ("Character certificate", "चरित्र प्रमाण पत्र"),
        CertificateKind::Tc => ("Transfer certificate (TC)", "स्थानांतरण प्रमाण पत्र (टीसी)"),
    }
}

fn title((english, hindi): (&str, &str), student: &students::Model) -> String {
    let name_hi = student.name_hi.as_deref().unwrap_or(&student.name);
    let fixed = format!("{english}:  / {hindi}: ").chars().count();
    let (first, second) = cut_both(&student.name, name_hi, TITLE_MAX - fixed);
    format!("{english}: {first} / {hindi}: {second}")
}

/// To the parent who asked. Never the number, the purpose or the note.
fn said_text(kind: CertificateKind, issued: bool, student: &students::Model) -> (String, String) {
    let (english, hindi) = kind_words(kind);
    let name = &student.name;
    let name_hi = student.name_hi.as_deref().unwrap_or(name);
    match issued {
        true => (
            title(("Certificate ready", "प्रमाण पत्र तैयार"), student),
            format!(
                "{name_hi} का {hindi} तैयार है। कृपया स्कूल के कार्यालय से ले लें।\n\n\
                 The {english} of {name} is ready. Please collect it from the school office."
            ),
        ),
        false => (
            title(("Certificate not issued", "प्रमाण पत्र नहीं बना"), student),
            format!(
                "{name_hi} का {hindi} नहीं बनाया गया। स्कूल का कारण “प्रमाण पत्र” में पढ़ें।\n\n\
                 The {english} of {name} was not issued. Read why under “Certificates”."
            ),
        ),
    }
}

/// For the log: which certificate, of whom, of which kind, with which number and where it stands.
fn logged(c: &Certificate, student: &students::Model) -> Value {
    json!({ "student_id": student.admission_no, "name": student.name, "kind": c.kind,
        "state": c.state, "number": c.number })
}

async fn log(
    a: &Auth,
    action: &str,
    student: &students::Model,
    before: Option<&Certificate>,
    after: &Certificate,
) -> Res<()> {
    let id = Some(after.id);
    let before = before.map(|c| logged(c, student));
    let after = Some(logged(after, student));
    a.db.audit(&a.actor, action, "certificate", id, before, after)
        .await?;
    Ok(())
}

// ── Rules ───────────────────────────────────────────────────────────────────

/// Stands for what was looked at.
fn version(c: &Certificate) -> String {
    version_of(&(c.id, c.state, c.decided_at))
}

fn changed_meanwhile() -> ApiError {
    err(StatusCode::CONFLICT, "certificate_changed")
}

async fn student(db: &SchoolDb, id: u64) -> Res<students::Model> {
    let q = students::Entity::find_by_id(id);
    db.one(q).await?.ok_or(NOT_FOUND)
}

/// Whether an issued TC still stands: the student has not come back since.
async fn has_tc(db: &SchoolDb, student: &students::Model) -> Res<bool> {
    if student.status == "ACTIVE" {
        return Ok(false);
    }
    let q = certificate_requests::Entity::find()
        .filter(Ce::StudentId.eq(student.id))
        .filter(Ce::Kind.eq(CertificateKind::Tc))
        .filter(Ce::State.eq(CertificateState::Issued));
    Ok(db.count(q).await? > 0)
}

/// What can be issued for this student now. A Bonafide says that the student is here; a character
/// certificate and a TC are also for one who has left or passed out, the TC once.
async fn kinds_for(db: &SchoolDb, student: &students::Model) -> Res<Vec<CertificateKind>> {
    let here = student.status == "ACTIVE";
    let tc = !has_tc(db, student).await?;
    let all = [
        (CertificateKind::Bonafide, here),
        (CertificateKind::Character, true),
        (CertificateKind::Tc, tc),
    ];
    Ok(all
        .into_iter()
        .filter(|(_, ok)| *ok)
        .map(|(k, _)| k)
        .collect())
}

/// The rules for a new certificate of this kind: it can be issued, and none of its kind waits.
async fn check_new(db: &SchoolDb, student: &students::Model, kind: CertificateKind) -> Res<()> {
    if !kinds_for(db, student).await?.contains(&kind) {
        return Err(bad(match kind {
            CertificateKind::Tc => "tc_issued",
            _ => "student_gone",
        }));
    }
    let q = certificate_requests::Entity::find()
        .filter(Ce::StudentId.eq(student.id))
        .filter(Ce::Kind.eq(kind))
        .filter(Ce::State.eq(CertificateState::Waiting));
    if db.count(q).await? > 0 {
        return Err(bad("certificate_waiting"));
    }
    Ok(())
}

/// A Bonafide that waits for a student who leaves gets no answer any more: it says the student is here.
pub(crate) async fn close_waiting(db: &SchoolDb, students: &[u64]) -> Res<()> {
    for part in students.chunks(1000) {
        let q = certificate_requests::Entity::update_many()
            .col_expr(Ce::State, Expr::value(CertificateState::Cancelled))
            .col_expr(Ce::DecidedAt, Expr::value(Utc::now().trunc_subsecs(3)))
            .filter(Ce::StudentId.is_in(part.to_vec()))
            .filter(Ce::Kind.eq(CertificateKind::Bonafide))
            .filter(Ce::State.eq(CertificateState::Waiting));
        db.update(q).await?;
    }
    Ok(())
}

/// The same request sent with this ID before, by the same person. Any other use of the ID is refused.
async fn sent_before(
    db: &SchoolDb,
    client_id: &str,
    me: u64,
    b: &NewCertificate,
) -> Res<Option<u64>> {
    let q = certificate_requests::Entity::find().filter(Ce::ClientId.eq(client_id));
    let Some(c) = db.one(q).await? else {
        return Ok(None);
    };
    let same = (c.requested_by, c.student_id, c.kind) == (me, b.student_id, b.kind)
        && c.purpose == b.purpose.trim();
    match same {
        true => Ok(Some(c.id)),
        false => Err(err(StatusCode::CONFLICT, "already_exists")),
    }
}

fn draft(a: &Auth, client_id: String, b: &NewCertificate, purpose: String) -> Certificate {
    Certificate {
        id: 0,
        school_id: a.db.school_id(),
        client_id,
        student_id: b.student_id,
        kind: b.kind,
        purpose,
        state: CertificateState::Waiting,
        requested_by: a.user.id,
        created_at: Utc::now().trunc_subsecs(3),
        academic_year_id: None,
        number: None,
        decided_by: None,
        decided_at: None,
        note: None,
        dues_reason: None,
    }
}

/// The reason for a TC with fees still open: needed then, and kept only then.
fn dues_reason_of(open: bool, typed_reason: Option<String>) -> Res<Option<String>> {
    if !open {
        return Ok(None);
    }
    let reason = typed_reason.unwrap_or_default();
    match typed(&reason, NOTE_MAX, "fees_open") {
        Ok(r) => Ok(Some(r)),
        Err(e) if e.code == "fees_open" => Err(err(StatusCode::CONFLICT, "fees_open")),
        Err(e) => Err(e),
    }
}

/// A TC ends the place of a student, which only who changes students may do.
fn may_issue(a: &Auth, kind: CertificateKind) -> Res<()> {
    use crate::rights::{Permission::ChangeStudents, Reach};
    match kind == CertificateKind::Tc && a.rights.reach(ChangeStudents) != Reach::School {
        true => Err(FORBIDDEN),
        false => Ok(()),
    }
}

/// Issues it: the number, and for a TC the student leaves. Written into the row that `c` stands for,
/// which is new when its `id` is 0. The certificate as it is now.
async fn issue_now(
    a: &Auth,
    year: &academic_years::Model,
    mut c: Certificate,
    dues_reason: Option<String>,
) -> Res<Certificate> {
    let db = &a.db;
    may_issue(a, c.kind)?;
    let pupil = student(db, c.student_id).await?;
    if !kinds_for(db, &pupil).await?.contains(&c.kind) {
        return Err(bad(match c.kind {
            CertificateKind::Tc => "tc_issued",
            _ => "student_gone",
        }));
    }
    let open = c.kind == CertificateKind::Tc && fees_open(db, c.student_id).await?;
    c.dues_reason = dues_reason_of(open, dues_reason)?;
    c.number = Some(next_number(db, c.kind, year).await?);
    c.academic_year_id = Some(year.id);
    c.state = CertificateState::Issued;
    c.decided_by = Some(a.user.id);
    c.decided_at = Some(Utc::now().trunc_subsecs(3));
    let parents = parents_of_each(db, &[c.student_id]).await?;
    let asker_is_parent = parents
        .get(&c.student_id)
        .is_some_and(|p| p.contains(&c.requested_by));
    let to: Vec<u64> = match asker_is_parent && c.requested_by != a.user.id {
        true => vec![c.requested_by],
        false => vec![],
    };
    // The student's row before the logins: whoever moves a child holds them in this order
    let q = students::Entity::find_by_id(c.student_id).lock_exclusive();
    db.one(q).await?.ok_or(NOT_FOUND)?;
    share_users(db, to.iter().copied().chain([a.user.id])).await?;
    match c.id {
        0 => {
            c.id = db
                .insert(certificate_requests::ActiveModel {
                    id: NotSet,
                    ..c.clone().into()
                })
                .await?;
        }
        id => {
            let q = certificate_requests::Entity::update_many()
                .col_expr(Ce::State, Expr::value(c.state))
                .col_expr(Ce::Number, Expr::value(c.number.clone()))
                .col_expr(Ce::AcademicYearId, Expr::value(c.academic_year_id))
                .col_expr(Ce::DecidedBy, Expr::value(c.decided_by))
                .col_expr(Ce::DecidedAt, Expr::value(c.decided_at))
                .col_expr(Ce::DuesReason, Expr::value(c.dues_reason.clone()))
                .filter(Ce::Id.eq(id));
            db.update(q).await?;
        }
    }
    let mut to = to;
    if c.kind == CertificateKind::Tc && pupil.status == "ACTIVE" {
        leaves(a, year, &pupil).await?;
        // A parent whose login was blocked with it cannot open the app to read it
        let q = users::Entity::find()
            .filter(users::Column::Id.is_in(to.clone()))
            .filter(users::Column::IsActive.eq(true));
        let open: Vec<u64> = db.all(q).await?.into_iter().map(|u| u.id).collect();
        to.retain(|id| open.contains(id));
    }
    if !to.is_empty() {
        let (title, body) = said_text(c.kind, true, &pupil);
        let m = About {
            kind: READY,
            title,
            body,
            student: Some(c.student_id),
            by: Some(a.user.id),
            to,
        };
        tell(db, vec![m]).await?;
    }
    Ok(c)
}

// ── Families ────────────────────────────────────────────────────────────────

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewCertificate {
    /// A UUID made for this request. The same one again changes nothing
    client_id: String,
    /// The student, by `id`
    student_id: u64,
    kind: CertificateKind,
    /// What it is for, up to 200 letters. For a TC: why the student leaves
    purpose: String,
    /// Only for the office: a TC while fees are still open needs a reason. 409 `fees_open` without one
    dues_reason: Option<String>,
}

/// Ask for a certificate of my child
///
/// It waits in the office's list. The parent gets a message when it is ready, or when the school says no.
#[utoipa::path(post, operation_id = "ask_certificate", path = "/me/certificates", tag = "certificates",
    responses((status = 200, body = Made), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn ask(a: Auth, Json(b): Json<NewCertificate>) -> Res<Json<Made>> {
    let db = &a.db;
    let client_id = uuid(&b.client_id)?;
    let purpose = typed(&b.purpose, PURPOSE_MAX, "purpose_needed")?;
    let mine = students::Entity::find_by_id(b.student_id).filter(my_children(&a).await?);
    let child = db.one(mine).await?.ok_or(NOT_FOUND)?;
    // Held, so that the same request twice at once is counted once
    let q = students::Entity::find_by_id(child.id).lock_exclusive();
    db.one(q).await?.ok_or(NOT_FOUND)?;
    if let Some(id) = sent_before(db, &client_id, a.user.id, &b).await? {
        return Ok(Json(Made { id }));
    }
    check_new(db, &child, b.kind).await?;
    let mut c = draft(&a, client_id, &b, purpose);
    c.id = db
        .insert(certificate_requests::ActiveModel {
            id: NotSet,
            ..c.clone().into()
        })
        .await?;
    log(&a, "certificate_asked", &child, None, &c).await?;
    a.db.commit().await?;
    Ok(Json(Made { id: c.id }))
}

/// Take back my request while it waits
#[utoipa::path(put, operation_id = "take_back_certificate", path = "/me/certificates/{id}/cancel", tag = "certificates", params(("id" = u64, Path)),
    responses((status = 204), (status = 404, body = ApiError), (status = 409, body = ApiError)))]
pub async fn take_back(a: Auth, Path(id): Path<u64>) -> Res<StatusCode> {
    let db = &a.db;
    let q = certificate_requests::Entity::find_by_id(id).filter(Ce::RequestedBy.eq(a.user.id));
    let seen = db.one(q).await?.ok_or(NOT_FOUND)?;
    let mine = students::Entity::find_by_id(seen.student_id).filter(my_children(&a).await?);
    let child = db.one(mine).await?.ok_or(NOT_FOUND)?;
    let q = certificate_requests::Entity::find_by_id(id).lock_exclusive();
    let before = db.one(q).await?.ok_or(NOT_FOUND)?;
    match before.state {
        CertificateState::Cancelled => return Ok(StatusCode::NO_CONTENT),
        CertificateState::Waiting => {}
        _ => return Err(changed_meanwhile()),
    }
    let mut after = before.clone();
    after.state = CertificateState::Cancelled;
    after.decided_at = Some(Utc::now().trunc_subsecs(3));
    let q = certificate_requests::Entity::update_many()
        .col_expr(Ce::State, Expr::value(after.state))
        .col_expr(Ce::DecidedAt, Expr::value(after.decided_at))
        .filter(Ce::Id.eq(id));
    db.update(q).await?;
    log(&a, "certificate_taken_back", &child, Some(&before), &after).await?;
    a.db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
pub struct FamilyCertificate {
    pub id: u64,
    pub kind: CertificateKind,
    pub purpose: String,
    pub state: CertificateState,
    /// Once it is issued
    pub number: Option<String>,
    /// Why the school said no
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub decided_at: Option<DateTime<Utc>>,
    pub asked_by_me: bool,
    pub may_take_back: bool,
}

#[derive(Serialize, ToSchema)]
pub struct ChildCertificates {
    pub id: u64,
    pub name: String,
    pub name_hi: Option<String>,
    /// What can be asked for now: a child who has left gets no Bonafide, and a TC once
    pub kinds: Vec<CertificateKind>,
    /// The newest first
    pub certificates: Vec<FamilyCertificate>,
}

/// The certificates of my children, asked for by the family or made by the office
#[utoipa::path(get, operation_id = "my_certificates", path = "/me/certificates", tag = "certificates",
    responses((status = 200, body = Vec<ChildCertificates>)))]
pub async fn mine(a: Auth) -> Res<Json<Vec<ChildCertificates>>> {
    let db = &a.db;
    let q = students::Entity::find()
        .filter(my_children(&a).await?)
        .order_by_asc(students::Column::Id);
    let own = db.all(q).await?;
    let q = certificate_requests::Entity::find()
        .filter(Ce::StudentId.is_in(own.iter().map(|s| s.id)))
        .order_by_desc(Ce::Id);
    let all = db.all(q).await?;
    let mut kinds = vec![];
    for s in &own {
        kinds.push(kinds_for(db, s).await?);
    }
    let children = own.into_iter().zip(kinds).map(|(s, kinds)| {
        let of_child = all.iter().filter(|c| c.student_id == s.id);
        ChildCertificates {
            kinds,
            certificates: of_child
                .map(|c| FamilyCertificate {
                    id: c.id,
                    kind: c.kind,
                    purpose: c.purpose.clone(),
                    state: c.state,
                    number: c.number.clone(),
                    note: c.note.clone(),
                    created_at: c.created_at,
                    decided_at: c.decided_at,
                    asked_by_me: c.requested_by == a.user.id,
                    may_take_back: c.requested_by == a.user.id
                        && c.state == CertificateState::Waiting,
                })
                .collect(),
            id: s.id,
            name: s.name,
            name_hi: s.name_hi,
        }
    });
    Ok(Json(children.collect()))
}

// ── The office ──────────────────────────────────────────────────────────────

/// Make a certificate and issue it at once, such as a TC from the list of students
///
/// A TC ends the student's place: the student leaves today, what waits is closed and the logins are
/// blocked. While fees are still open it needs `dues_reason`.
#[utoipa::path(post, operation_id = "make_certificate", path = "/certificates", tag = "certificates",
    responses((status = 200, body = Made), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn make(a: Auth, Json(b): Json<NewCertificate>) -> Res<Json<Made>> {
    let db = &a.db;
    let client_id = uuid(&b.client_id)?;
    let purpose = typed(&b.purpose, PURPOSE_MAX, "purpose_needed")?;
    let year = match b.kind {
        CertificateKind::Tc => locked_year(db).await?,
        _ => shared_year(db).await?,
    };
    let pupil = student(db, b.student_id).await?;
    if let Some(id) = sent_before(db, &client_id, a.user.id, &b).await? {
        return Ok(Json(Made { id }));
    }
    let c = draft(&a, client_id, &b, purpose);
    let c = issue_now(&a, &year, c, b.dues_reason).await?;
    log(&a, "certificate_issued", &pupil, None, &c).await?;
    a.db.commit().await?;
    Ok(Json(Made { id: c.id }))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct IssueCertificate {
    /// `version` of what was looked at. 409 `certificate_changed` when it is not the newest
    version: String,
    /// A TC while fees are still open needs a reason. 409 `fees_open` without one
    dues_reason: Option<String>,
}

/// The certificate of this row, and its student, before anything is held.
async fn found(db: &SchoolDb, id: u64) -> Res<Certificate> {
    let q = certificate_requests::Entity::find_by_id(id);
    db.one(q).await?.ok_or(NOT_FOUND)
}

/// Issue a certificate a family asked for. The parent gets a message
#[utoipa::path(put, operation_id = "issue_certificate", path = "/certificates/{id}/issue", tag = "certificates", params(("id" = u64, Path)),
    responses((status = 204), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn issue(
    a: Auth,
    Path(id): Path<u64>,
    Json(b): Json<IssueCertificate>,
) -> Res<StatusCode> {
    let db = &a.db;
    let seen = found(db, id).await?;
    let year = match seen.kind {
        CertificateKind::Tc => locked_year(db).await?,
        _ => shared_year(db).await?,
    };
    let q = certificate_requests::Entity::find_by_id(id).lock_exclusive();
    let before = db.one(q).await?.ok_or(NOT_FOUND)?;
    if before.state != CertificateState::Waiting || version(&before) != b.version {
        return Err(changed_meanwhile());
    }
    let pupil = student(db, before.student_id).await?;
    let after = issue_now(&a, &year, before.clone(), b.dues_reason).await?;
    log(&a, "certificate_issued", &pupil, Some(&before), &after).await?;
    a.db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RefuseCertificate {
    /// For the parent, up to 300 letters
    note: String,
    /// `version` of what was looked at. 409 `certificate_changed` when it is not the newest
    version: String,
}

/// Say no to a certificate a family asked for, with a note for the parent, who gets a message
#[utoipa::path(put, operation_id = "refuse_certificate", path = "/certificates/{id}/refuse", tag = "certificates", params(("id" = u64, Path)),
    responses((status = 204), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn refuse(
    a: Auth,
    Path(id): Path<u64>,
    Json(b): Json<RefuseCertificate>,
) -> Res<StatusCode> {
    let db = &a.db;
    let note = typed(&b.note, NOTE_MAX, "note_needed")?;
    let q = certificate_requests::Entity::find_by_id(id).lock_exclusive();
    let before = db.one(q).await?.ok_or(NOT_FOUND)?;
    may_issue(&a, before.kind)?;
    if before.state != CertificateState::Waiting || version(&before) != b.version {
        return Err(changed_meanwhile());
    }
    let pupil = student(db, before.student_id).await?;
    let parents = parents_of_each(db, &[before.student_id]).await?;
    let asker_is_parent = parents
        .get(&before.student_id)
        .is_some_and(|p| p.contains(&before.requested_by));
    let to: Vec<u64> = match asker_is_parent && before.requested_by != a.user.id {
        true => vec![before.requested_by],
        false => vec![],
    };
    let q = students::Entity::find_by_id(before.student_id).lock_shared();
    db.one(q).await?.ok_or(NOT_FOUND)?;
    share_users(db, to.iter().copied().chain([a.user.id])).await?;
    let mut after = before.clone();
    after.state = CertificateState::Refused;
    after.decided_by = Some(a.user.id);
    after.decided_at = Some(Utc::now().trunc_subsecs(3));
    after.note = Some(note);
    let q = certificate_requests::Entity::update_many()
        .col_expr(Ce::State, Expr::value(after.state))
        .col_expr(Ce::DecidedBy, Expr::value(after.decided_by))
        .col_expr(Ce::DecidedAt, Expr::value(after.decided_at))
        .col_expr(Ce::Note, Expr::value(after.note.clone()))
        .filter(Ce::Id.eq(id));
    db.update(q).await?;
    if !to.is_empty() {
        let (title, body) = said_text(before.kind, false, &pupil);
        let m = About {
            kind: REFUSED,
            title,
            body,
            student: Some(before.student_id),
            by: Some(a.user.id),
            to,
        };
        tell(db, vec![m]).await?;
    }
    log(&a, "certificate_refused", &pupil, Some(&before), &after).await?;
    a.db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
pub struct CertificateRow {
    pub id: u64,
    pub kind: CertificateKind,
    pub purpose: String,
    pub state: CertificateState,
    pub number: Option<String>,
    pub student: DeskStudent,
    /// Who asked: a parent, or somebody of the office
    pub asked_by: String,
    pub asked_by_family: bool,
    pub created_at: DateTime<Utc>,
    /// Who issued it or said no
    pub decided_by: Option<String>,
    pub decided_at: Option<DateTime<Utc>>,
    /// Why the school said no, as the parent reads it
    pub note: Option<String>,
    /// Why a TC was issued while fees were still open. Stays in the office
    pub dues_reason: Option<String>,
    /// To send back with the answer
    pub version: String,
}

#[derive(Serialize, ToSchema)]
pub struct Certificates {
    pub rows: Vec<CertificateRow>,
    pub total: u64,
    /// How many wait for the office, whatever is filtered
    pub waiting: u64,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct CertificatesQuery {
    /// Empty: all of them
    state: Option<CertificateState>,
    kind: Option<CertificateKind>,
    /// The student, by `id`
    student_id: Option<u64>,
    page: Option<u64>,
    size: Option<u64>,
}

async fn rows(db: &SchoolDb, all: Vec<Certificate>) -> Res<Vec<CertificateRow>> {
    let ids: Vec<u64> = all.iter().map(|c| c.student_id).collect();
    let students = desk_students(db, &ids).await?;
    let mut named: Vec<u64> = all.iter().map(|c| c.requested_by).collect();
    named.extend(all.iter().filter_map(|c| c.decided_by));
    let users = names_of(db, named).await?;
    let parents = parents_of_each(db, &ids).await?;
    let name = |id: u64| users.get(&id).map(|u| u.name.clone()).unwrap_or_default();
    let shown = all.into_iter().filter_map(|c| {
        let s = students.get(&c.student_id)?;
        let family = parents
            .get(&c.student_id)
            .is_some_and(|p| p.contains(&c.requested_by));
        Some(CertificateRow {
            version: version(&c),
            id: c.id,
            kind: c.kind,
            purpose: c.purpose,
            state: c.state,
            number: c.number,
            student: DeskStudent {
                id: s.id,
                admission_no: s.admission_no.clone(),
                name: s.name.clone(),
                name_hi: s.name_hi.clone(),
                status: s.status.clone(),
                class_name: s.class_name.clone(),
                section_name: s.section_name.clone(),
            },
            asked_by: name(c.requested_by),
            asked_by_family: family,
            created_at: c.created_at,
            decided_by: c.decided_by.map(name),
            decided_at: c.decided_at,
            note: c.note,
            dues_reason: c.dues_reason,
        })
    });
    Ok(shown.collect())
}

/// Certificates, asked for and issued, the newest first
#[utoipa::path(get, operation_id = "list_certificates", path = "/certificates", tag = "certificates", params(CertificatesQuery),
    responses((status = 200, body = Certificates)))]
pub async fn list(a: Auth, Query(q): Query<CertificatesQuery>) -> Res<Json<Certificates>> {
    let db = &a.db;
    let mut find = certificate_requests::Entity::find();
    if let Some(state) = q.state {
        find = find.filter(Ce::State.eq(state));
    }
    if let Some(kind) = q.kind {
        find = find.filter(Ce::Kind.eq(kind));
    }
    if let Some(student) = q.student_id {
        find = find.filter(Ce::StudentId.eq(student));
    }
    let find = find.order_by_desc(Ce::Id);
    let page: Page<Certificate> = db
        .page(find, q.page.unwrap_or(1), q.size.unwrap_or(25))
        .await?;
    let waiting =
        certificate_requests::Entity::find().filter(Ce::State.eq(CertificateState::Waiting));
    Ok(Json(Certificates {
        waiting: db.count(waiting).await?,
        total: page.total,
        rows: rows(db, page.rows).await?,
    }))
}

#[derive(Serialize, ToSchema)]
pub struct ParentNamed {
    /// Such as Father or Mother
    pub relation: String,
    pub name: String,
}

#[derive(Serialize, ToSchema)]
pub struct CertificateSchool {
    pub name: String,
    pub name_hi: Option<String>,
    pub address: Option<String>,
    pub district: Option<String>,
    pub board: String,
}

#[derive(Serialize, ToSchema)]
pub struct CertificatePage {
    #[serde(flatten)]
    pub row: CertificateRow,
    pub school: CertificateSchool,
    pub date_of_birth: Option<NaiveDate>,
    /// FEMALE, MALE or OTHER
    pub gender: Option<String>,
    pub admitted_on: Option<NaiveDate>,
    pub left_on: Option<NaiveDate>,
    pub parents: Vec<ParentNamed>,
    /// The class of the student in the last year the student had one, such as 7-A
    pub last_class: Option<String>,
    /// That year, such as 2026-27
    pub last_year: Option<String>,
    /// For a TC: the school keeps its fees in Vidya and the student still has something to pay
    pub fees_open: bool,
}

/// One certificate with what it prints: the student, the parents and the school
#[utoipa::path(get, operation_id = "one_certificate", path = "/certificates/{id}", tag = "certificates", params(("id" = u64, Path)),
    responses((status = 200, body = CertificatePage), (status = 404, body = ApiError)))]
pub async fn one(a: Auth, Path(id): Path<u64>) -> Res<Json<CertificatePage>> {
    Ok(Json(page_of(&a.db, id).await?))
}

/// What a certificate prints, also for its PDF (`documents.rs`).
pub(crate) async fn page_of(db: &SchoolDb, id: u64) -> Res<CertificatePage> {
    use student_enrollments::Column as En;
    let c = found(db, id).await?;
    let pupil = student(db, c.student_id).await?;
    let school = db.school().await?.ok_or(NOT_FOUND)?;
    let q = student_guardians::Entity::find()
        .filter(student_guardians::Column::StudentId.eq(pupil.id))
        .order_by_desc(student_guardians::Column::IsPrimary);
    let links = db.all(q).await?;
    let q = guardians::Entity::find()
        .filter(guardians::Column::Id.is_in(links.iter().map(|l| l.guardian_id)));
    let names: HashMap<u64, String> = db
        .all(q)
        .await?
        .into_iter()
        .map(|g| (g.id, g.name))
        .collect();
    let parents = links.into_iter().filter_map(|l| {
        Some(ParentNamed {
            name: names.get(&l.guardian_id)?.clone(),
            relation: l.relation,
        })
    });
    let q = student_enrollments::Entity::find()
        .filter(En::StudentId.eq(pupil.id))
        .order_by_desc(En::Id);
    let last = db.one(q.limit(1)).await?;
    let (mut last_class, mut last_year) = (None, None);
    if let Some(e) = last {
        let sections = all_sections(db).await?;
        last_class = sections
            .iter()
            .find(|s| s.section_id == e.section_id)
            .map(|s| s.label());
        let q = academic_years::Entity::find_by_id(e.academic_year_id);
        last_year = db.one(q).await?.map(|y| y.name);
    }
    let open = c.kind == CertificateKind::Tc
        && c.state == CertificateState::Waiting
        && fees_open(db, pupil.id).await?;
    let row = rows(db, vec![c]).await?.pop().ok_or(NOT_FOUND)?;
    // Whether the year is there at all: a school without one has nothing to print yet
    current_year(db).await?;
    Ok(CertificatePage {
        row,
        school: CertificateSchool {
            name: school.name,
            name_hi: school.name_hi,
            address: school.address,
            district: school.district,
            board: school.board,
        },
        date_of_birth: pupil.date_of_birth,
        gender: pupil.gender,
        admitted_on: pupil.admitted_on,
        left_on: pupil.left_on,
        parents: parents.collect(),
        last_class,
        last_year,
        fees_open: open,
    })
}
