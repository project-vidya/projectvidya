//! Fee receipts and certificates as PDFs (wave 3, stream S9), see `docs/FEES.md` and
//! `docs/CERTIFICATES.md`. Made by `pdf.rs` fresh each time from what is stored, never kept. The office
//! downloads them on the panel; a family opens them on the phone through a one-time link of
//! `files.rs`, which works once within five minutes.
//!
//! Families: a receipt of an own child, never with a student's login; a certificate of an own child
//! once it is issued. The link asks again when it is opened, as `my_receipt` and `mine` would.

use crate::{
    App,
    auth::{Auth, my_children},
    certificates::{CertificatePage, page_of},
    crypto::{random_token, sha256},
    db::SchoolDb,
    error::*,
    fee_desk::receipt_of,
    files::{LINK_LIFE, PdfLink, PdfQuery, pdf_answer},
    models::*,
    pdf::{self, Lang, Letterhead},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    response::Response,
};
use chrono::{Duration as Span, Utc};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, Set};

/// What a one-time link opens
pub(crate) enum LinkTo {
    ReportCard(u64),
    Receipt(u64),
    Certificate(u64),
}

/// A new one-time link for this login, committed. Old links of the school go at the same time.
pub(crate) async fn new_link(a: Auth, to: LinkTo, lang: Lang) -> Res<Json<PdfLink>> {
    let db = &a.db;
    let token = random_token();
    let now = Utc::now();
    let old = pdf_links::Entity::delete_many().filter(pdf_links::Column::ExpiresAt.lt(now));
    db.delete(old).await?;
    let (card, receipt, certificate) = match to {
        LinkTo::ReportCard(id) => (Some(id), None, None),
        LinkTo::Receipt(id) => (None, Some(id), None),
        LinkTo::Certificate(id) => (None, None, Some(id)),
    };
    db.insert(pdf_links::ActiveModel {
        token_hash: Set(sha256(&token)),
        user_id: Set(a.user.id),
        report_card_id: Set(card),
        receipt_id: Set(receipt),
        certificate_id: Set(certificate),
        lang: Set(lang.code().into()),
        expires_at: Set(now + Span::minutes(LINK_LIFE)),
        ..Default::default()
    })
    .await?;
    a.db.commit().await?;
    Ok(Json(PdfLink {
        path: format!("/api/v1/pdf/{token}"),
    }))
}

/// Whether this login is still active and still a parent of this student. A student's own login
/// never is.
pub(crate) async fn still_parent(db: &SchoolDb, user: u64, student: u64) -> Res<bool> {
    let login = db.one(users::Entity::find_by_id(user)).await?;
    if !login.is_some_and(|u| u.is_active) {
        return Ok(false);
    }
    let parent = guardians::Entity::find().filter(guardians::Column::UserId.eq(user));
    let parents: Vec<u64> = db.all(parent).await?.into_iter().map(|g| g.id).collect();
    let linked = student_guardians::Entity::find()
        .filter(student_guardians::Column::StudentId.eq(student))
        .filter(student_guardians::Column::GuardianId.is_in(parents));
    Ok(db.count(linked).await? > 0)
}

async fn logo(db: &SchoolDb) -> Res<Option<Vec<u8>>> {
    Ok(db.one(school_logos::Entity::find()).await?.map(|l| l.png))
}

/// The school on top of a receipt: its name and logo.
async fn receipt_head(db: &SchoolDb) -> Res<Letterhead> {
    let school = db.school().await?.ok_or(NOT_FOUND)?;
    Ok(Letterhead {
        name: school.name,
        name_hi: school.name_hi,
        line: String::new(),
        logo: logo(db).await?,
    })
}

/// The school on top of a certificate, as the page of the certificate has it.
async fn certificate_head(db: &SchoolDb, p: &CertificatePage) -> Res<Letterhead> {
    let s = &p.school;
    let line = [
        s.address.as_deref(),
        s.district.as_deref(),
        Some(s.board.as_str()),
    ];
    let line: Vec<&str> = line
        .into_iter()
        .flatten()
        .filter(|x| !x.trim().is_empty())
        .collect();
    Ok(Letterhead {
        name: s.name.clone(),
        name_hi: s.name_hi.clone(),
        line: line.join(", "),
        logo: logo(db).await?,
    })
}

async fn receipt_row(db: &SchoolDb, id: u64) -> Res<receipts::Model> {
    let q = receipts::Entity::find_by_id(id);
    db.one(q).await?.ok_or(NOT_FOUND)
}

async fn student_of_receipt(db: &SchoolDb, r: &receipts::Model) -> Res<u64> {
    let q = payments::Entity::find_by_id(r.payment_id);
    Ok(db.one(q).await?.ok_or(NOT_FOUND)?.student_id)
}

/// An issued certificate with what it prints. 404 for one that was not issued.
async fn issued(db: &SchoolDb, id: u64) -> Res<CertificatePage> {
    let p = page_of(db, id).await?;
    match p.row.state {
        CertificateState::Issued => Ok(p),
        _ => Err(NOT_FOUND),
    }
}

// ── The office ──────────────────────────────────────────────────────────────

/// One receipt as a PDF, also a cancelled one
///
/// For whoever may see it with `GET /fee-receipts/{id}`.
#[utoipa::path(get, path = "/fee-receipts/{id}/pdf", tag = "fees", params(("id" = u64, Path), PdfQuery),
    responses((status = 200, body = Vec<u8>, content_type = "application/pdf"), (status = 404, body = ApiError)))]
pub async fn receipt_pdf(
    State(app): State<App>,
    a: Auth,
    Path(id): Path<u64>,
    Query(q): Query<PdfQuery>,
) -> Res<Response> {
    let db = &a.db;
    let r = receipt_row(db, id).await?;
    let receipt = receipt_of(db, r, false).await?;
    let head = receipt_head(db).await?;
    let lang = q.lang.unwrap_or(Lang::En);
    let work = async move { pdf::receipt(&receipt, lang, head).await };
    let (_, bytes) = a.away(&app, work).await?;
    Ok(pdf_answer(bytes, "fee-receipt.pdf"))
}

/// An issued certificate or TC as a PDF, in English and Hindi
///
/// 404 for one that waits, was refused or taken back.
#[utoipa::path(get, path = "/certificates/{id}/pdf", tag = "certificates", params(("id" = u64, Path)),
    responses((status = 200, body = Vec<u8>, content_type = "application/pdf"), (status = 404, body = ApiError)))]
pub async fn certificate_pdf(
    State(app): State<App>,
    a: Auth,
    Path(id): Path<u64>,
) -> Res<Response> {
    let db = &a.db;
    let page = issued(db, id).await?;
    let head = certificate_head(db, &page).await?;
    let work = async move { pdf::certificate(&page, head).await };
    let (_, bytes) = a.away(&app, work).await?;
    Ok(pdf_answer(bytes, "certificate.pdf"))
}

// ── Families ────────────────────────────────────────────────────────────────

/// A one-time link to the PDF of a receipt of my child
///
/// For the same receipt as `GET /me/fee-receipts/{id}`. 404 for any other.
#[utoipa::path(post, path = "/me/fee-receipts/{id}/pdf-link", tag = "fees", params(("id" = u64, Path), PdfQuery),
    responses((status = 200, body = PdfLink), (status = 404, body = ApiError)))]
pub async fn my_receipt_pdf_link(
    a: Auth,
    Path(id): Path<u64>,
    Query(q): Query<PdfQuery>,
) -> Res<Json<PdfLink>> {
    let r = receipt_row(&a.db, id).await?;
    let student = student_of_receipt(&a.db, &r).await?;
    let q2 = students::Entity::find()
        .filter(my_children(&a).await?)
        .filter(students::Column::Id.eq(student));
    a.db.one(q2).await?.ok_or(NOT_FOUND)?;
    new_link(a, LinkTo::Receipt(id), q.lang.unwrap_or(Lang::En)).await
}

/// A one-time link to the PDF of an issued certificate of my child
///
/// 404 for one that is not issued, and for one of another child.
#[utoipa::path(post, path = "/me/certificates/{id}/pdf-link", tag = "certificates", params(("id" = u64, Path)),
    responses((status = 200, body = PdfLink), (status = 404, body = ApiError)))]
pub async fn my_certificate_pdf_link(a: Auth, Path(id): Path<u64>) -> Res<Json<PdfLink>> {
    let q = certificate_requests::Entity::find_by_id(id);
    let c = a.db.one(q).await?.ok_or(NOT_FOUND)?;
    let q = students::Entity::find()
        .filter(my_children(&a).await?)
        .filter(students::Column::Id.eq(c.student_id));
    a.db.one(q).await?.ok_or(NOT_FOUND)?;
    if c.state != CertificateState::Issued {
        return Err(NOT_FOUND);
    }
    // Printed in both languages: the link keeps English only as its value
    new_link(a, LinkTo::Certificate(id), Lang::En).await
}

/// What a one-time link to a receipt or a certificate opens, asked again as the family would be now.
/// `None`: nothing for this login any more. The link was used up before this is asked.
pub(crate) async fn by_link(
    db: &SchoolDb,
    link: &pdf_links::Model,
    lang: Lang,
) -> Res<Option<Made>> {
    if let Some(id) = link.receipt_id {
        let r = receipt_row(db, id).await?;
        let student = student_of_receipt(db, &r).await?;
        if !still_parent(db, link.user_id, student).await? {
            return Ok(None);
        }
        let receipt = receipt_of(db, r, false).await?;
        let head = receipt_head(db).await?;
        return Ok(Some(Made::Receipt(Box::new(receipt), lang, head)));
    }
    if let Some(id) = link.certificate_id {
        let q = certificate_requests::Entity::find_by_id(id);
        let c = db.one(q).await?;
        if !c.is_some_and(|c| c.state == CertificateState::Issued) {
            return Ok(None);
        }
        let page = page_of(db, id).await?;
        if !still_parent(db, link.user_id, page.row.student.id).await? {
            return Ok(None);
        }
        let head = certificate_head(db, &page).await?;
        return Ok(Some(Made::Certificate(Box::new(page), head)));
    }
    Ok(None)
}

/// What is ready to be made into a PDF once the database is let go.
pub(crate) enum Made {
    Receipt(Box<crate::fee_desk::Receipt>, Lang, Letterhead),
    Certificate(Box<CertificatePage>, Letterhead),
}

impl Made {
    pub(crate) async fn pdf(self) -> Res<Response> {
        match self {
            Made::Receipt(r, lang, head) => Ok(pdf_answer(
                pdf::receipt(&r, lang, head).await?,
                "fee-receipt.pdf",
            )),
            Made::Certificate(p, head) => Ok(pdf_answer(
                pdf::certificate(&p, head).await?,
                "certificate.pdf",
            )),
        }
    }
}
