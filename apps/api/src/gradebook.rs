//! The gradebook of a class (module Exams): one for each class and school year, with its grade
//! scale and its exams. Each exam has the subjects of the class, some in parts, with highest and
//! passing marks and a day on the date sheet. A section is a page, a subject a sheet that its teacher
//! fills in and hands in, and that the class teacher or the office locks. Families never read marks:
//! they see a report card once it is published (`report_cards.rs`).
//!
//! An earlier school year only shows. A mark there, or in a locked sheet, changes only by somebody
//! with `CorrectMarks`, with a reason that the log keeps beside the old and the new mark.

use crate::{
    auth::Auth,
    class_subjects::{self, Taken},
    db::SchoolDb,
    error::*,
    models::*,
    people::current_year,
    rights::{Permission, Reach},
    setup::{Made, locked_year, shared_year},
    timetable::{clock, section_named},
};
use axum::{
    Json,
    extract::{Path, Query},
    http::StatusCode,
};
use chrono::{NaiveDate, NaiveTime};
use exam_subjects::Column as Es;
use marks::Column as Mk;
use rust_decimal::Decimal;
use sea_orm::{sea_query::Expr, *};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use student_enrollments::Column as En;
use students::Column as St;
use utoipa::{IntoParams, ToSchema};

const EXAMS_MAX: u64 = 20;
const PARTS_MAX: usize = 100;
const BANDS_MAX: usize = 20;
/// Marks of one save: a section with its parts
const MARKS_MAX: usize = 2000;
const REASON_MAX: usize = 300;
const MAX_MARKS: u32 = 1000;

// ── Years ───────────────────────────────────────────────────────────────────

/// A year and whether it is over: then it only shows.
pub(crate) struct Year {
    pub(crate) model: academic_years::Model,
    pub(crate) closed: bool,
}

pub(crate) async fn year_of(db: &SchoolDb, id: u64) -> Res<Year> {
    let current = current_year(db).await?;
    let q = academic_years::Entity::find_by_id(id);
    let model = db.one(q).await?.ok_or(NOT_FOUND)?;
    Ok(Year {
        closed: model.starts_on < current.starts_on,
        model,
    })
}

/// For the set-up: held against a new year starting, and refused when the year is over.
async fn open_year(db: &SchoolDb, id: u64) -> Res<Year> {
    locked_year(db).await?;
    let year = year_of(db, id).await?;
    match year.closed {
        true => Err(bad("year_closed")),
        false => Ok(year),
    }
}

// ── Names and checks ────────────────────────────────────────────────────────

fn name(typed: &str, max: usize) -> Res<String> {
    let name = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    match (1..=max).contains(&name.chars().count()) {
        true => Ok(name),
        false => Err(bad("name_wrong")),
    }
}

fn name_hi(typed: Option<String>) -> Res<Option<String>> {
    let typed = typed.filter(|t| !t.trim().is_empty());
    typed.map(|t| name(&t, 80)).transpose()
}

/// Highest or passing marks: above zero up to 1000, at most two places after the point.
fn fits(marks: Decimal, zero_too: bool) -> bool {
    let low = match zero_too {
        true => marks >= Decimal::ZERO,
        false => marks > Decimal::ZERO,
    };
    low && marks <= Decimal::from(MAX_MARKS) && marks.round_dp(2) == marks
}

fn time(typed: &Option<String>) -> Res<Option<NaiveTime>> {
    let parse = |s: &String| NaiveTime::parse_from_str(s.trim(), "%H:%M");
    let parsed = typed.as_ref().map(parse).transpose();
    parsed.map_err(|_| bad("exam_times_wrong"))
}

pub(crate) async fn subject_names(db: &SchoolDb) -> Res<HashMap<u64, subjects::Model>> {
    let all = db.all(subjects::Entity::find()).await?.into_iter();
    Ok(all.map(|s| (s.id, s)).collect())
}

async fn sections_of(db: &SchoolDb, class: u64) -> Res<Vec<u64>> {
    let q = sections::Entity::find().filter(sections::Column::ClassId.eq(class));
    Ok(db.all(q).await?.into_iter().map(|s| s.id).collect())
}

/// The subjects that a class has in a year.
async fn subjects_of_class(db: &SchoolDb, year: u64, class: u64) -> Res<HashSet<u64>> {
    use crate::models::class_subjects::{Column as Cs, Entity as ClassSubjects};
    let q = ClassSubjects::find()
        .filter(Cs::AcademicYearId.eq(year))
        .filter(Cs::ClassId.eq(class));
    Ok(db.all(q).await?.into_iter().map(|c| c.subject_id).collect())
}

/// Sees the marks of the whole school: also of a class that has no section yet.
pub(crate) fn sees_school(a: &Auth) -> bool {
    a.rights.reach(Permission::SeeMarks) == Reach::School
}

/// Whether somebody sees at least one sheet of this class in that year.
async fn sees_class(a: &Auth, year: u64, class: u64) -> Res<bool> {
    if sees_school(a) {
        return Ok(true);
    }
    let seen = a.subjects(Permission::SeeMarks, year).await?;
    Ok(sections_of(&a.db, class)
        .await?
        .iter()
        .any(|s| seen.any(*s)))
}

pub(crate) async fn gradebook(db: &SchoolDb, id: u64) -> Res<gradebooks::Model> {
    let q = gradebooks::Entity::find_by_id(id);
    db.one(q).await?.ok_or(NOT_FOUND)
}

/// An exam and its gradebook. `hold`: until the end of the transaction, so that saves of its sheets
/// and changes of its subjects take turns.
async fn exam(db: &SchoolDb, id: u64, hold: bool) -> Res<(exams::Model, gradebooks::Model)> {
    let q = exams::Entity::find_by_id(id);
    let q = match hold {
        true => q.lock_exclusive(),
        false => q,
    };
    let exam = db.one(q).await?.ok_or(NOT_FOUND)?;
    let book = gradebook(db, exam.gradebook_id).await?;
    Ok((exam, book))
}

/// An exam for the set-up: first the year, as everybody who saves marks, then the exam. Refused when
/// the year is over.
async fn exam_to_change(db: &SchoolDb, id: u64) -> Res<(exams::Model, gradebooks::Model, Year)> {
    locked_year(db).await?;
    let (exam, book) = exam(db, id, true).await?;
    let year = year_of(db, book.academic_year_id).await?;
    match year.closed {
        true => Err(bad("year_closed")),
        false => Ok((exam, book, year)),
    }
}

pub(crate) async fn parts_of(db: &SchoolDb, exam: u64) -> Res<Vec<exam_subjects::Model>> {
    let q = exam_subjects::Entity::find()
        .filter(Es::ExamId.eq(exam))
        .order_by_asc(Es::SubjectId)
        .order_by_asc(Es::Part);
    Ok(db.all(q).await?)
}

async fn has_marks(db: &SchoolDb, parts: &[u64]) -> Res<HashSet<u64>> {
    if parts.is_empty() {
        return Ok(HashSet::new());
    }
    let q = marks::Entity::find().filter(Mk::ExamSubjectId.is_in(parts.to_vec()));
    Ok(db
        .all(q)
        .await?
        .into_iter()
        .map(|m| m.exam_subject_id)
        .collect())
}

/// The grades of a scale, from the highest band.
async fn grades_of(db: &SchoolDb, scale: Option<u64>) -> Res<Vec<String>> {
    let Some(scale) = scale else {
        return Ok(vec![]);
    };
    use grade_bands::Column as Gb;
    let q = grade_bands::Entity::find()
        .filter(Gb::GradeScaleId.eq(scale))
        .order_by_desc(Gb::MinPercent);
    Ok(db.all(q).await?.into_iter().map(|b| b.grade).collect())
}

// ── Grade scales ────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct GradeBand {
    /// The highest band at or below the percentage wins
    #[schema(value_type = f64)]
    pub min_percent: Decimal,
    /// Up to 10 letters, such as A1
    pub grade: String,
    /// Up to 60 letters, such as Outstanding
    pub remark: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct GradeScale {
    pub id: u64,
    pub name: String,
    /// From the highest
    pub bands: Vec<GradeBand>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewGradeScale {
    /// Up to 60 letters
    name: String,
    /// Up to 20, one of them from 0
    bands: Vec<GradeBand>,
}

/// The grade scales of the school
#[utoipa::path(get, path = "/grade-scales", tag = "gradebook",
    responses((status = 200, body = Vec<GradeScale>)))]
pub async fn list_scales(a: Auth) -> Res<Json<Vec<GradeScale>>> {
    use grade_bands::Column as Gb;
    let db = &a.db;
    let q = grade_scales::Entity::find().order_by_asc(grade_scales::Column::Name);
    let scales = db.all(q).await?;
    let q = grade_bands::Entity::find().order_by_desc(Gb::MinPercent);
    let mut bands: HashMap<u64, Vec<GradeBand>> = HashMap::new();
    for b in db.all(q).await? {
        bands.entry(b.grade_scale_id).or_default().push(GradeBand {
            min_percent: b.min_percent,
            grade: b.grade,
            remark: b.remark,
        });
    }
    let all = scales.into_iter().map(|s| GradeScale {
        bands: bands.remove(&s.id).unwrap_or_default(),
        id: s.id,
        name: s.name,
    });
    Ok(Json(all.collect()))
}

fn checked_bands(bands: Vec<GradeBand>) -> Res<Vec<GradeBand>> {
    if bands.is_empty() || bands.len() > BANDS_MAX {
        return Err(bad("grade_bands_wrong"));
    }
    let mut seen = (BTreeSet::new(), BTreeSet::new());
    let mut all = vec![];
    for b in bands {
        let grade = name(&b.grade, 10).map_err(|_| bad("grade_bands_wrong"))?;
        let remark = b.remark.filter(|r| !r.trim().is_empty());
        let remark = remark.map(|r| name(&r, 60)).transpose()?;
        let percent = b.min_percent;
        let fits = percent >= Decimal::ZERO && percent <= Decimal::ONE_HUNDRED;
        if !fits || percent.round_dp(2) != percent {
            return Err(bad("grade_bands_wrong"));
        }
        if !seen.0.insert(percent) || !seen.1.insert(grade.clone()) {
            return Err(bad("grade_bands_wrong"));
        }
        all.push(GradeBand {
            min_percent: percent,
            grade,
            remark,
        });
    }
    // Every percentage gets a grade
    if !seen.0.contains(&Decimal::ZERO) {
        return Err(bad("grade_bands_wrong"));
    }
    all.sort_by_key(|b| std::cmp::Reverse(b.min_percent));
    Ok(all)
}

async fn write_bands(db: &SchoolDb, scale: u64, bands: &[GradeBand]) -> Res<()> {
    let q = grade_bands::Entity::delete_many().filter(grade_bands::Column::GradeScaleId.eq(scale));
    db.delete(q).await?;
    let rows = bands.iter().map(|b| grade_bands::ActiveModel {
        grade_scale_id: Set(scale),
        min_percent: Set(b.min_percent),
        grade: Set(b.grade.clone()),
        remark: Set(b.remark.clone()),
        ..Default::default()
    });
    db.insert_many(rows.collect()).await?;
    Ok(())
}

fn logged_bands(name: &str, bands: &[GradeBand]) -> Value {
    let bands: Vec<_> = bands.iter().map(|b| (b.min_percent, &b.grade)).collect();
    json!({ "name": name, "bands": bands })
}

/// Add a grade scale
///
/// 422 `grade_bands_wrong`: a band twice, a percentage outside 0 to 100, or none from 0.
#[utoipa::path(post, path = "/grade-scales", tag = "gradebook",
    responses((status = 200, body = Made), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn add_scale(a: Auth, Json(b): Json<NewGradeScale>) -> Res<Json<Made>> {
    let db = &a.db;
    let name = name(&b.name, 60)?;
    let bands = checked_bands(b.bands)?;
    let id = db
        .insert(grade_scales::ActiveModel {
            name: Set(name.clone()),
            ..Default::default()
        })
        .await?;
    write_bands(db, id, &bands).await?;
    let after = Some(logged_bands(&name, &bands));
    db.audit(
        &a.actor,
        "grade_scale_added",
        "grade_scale",
        Some(id),
        None,
        after,
    )
    .await?;
    a.db.commit().await?;
    Ok(Json(Made { id }))
}

/// Change a grade scale
///
/// 422 `year_closed`: a gradebook of an earlier year uses it.
#[utoipa::path(put, path = "/grade-scales/{id}", tag = "gradebook", params(("id" = u64, Path)),
    responses((status = 204), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn change_scale(
    a: Auth,
    Path(id): Path<u64>,
    Json(b): Json<NewGradeScale>,
) -> Res<StatusCode> {
    use gradebooks::Column as G;
    let db = &a.db;
    locked_year(db).await?;
    let q = grade_scales::Entity::find_by_id(id).lock_exclusive();
    let old = db.one(q).await?.ok_or(NOT_FOUND)?;
    let name = name(&b.name, 60)?;
    let bands = checked_bands(b.bands)?;
    let q = gradebooks::Entity::find().filter(G::GradeScaleId.eq(id));
    let books = db.all(q).await?;
    for book in &books {
        if year_of(db, book.academic_year_id).await?.closed {
            return Err(bad("year_closed"));
        }
    }
    // A grade that was given stays on the scale
    let ids: Vec<u64> = books.iter().map(|b| b.id).collect();
    let grades: Vec<String> = bands.iter().map(|b| b.grade.clone()).collect();
    grades_stay(db, &ids, &grades).await?;
    let q = grade_scales::Entity::update_many()
        .col_expr(grade_scales::Column::Name, Expr::value(name.clone()))
        .filter(grade_scales::Column::Id.eq(id));
    db.update(q).await?;
    let before: Vec<GradeBand> = {
        use grade_bands::Column as Gb;
        let q = grade_bands::Entity::find()
            .filter(Gb::GradeScaleId.eq(id))
            .order_by_desc(Gb::MinPercent);
        let rows = db.all(q).await?.into_iter();
        let rows = rows.map(|b| GradeBand {
            min_percent: b.min_percent,
            grade: b.grade,
            remark: b.remark,
        });
        rows.collect()
    };
    write_bands(db, id, &bands).await?;
    db.audit(
        &a.actor,
        "grade_scale_changed",
        "grade_scale",
        Some(id),
        Some(logged_bands(&old.name, &before)),
        Some(logged_bands(&name, &bands)),
    )
    .await?;
    a.db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Gradebooks of a year ────────────────────────────────────────────────────

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct YearQuery {
    /// The school year, by `id`. Empty: the current one
    year: Option<u64>,
}

#[derive(Serialize, ToSchema)]
pub struct GradebookYear {
    pub id: u64,
    pub name: String,
    pub current: bool,
    /// Over: it only shows
    pub closed: bool,
}

#[derive(Serialize, ToSchema)]
pub struct ExamName {
    pub id: u64,
    pub name: String,
    pub name_hi: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ClassBook {
    pub class_id: u64,
    /// As the class was called that year, once it has a gradebook
    pub class_name: String,
    /// None: not set up yet
    pub gradebook_id: Option<u64>,
    pub grade_scale_id: Option<u64>,
    pub exams: Vec<ExamName>,
}

#[derive(Serialize, ToSchema)]
pub struct Gradebooks {
    /// The year that is shown
    pub year_id: u64,
    pub closed: bool,
    /// Every school year, the latest first, for the choice on top
    pub years: Vec<GradebookYear>,
    /// The classes whose marks this person sees, in the order of the school
    pub classes: Vec<ClassBook>,
}

/// The gradebooks of a school year, of the classes whose marks this person sees
#[utoipa::path(get, path = "/gradebooks", tag = "gradebook", params(YearQuery),
    responses((status = 200, body = Gradebooks), (status = 404, body = ApiError)))]
pub async fn list_gradebooks(a: Auth, Query(q): Query<YearQuery>) -> Res<Json<Gradebooks>> {
    use academic_years::Column as Y;
    let db = &a.db;
    let current = current_year(db).await?;
    let year = year_of(db, q.year.unwrap_or(current.id)).await?;
    let id = year.model.id;
    let q = academic_years::Entity::find().order_by_desc(Y::StartsOn);
    let years = db.all(q).await?.into_iter().map(|y| GradebookYear {
        current: y.id == current.id,
        closed: y.starts_on < current.starts_on,
        id: y.id,
        name: y.name,
    });
    let q = gradebooks::Entity::find().filter(gradebooks::Column::AcademicYearId.eq(id));
    let books: HashMap<u64, gradebooks::Model> = db
        .all(q)
        .await?
        .into_iter()
        .map(|g| (g.class_id, g))
        .collect();
    let q = exams::Entity::find()
        .filter(exams::Column::AcademicYearId.eq(id))
        .order_by_asc(exams::Column::Position)
        .order_by_asc(exams::Column::Id);
    let mut exams: HashMap<u64, Vec<ExamName>> = HashMap::new();
    for e in db.all(q).await? {
        exams.entry(e.gradebook_id).or_default().push(ExamName {
            id: e.id,
            name: e.name,
            name_hi: e.name_hi,
        });
    }
    let seen = a.subjects(Permission::SeeMarks, id).await?;
    let school_wide = sees_school(&a);
    let all_sections = db.all(sections::Entity::find()).await?;
    let q = classes::Entity::find()
        .order_by_asc(classes::Column::SortOrder)
        .order_by_asc(classes::Column::Id);
    let mut classes = vec![];
    for c in db.all(q).await? {
        let book = books.get(&c.id);
        // A class that is gone shows only where it had a gradebook
        if book.is_none() && (!c.is_active || year.closed) {
            continue;
        }
        let mut own = all_sections.iter().filter(|s| s.class_id == c.id);
        if !school_wide && !own.any(|s| seen.any(s.id)) {
            continue;
        }
        classes.push(ClassBook {
            class_id: c.id,
            class_name: book.map_or(c.name.clone(), |b| b.class_name.clone()),
            gradebook_id: book.map(|b| b.id),
            grade_scale_id: book.and_then(|b| b.grade_scale_id),
            exams: book.and_then(|b| exams.remove(&b.id)).unwrap_or_default(),
        });
    }
    Ok(Json(Gradebooks {
        year_id: id,
        closed: year.closed,
        years: years.collect(),
        classes,
    }))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetGradebook {
    /// The school year, by `id`: the current one or a later one
    year: u64,
    /// Needed once a subject has only a grade
    grade_scale_id: Option<u64>,
}

/// Set up the gradebook of a class for a school year, or change its grade scale
///
/// 422 `year_closed`: the year is over. 422 `no_grade_scale`: a subject has only grades.
#[utoipa::path(put, path = "/classes/{id}/gradebook", tag = "gradebook", params(("id" = u64, Path)),
    responses((status = 200, body = Made), (status = 404, body = ApiError), (status = 422, body = ApiError)))]
pub async fn set_gradebook(
    a: Auth,
    Path(id): Path<u64>,
    Json(b): Json<SetGradebook>,
) -> Res<Json<Made>> {
    use gradebooks::Column as G;
    let db = &a.db;
    let year = open_year(db, b.year).await?;
    let class = db.one(classes::Entity::find_by_id(id)).await?;
    let class = class.ok_or(NOT_FOUND)?;
    if let Some(scale) = b.grade_scale_id {
        let q = grade_scales::Entity::find_by_id(scale);
        db.one(q).await?.ok_or(NOT_FOUND)?;
    }
    let q = gradebooks::Entity::find()
        .filter(G::AcademicYearId.eq(year.model.id))
        .filter(G::ClassId.eq(id))
        .lock_exclusive();
    let book = match db.one(q).await? {
        Some(old) if old.grade_scale_id == b.grade_scale_id => {
            return Ok(Json(Made { id: old.id }));
        }
        Some(old) => {
            if b.grade_scale_id.is_none() && graded_in(db, old.id).await? {
                return Err(bad("no_grade_scale"));
            }
            let grades = grades_of(db, b.grade_scale_id).await?;
            grades_stay(db, &[old.id], &grades).await?;
            let q = gradebooks::Entity::update_many()
                .col_expr(G::GradeScaleId, Expr::value(b.grade_scale_id))
                .filter(G::Id.eq(old.id));
            db.update(q).await?;
            old.id
        }
        None => {
            db.insert(gradebooks::ActiveModel {
                academic_year_id: Set(year.model.id),
                class_id: Set(id),
                class_name: Set(class.name.clone()),
                grade_scale_id: Set(b.grade_scale_id),
                ..Default::default()
            })
            .await?
        }
    };
    let after =
        json!({ "year": year.model.id, "class": class.name, "grade_scale": b.grade_scale_id });
    db.audit(
        &a.actor,
        "gradebook_set",
        "gradebook",
        Some(book),
        None,
        Some(after),
    )
    .await?;
    a.db.commit().await?;
    Ok(Json(Made { id: book }))
}

/// The grades stored in these gradebooks.
async fn grades_stored(db: &SchoolDb, books: &[u64]) -> Res<HashSet<String>> {
    if books.is_empty() {
        return Ok(HashSet::new());
    }
    let q = exams::Entity::find().filter(exams::Column::GradebookId.is_in(books.to_vec()));
    let exams: Vec<u64> = db.all(q).await?.into_iter().map(|e| e.id).collect();
    if exams.is_empty() {
        return Ok(HashSet::new());
    }
    let q = exam_subjects::Entity::find().filter(Es::ExamId.is_in(exams));
    let parts: Vec<u64> = db.all(q).await?.into_iter().map(|p| p.id).collect();
    let all = stored(db, &parts).await?.into_values();
    Ok(all.filter_map(|m| m.grade).collect())
}

/// 409 `in_use` when a grade stored in these gradebooks is not one of these.
async fn grades_stay(db: &SchoolDb, books: &[u64], grades: &[String]) -> Res<()> {
    let mut stored = grades_stored(db, books).await?.into_iter();
    match stored.any(|g| !grades.contains(&g)) {
        true => Err(err(StatusCode::CONFLICT, "in_use")),
        false => Ok(()),
    }
}

/// Whether a subject of an exam of this gradebook has only grades.
async fn graded_in(db: &SchoolDb, book: u64) -> Res<bool> {
    let q = exams::Entity::find().filter(exams::Column::GradebookId.eq(book));
    let ids: Vec<u64> = db.all(q).await?.into_iter().map(|e| e.id).collect();
    if ids.is_empty() {
        return Ok(false);
    }
    let q = exam_subjects::Entity::find()
        .filter(Es::ExamId.is_in(ids))
        .filter(Es::MaxMarks.is_null());
    Ok(db.one(q.limit(1)).await?.is_some())
}

#[derive(Serialize, ToSchema)]
pub struct ExamPart {
    /// Of this subject in this exam
    pub id: u64,
    pub subject_id: u64,
    pub subject: String,
    pub subject_hi: Option<String>,
    /// Empty: the whole subject. Else such as Written or Internal
    pub part: String,
    /// None: only a grade
    #[schema(value_type = Option<f64>)]
    pub max_marks: Option<Decimal>,
    #[schema(value_type = Option<f64>)]
    pub passing_marks: Option<Decimal>,
    /// The date sheet
    pub exam_date: Option<NaiveDate>,
    /// HH:MM
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct Exam {
    pub id: u64,
    pub name: String,
    pub name_hi: Option<String>,
    /// Percent of the year's result
    #[schema(value_type = f64)]
    pub weight: Decimal,
    /// By subject name, then part
    pub subjects: Vec<ExamPart>,
}

#[derive(Serialize, ToSchema)]
pub struct GradebookSection {
    pub id: u64,
    pub name: String,
}

#[derive(Serialize, ToSchema)]
pub struct Gradebook {
    pub id: u64,
    pub year_id: u64,
    pub closed: bool,
    pub class_id: u64,
    pub class_name: String,
    pub grade_scale_id: Option<u64>,
    /// The grades of its scale, from the highest
    pub grades: Vec<String>,
    pub exams: Vec<Exam>,
    /// The pages that this person sees, by name
    pub sections: Vec<GradebookSection>,
}

fn part_of(p: exam_subjects::Model, names: &HashMap<u64, subjects::Model>) -> ExamPart {
    let subject = names.get(&p.subject_id);
    ExamPart {
        id: p.id,
        subject_id: p.subject_id,
        subject: subject.map_or(String::new(), |s| s.name.clone()),
        subject_hi: subject.and_then(|s| s.name_hi.clone()),
        part: p.part,
        max_marks: p.max_marks,
        passing_marks: p.passing_marks,
        exam_date: p.exam_date,
        starts_at: p.starts_at.map(clock),
        ends_at: p.ends_at.map(clock),
    }
}

fn by_name(parts: &mut [ExamPart]) {
    parts.sort_by(|a, b| {
        (&a.subject, a.subject_id, &a.part).cmp(&(&b.subject, b.subject_id, &b.part))
    });
}

/// A gradebook with its exams, subjects and the date sheet
#[utoipa::path(get, path = "/gradebooks/{id}", tag = "gradebook", params(("id" = u64, Path)),
    responses((status = 200, body = Gradebook), (status = 404, body = ApiError)))]
pub async fn get_gradebook(a: Auth, Path(id): Path<u64>) -> Res<Json<Gradebook>> {
    let db = &a.db;
    let book = gradebook(db, id).await?;
    if !sees_class(&a, book.academic_year_id, book.class_id).await? {
        return Err(NOT_FOUND);
    }
    let year = year_of(db, book.academic_year_id).await?;
    let names = subject_names(db).await?;
    let q = exams::Entity::find()
        .filter(exams::Column::GradebookId.eq(id))
        .order_by_asc(exams::Column::Position)
        .order_by_asc(exams::Column::Id);
    let mut exams = vec![];
    for e in db.all(q).await? {
        let parts = parts_of(db, e.id).await?.into_iter();
        let mut subjects: Vec<ExamPart> = parts.map(|p| part_of(p, &names)).collect();
        by_name(&mut subjects);
        exams.push(Exam {
            id: e.id,
            name: e.name,
            name_hi: e.name_hi,
            weight: e.weight,
            subjects,
        });
    }
    let seen = a
        .subjects(Permission::SeeMarks, book.academic_year_id)
        .await?;
    let q = sections::Entity::find()
        .filter(sections::Column::ClassId.eq(book.class_id))
        .order_by_asc(sections::Column::Name);
    let sections = db.all(q).await?.into_iter().filter(|s| seen.any(s.id));
    let sections = sections.map(|s| GradebookSection {
        id: s.id,
        name: s.name,
    });
    Ok(Json(Gradebook {
        sections: sections.collect(),
        grades: grades_of(db, book.grade_scale_id).await?,
        id,
        year_id: book.academic_year_id,
        closed: year.closed,
        class_id: book.class_id,
        class_name: book.class_name,
        grade_scale_id: book.grade_scale_id,
        exams,
    }))
}

// ── Exams of a gradebook ────────────────────────────────────────────────────

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewExam {
    /// Up to 80 letters, such as Half-yearly
    name: String,
    name_hi: Option<String>,
    /// Percent of the year's result, 0 to 100
    #[schema(value_type = f64)]
    weight: Decimal,
}

fn weight(w: Decimal) -> Res<Decimal> {
    match w >= Decimal::ZERO && w <= Decimal::ONE_HUNDRED && w.round_dp(2) == w {
        true => Ok(w),
        false => Err(bad("weight_wrong")),
    }
}

/// Add an exam to a gradebook. It starts without subjects
///
/// 422 `year_closed`: the year is over. 422 `too_many_rows`: 20 exams already.
#[utoipa::path(post, path = "/gradebooks/{id}/exams", tag = "gradebook", params(("id" = u64, Path)),
    responses((status = 200, body = Made), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn add_exam(a: Auth, Path(id): Path<u64>, Json(b): Json<NewExam>) -> Res<Json<Made>> {
    let db = &a.db;
    let book = gradebook(db, id).await?;
    open_year(db, book.academic_year_id).await?;
    let (name, name_hi, weight) = (name(&b.name, 80)?, name_hi(b.name_hi)?, weight(b.weight)?);
    let q = exams::Entity::find().filter(exams::Column::GradebookId.eq(id));
    let count = db.count(q).await?;
    if count >= EXAMS_MAX {
        return Err(bad("too_many_rows"));
    }
    let exam = db
        .insert(exams::ActiveModel {
            academic_year_id: Set(book.academic_year_id),
            gradebook_id: Set(id),
            name: Set(name.clone()),
            name_hi: Set(name_hi),
            weight: Set(weight),
            position: Set(count as u16),
            ..Default::default()
        })
        .await?;
    let after = json!({ "gradebook": id, "name": name, "weight": weight });
    db.audit(
        &a.actor,
        "exam_added",
        "exam",
        Some(exam),
        None,
        Some(after),
    )
    .await?;
    a.db.commit().await?;
    Ok(Json(Made { id: exam }))
}

/// Rename an exam, or change how much it counts
#[utoipa::path(put, path = "/exams/{id}", tag = "gradebook", params(("id" = u64, Path)),
    responses((status = 204), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn change_exam(a: Auth, Path(id): Path<u64>, Json(b): Json<NewExam>) -> Res<StatusCode> {
    use exams::Column as E;
    let db = &a.db;
    let (old, _, _) = exam_to_change(db, id).await?;
    let (name, name_hi, weight) = (name(&b.name, 80)?, name_hi(b.name_hi)?, weight(b.weight)?);
    if (&name, &name_hi, weight) == (&old.name, &old.name_hi, old.weight) {
        return Ok(StatusCode::NO_CONTENT);
    }
    let q = exams::Entity::update_many()
        .col_expr(E::Name, Expr::value(name.clone()))
        .col_expr(E::NameHi, Expr::value(name_hi))
        .col_expr(E::Weight, Expr::value(weight))
        .filter(E::Id.eq(id));
    db.update(q).await?;
    let before = json!({ "name": old.name, "weight": old.weight });
    let after = json!({ "name": name, "weight": weight });
    db.audit(
        &a.actor,
        "exam_changed",
        "exam",
        Some(id),
        Some(before),
        Some(after),
    )
    .await?;
    a.db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Take an exam out of the gradebook
///
/// 409 `in_use`: it has marks.
#[utoipa::path(delete, operation_id = "delete_exam", path = "/exams/{id}", tag = "gradebook", params(("id" = u64, Path)),
    responses((status = 204), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn delete_exam(a: Auth, Path(id): Path<u64>) -> Res<StatusCode> {
    let db = &a.db;
    let (old, book, _) = exam_to_change(db, id).await?;
    let parts: Vec<u64> = parts_of(db, id).await?.iter().map(|p| p.id).collect();
    if !has_marks(db, &parts).await?.is_empty() {
        return Err(err(StatusCode::CONFLICT, "in_use"));
    }
    let q = gradebook_sheets::Entity::delete_many().filter(gradebook_sheets::Column::ExamId.eq(id));
    db.delete(q).await?;
    db.delete(exam_subjects::Entity::delete_many().filter(Es::ExamId.eq(id)))
        .await?;
    db.delete(exams::Entity::delete_many().filter(exams::Column::Id.eq(id)))
        .await?;
    let before = json!({ "gradebook": book.id, "name": old.name });
    db.audit(
        &a.actor,
        "exam_deleted",
        "exam",
        Some(id),
        Some(before),
        None,
    )
    .await?;
    a.db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OnePart {
    subject_id: u64,
    /// Empty or left out: the whole subject. Up to 40 letters, such as Written
    #[serde(default)]
    part: String,
    /// Above 0 up to 1000. Left out with `passing_marks`: only a grade
    #[schema(value_type = Option<f64>)]
    max_marks: Option<Decimal>,
    #[schema(value_type = Option<f64>)]
    passing_marks: Option<Decimal>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetExamSubjects {
    /// Up to 100. Replaces what was there; a subject and part that stay keep their marks and day
    subjects: Vec<OnePart>,
}

/// Say which subjects an exam has, in which parts, and their highest and passing marks
///
/// 409 `in_use`: one that would go, or turn from marks into grades, has marks.
/// 422 `not_in_class`: a subject that the class does not have that year. 422 `marks_too_high`:
/// a mark above the new highest. 422 `no_grade_scale`: only a grade, and the gradebook has no scale.
#[utoipa::path(put, path = "/exams/{id}/subjects", tag = "gradebook", params(("id" = u64, Path)),
    responses((status = 204), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn set_exam_subjects(
    a: Auth,
    Path(id): Path<u64>,
    Json(b): Json<SetExamSubjects>,
) -> Res<StatusCode> {
    let db = &a.db;
    let (_, book, year) = exam_to_change(db, id).await?;
    if b.subjects.len() > PARTS_MAX {
        return Err(bad("too_many_rows"));
    }
    let offered = subjects_of_class(db, year.model.id, book.class_id).await?;
    let mut wanted: BTreeMap<(u64, String), (Option<Decimal>, Option<Decimal>)> = BTreeMap::new();
    let mut named = HashSet::new();
    for s in b.subjects {
        let part = s.part.split_whitespace().collect::<Vec<_>>().join(" ");
        if part.chars().count() > 40 {
            return Err(bad("name_wrong"));
        }
        if !offered.contains(&s.subject_id) {
            return Err(bad("not_in_class"));
        }
        match (s.max_marks, s.passing_marks) {
            (None, None) => {}
            (Some(max), Some(pass)) if fits(max, false) && fits(pass, true) && pass <= max => {}
            _ => return Err(bad("max_marks_wrong")),
        }
        // "Written" and "written" are one part, also for MySQL
        if !named.insert((s.subject_id, part.to_lowercase())) {
            return Err(err(StatusCode::CONFLICT, "already_exists"));
        }
        wanted.insert((s.subject_id, part), (s.max_marks, s.passing_marks));
    }
    // A subject is whole or in parts, never both
    let whole = wanted.keys().filter(|(_, part)| part.is_empty());
    if whole
        .clone()
        .any(|(s, _)| wanted.keys().any(|(t, part)| t == s && !part.is_empty()))
    {
        return Err(bad("parts_wrong"));
    }
    if book.grade_scale_id.is_none() && wanted.values().any(|(max, _)| max.is_none()) {
        return Err(bad("no_grade_scale"));
    }
    let old = parts_of(db, id).await?;
    let ids: Vec<u64> = old.iter().map(|p| p.id).collect();
    let used = has_marks(db, &ids).await?;
    // A sheet that was handed in or locked keeps the parts it was filled in with
    let of = |subject: u64| {
        let was = old.iter().filter(|p| p.subject_id == subject);
        let was: BTreeMap<&str, _> = was
            .map(|p| (p.part.as_str(), (p.max_marks, p.passing_marks)))
            .collect();
        let now = wanted.iter().filter(|((s, _), _)| *s == subject);
        let now: BTreeMap<&str, _> = now.map(|((_, part), m)| (part.as_str(), *m)).collect();
        was != now
    };
    let subjects: BTreeSet<u64> = old
        .iter()
        .map(|p| p.subject_id)
        .chain(wanted.keys().map(|(s, _)| *s))
        .collect();
    let changed: Vec<u64> = subjects.into_iter().filter(|s| of(*s)).collect();
    if !changed.is_empty() {
        use gradebook_sheets::Column as Gs;
        let q = gradebook_sheets::Entity::find()
            .filter(Gs::ExamId.eq(id))
            .filter(Gs::SubjectId.is_in(changed.clone()))
            .filter(Gs::State.ne(SheetState::Open.to_value()));
        if db.one(q.limit(1)).await?.is_some() {
            return Err(bad("sheet_locked"));
        }
    }
    let mut before = vec![];
    for p in &old {
        before.push(json!([p.subject_id, p.part, p.max_marks, p.passing_marks]));
        let key = (p.subject_id, p.part.clone());
        let Some((max, pass)) = wanted.get(&key) else {
            if used.contains(&p.id) {
                return Err(err(StatusCode::CONFLICT, "in_use"));
            }
            db.delete(exam_subjects::Entity::delete_many().filter(Es::Id.eq(p.id)))
                .await?;
            continue;
        };
        if (max, pass) == (&p.max_marks, &p.passing_marks) {
            continue;
        }
        if used.contains(&p.id) {
            if max.is_none() != p.max_marks.is_none() {
                return Err(err(StatusCode::CONFLICT, "in_use"));
            }
            if let Some(max) = max {
                let q = marks::Entity::find()
                    .filter(Mk::ExamSubjectId.eq(p.id))
                    .filter(Mk::Marks.gt(*max));
                if db.one(q.limit(1)).await?.is_some() {
                    return Err(bad("marks_too_high"));
                }
            }
        }
        let q = exam_subjects::Entity::update_many()
            .col_expr(Es::MaxMarks, Expr::value(*max))
            .col_expr(Es::PassingMarks, Expr::value(*pass))
            .filter(Es::Id.eq(p.id));
        db.update(q).await?;
    }
    let there: HashSet<(u64, String)> =
        old.iter().map(|p| (p.subject_id, p.part.clone())).collect();
    let new = wanted.iter().filter(|(key, _)| !there.contains(*key));
    let rows = new.map(
        |((subject, part), (max, pass))| exam_subjects::ActiveModel {
            exam_id: Set(id),
            class_id: Set(book.class_id),
            subject_id: Set(*subject),
            part: Set(part.clone()),
            max_marks: Set(*max),
            passing_marks: Set(*pass),
            ..Default::default()
        },
    );
    db.insert_many(rows.collect()).await?;
    // A subject that is gone takes its sheets along: open ones without marks
    let gone = changed
        .iter()
        .filter(|s| !wanted.keys().any(|(t, _)| t == *s));
    let gone: Vec<u64> = gone.copied().collect();
    if !gone.is_empty() {
        use gradebook_sheets::Column as Gs;
        let q = gradebook_sheets::Entity::delete_many()
            .filter(Gs::ExamId.eq(id))
            .filter(Gs::SubjectId.is_in(gone));
        db.delete(q).await?;
    }
    let after: Vec<Value> = wanted
        .iter()
        .map(|((s, part), (max, pass))| json!([s, part, max, pass]))
        .collect();
    db.audit(
        &a.actor,
        "exam_subjects_set",
        "exam",
        Some(id),
        Some(json!({ "subject_part_max_pass": before })),
        Some(json!({ "subject_part_max_pass": after })),
    )
    .await?;
    a.db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OneDay {
    /// The subject of the exam, by its `id` in `subjects`
    id: u64,
    /// Inside the school year. Empty: no day yet
    exam_date: Option<NaiveDate>,
    /// HH:MM
    starts_at: Option<String>,
    ends_at: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetDateSheet {
    /// Up to 100. Those not named stay as they are
    days: Vec<OneDay>,
}

/// Set the date sheet of an exam: the day and times of each subject
///
/// 422 `day_outside_year`, 422 `exam_times_wrong`: the end is not after the start.
#[utoipa::path(put, path = "/exams/{id}/date-sheet", tag = "gradebook", params(("id" = u64, Path)),
    responses((status = 204), (status = 404, body = ApiError), (status = 422, body = ApiError)))]
pub async fn set_date_sheet(
    a: Auth,
    Path(id): Path<u64>,
    Json(b): Json<SetDateSheet>,
) -> Res<StatusCode> {
    let db = &a.db;
    let year = exam_to_change(db, id).await?.2.model;
    if b.days.len() > PARTS_MAX {
        return Err(bad("too_many_rows"));
    }
    let parts: HashMap<u64, exam_subjects::Model> = parts_of(db, id)
        .await?
        .into_iter()
        .map(|p| (p.id, p))
        .collect();
    let mut after = vec![];
    for d in b.days {
        let old = parts.get(&d.id).ok_or(NOT_FOUND)?;
        let (starts, ends) = (time(&d.starts_at)?, time(&d.ends_at)?);
        if let Some(day) = d.exam_date
            && !(year.starts_on..=year.ends_on).contains(&day)
        {
            return Err(bad("day_outside_year"));
        }
        if let (Some(s), Some(e)) = (starts, ends)
            && e <= s
        {
            return Err(bad("exam_times_wrong"));
        }
        if (d.exam_date, starts, ends) == (old.exam_date, old.starts_at, old.ends_at) {
            continue;
        }
        let q = exam_subjects::Entity::update_many()
            .col_expr(Es::ExamDate, Expr::value(d.exam_date))
            .col_expr(Es::StartsAt, Expr::value(starts))
            .col_expr(Es::EndsAt, Expr::value(ends))
            .filter(Es::Id.eq(d.id));
        db.update(q).await?;
        after.push(json!([d.id, d.exam_date, d.starts_at, d.ends_at]));
    }
    if after.is_empty() {
        return Ok(StatusCode::NO_CONTENT);
    }
    let after = Some(json!({ "part_day_from_to": after }));
    db.audit(&a.actor, "date_sheet_set", "exam", Some(id), None, after)
        .await?;
    a.db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Copying a set-up ────────────────────────────────────────────────────────

#[derive(Serialize, ToSchema)]
pub struct CopySource {
    pub gradebook_id: u64,
    pub year_id: u64,
    /// Such as 2026-27
    pub year: String,
    /// As the class was called that year
    pub class_name: String,
    /// Another class of this year; else the same class in an earlier year
    pub same_year: bool,
    pub exams: Vec<ExamName>,
}

/// Whether the set-up of `from` may be copied into `to`: another class of the same year, or the same
/// class in an earlier year.
fn may_copy(
    from: &gradebooks::Model,
    from_year: &Year,
    to: &gradebooks::Model,
    to_year: &Year,
) -> bool {
    let same_year = from.academic_year_id == to.academic_year_id && from.class_id != to.class_id;
    let earlier =
        from.class_id == to.class_id && from_year.model.starts_on < to_year.model.starts_on;
    from.id != to.id && (same_year || earlier)
}

/// Gradebooks whose set-up can be copied into this one
///
/// Those with at least one exam: of another class of the same year, or of the same class in an
/// earlier year. This year's classes first, then the latest year first.
#[utoipa::path(get, path = "/gradebooks/{id}/copy-sources", tag = "gradebook", params(("id" = u64, Path)),
    responses((status = 200, body = Vec<CopySource>), (status = 404, body = ApiError)))]
pub async fn copy_sources(a: Auth, Path(id): Path<u64>) -> Res<Json<Vec<CopySource>>> {
    use gradebooks::Column as G;
    let db = &a.db;
    let book = gradebook(db, id).await?;
    let year = year_of(db, book.academic_year_id).await?;
    let q = gradebooks::Entity::find().filter(
        Condition::any()
            .add(G::AcademicYearId.eq(book.academic_year_id))
            .add(G::ClassId.eq(book.class_id)),
    );
    let books = db.all(q).await?;
    let years: HashMap<u64, academic_years::Model> = db
        .all(academic_years::Entity::find())
        .await?
        .into_iter()
        .map(|y| (y.id, y))
        .collect();
    let q = exams::Entity::find()
        .filter(exams::Column::GradebookId.is_in(books.iter().map(|b| b.id)))
        .order_by_asc(exams::Column::Position)
        .order_by_asc(exams::Column::Id);
    let mut exams: HashMap<u64, Vec<ExamName>> = HashMap::new();
    for e in db.all(q).await? {
        exams.entry(e.gradebook_id).or_default().push(ExamName {
            id: e.id,
            name: e.name,
            name_hi: e.name_hi,
        });
    }
    let order: HashMap<u64, (i16, u64)> = db
        .all(classes::Entity::find())
        .await?
        .into_iter()
        .map(|c| (c.id, (c.sort_order, c.id)))
        .collect();
    let mut out = vec![];
    for b in books {
        let Some(y) = years.get(&b.academic_year_id) else {
            continue;
        };
        let from_year = Year {
            closed: true,
            model: y.clone(),
        };
        if !may_copy(&b, &from_year, &book, &year) {
            continue;
        }
        let Some(exams) = exams.remove(&b.id) else {
            continue;
        };
        out.push((
            (
                std::cmp::Reverse(y.starts_on),
                order.get(&b.class_id).copied().unwrap_or_default(),
            ),
            CopySource {
                same_year: b.academic_year_id == book.academic_year_id,
                gradebook_id: b.id,
                year_id: y.id,
                year: y.name.clone(),
                class_name: b.class_name,
                exams,
            },
        ));
    }
    out.sort_by_key(|x| x.0);
    Ok(Json(out.into_iter().map(|x| x.1).collect()))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CopyGradebook {
    /// The gradebook to copy from, by `id`: one of `GET /gradebooks/{id}/copy-sources`
    from: u64,
}

#[derive(Serialize, ToSchema)]
pub struct CopiedGradebook {
    pub exams: usize,
    /// Subjects and parts copied, over all exams
    pub parts: usize,
    /// Subjects of the other gradebook that this class does not have this year, by name: left out
    pub left_out: Vec<String>,
}

/// Copy the set-up of another gradebook into this empty one
///
/// Its exams with name and weight, their subjects in parts with highest and passing marks, and the
/// grade scale. Never marks, sheets, days of the date sheet or report cards. Only subjects that this
/// class has this year.
/// 409 `not_empty`: this gradebook has an exam already. 422 `copy_wrong`: neither another class of the
/// same year nor the same class in an earlier year, or it has no exam. 422 `year_closed`.
#[utoipa::path(post, path = "/gradebooks/{id}/copy", tag = "gradebook", params(("id" = u64, Path)),
    responses((status = 200, body = CopiedGradebook), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn copy_gradebook(
    a: Auth,
    Path(id): Path<u64>,
    Json(b): Json<CopyGradebook>,
) -> Res<Json<CopiedGradebook>> {
    use gradebooks::Column as G;
    let db = &a.db;
    let book = gradebook(db, id).await?;
    let year = open_year(db, book.academic_year_id).await?;
    // Held until the end: two copies at once give one set-up
    let q = gradebooks::Entity::find_by_id(id).lock_exclusive();
    let book = db.one(q).await?.ok_or(NOT_FOUND)?;
    let q = exams::Entity::find().filter(exams::Column::GradebookId.eq(id));
    if db.count(q).await? > 0 {
        return Err(err(StatusCode::CONFLICT, "not_empty"));
    }
    let from = gradebook(db, b.from).await?;
    let from_year = year_of(db, from.academic_year_id).await?;
    if !may_copy(&from, &from_year, &book, &year) {
        return Err(bad("copy_wrong"));
    }
    let q = exams::Entity::find()
        .filter(exams::Column::GradebookId.eq(from.id))
        .order_by_asc(exams::Column::Position)
        .order_by_asc(exams::Column::Id);
    let source = db.all(q).await?;
    if source.is_empty() {
        return Err(bad("copy_wrong"));
    }
    let offered = subjects_of_class(db, year.model.id, book.class_id).await?;
    let names = subject_names(db).await?;
    let mut left_out = BTreeSet::new();
    let mut parts = 0;
    for (position, e) in source.iter().enumerate() {
        let exam = db
            .insert(exams::ActiveModel {
                academic_year_id: Set(book.academic_year_id),
                gradebook_id: Set(id),
                name: Set(e.name.clone()),
                name_hi: Set(e.name_hi.clone()),
                weight: Set(e.weight),
                position: Set(position as u16),
                ..Default::default()
            })
            .await?;
        let mut rows = vec![];
        for p in parts_of(db, e.id).await? {
            if !offered.contains(&p.subject_id) {
                let name = names.get(&p.subject_id);
                left_out.insert(name.map_or(p.subject_id.to_string(), |s| s.name.clone()));
                continue;
            }
            rows.push(exam_subjects::ActiveModel {
                exam_id: Set(exam),
                class_id: Set(book.class_id),
                subject_id: Set(p.subject_id),
                part: Set(p.part),
                max_marks: Set(p.max_marks),
                passing_marks: Set(p.passing_marks),
                ..Default::default()
            });
        }
        parts += rows.len();
        db.insert_many(rows).await?;
    }
    // The scale goes along; with no exam before, no grade is stored here
    if from.grade_scale_id.is_some() && from.grade_scale_id != book.grade_scale_id {
        let q = gradebooks::Entity::update_many()
            .col_expr(G::GradeScaleId, Expr::value(from.grade_scale_id))
            .filter(G::Id.eq(id));
        db.update(q).await?;
    }
    let after = json!({ "from": from.id, "exams": source.len(), "parts": parts });
    db.audit(
        &a.actor,
        "gradebook_copied",
        "gradebook",
        Some(id),
        None,
        Some(after),
    )
    .await?;
    a.db.commit().await?;
    Ok(Json(CopiedGradebook {
        exams: source.len(),
        parts,
        left_out: left_out.into_iter().collect(),
    }))
}

// ── The page of a section ───────────────────────────────────────────────────

/// A student of a section in a year: in the current one only those still at school.
#[derive(FromQueryResult)]
pub(crate) struct Pupil {
    pub(crate) id: u64,
    pub(crate) student_id: String,
    pub(crate) name: String,
    pub(crate) name_hi: Option<String>,
    pub(crate) roll_no: Option<u16>,
    pub(crate) enrolment: u64,
    pub(crate) class_id: u64,
}

pub(crate) async fn pupils(db: &SchoolDb, year: &Year, section: u64) -> Res<Vec<Pupil>> {
    let student: RelationDef = student_enrollments::Entity::belongs_to(students::Entity)
        .from((En::SchoolId, En::StudentId))
        .to((St::SchoolId, St::Id))
        .into();
    let mut q = student_enrollments::Entity::find()
        .filter(En::AcademicYearId.eq(year.model.id))
        .filter(En::SectionId.eq(section))
        .join(JoinType::InnerJoin, student);
    // An earlier year keeps those who left later
    if !year.closed {
        q = q.filter(St::Status.eq("ACTIVE"));
    }
    let q = q
        .select_only()
        .column_as(St::Id, "id")
        .column_as(St::AdmissionNo, "student_id")
        .column_as(St::Name, "name")
        .column_as(St::NameHi, "name_hi")
        .column(En::RollNo)
        .column_as(En::Id, "enrolment")
        .column(En::ClassId)
        .order_by_asc(En::RollNo)
        .order_by_asc(St::Id);
    Ok(db.rows(q).await?)
}

/// What is stored for these parts: by part and enrolment.
pub(crate) async fn stored(db: &SchoolDb, parts: &[u64]) -> Res<HashMap<(u64, u64), marks::Model>> {
    if parts.is_empty() {
        return Ok(HashMap::new());
    }
    let q = marks::Entity::find().filter(Mk::ExamSubjectId.is_in(parts.to_vec()));
    let all = db.all(q).await?.into_iter();
    Ok(all
        .map(|m| ((m.exam_subject_id, m.enrollment_id), m))
        .collect())
}

async fn sheet_row(
    db: &SchoolDb,
    exam: u64,
    section: u64,
    subject: u64,
) -> Res<Option<gradebook_sheets::Model>> {
    use gradebook_sheets::Column as Gs;
    let q = gradebook_sheets::Entity::find()
        .filter(Gs::ExamId.eq(exam))
        .filter(Gs::SectionId.eq(section))
        .filter(Gs::SubjectId.eq(subject));
    Ok(db.one(q).await?)
}

/// The exam and the section, and the year they are in. 404 when the section is not one of the
/// class of the gradebook.
async fn place(
    db: &SchoolDb,
    exam_id: u64,
    section: u64,
    hold: bool,
) -> Res<(exams::Model, gradebooks::Model, Year)> {
    let (exam, book) = exam(db, exam_id, hold).await?;
    let s = db.one(sections::Entity::find_by_id(section)).await?;
    if s.is_none_or(|s| s.class_id != book.class_id) {
        return Err(NOT_FOUND);
    }
    let year = year_of(db, book.academic_year_id).await?;
    Ok((exam, book, year))
}

#[derive(Serialize, ToSchema)]
pub struct SheetSummary {
    pub subject_id: u64,
    pub subject: String,
    pub subject_hi: Option<String>,
    pub state: SheetState,
    /// Who takes the subject
    pub students: usize,
    /// Of them, with something in every part
    pub entered: usize,
    /// This person may enter marks now
    pub may_enter: bool,
}

#[derive(Serialize, ToSchema)]
pub struct SectionSheets {
    pub exam_id: u64,
    pub exam: String,
    pub section_id: u64,
    pub class_name: String,
    pub section_name: String,
    pub closed: bool,
    /// This person may lock sheets here, or give them back
    pub may_lock: bool,
    /// The subjects of the exam that this person sees here, by name
    pub sheets: Vec<SheetSummary>,
}

/// The page of a section in an exam: every sheet that this person sees, and what is missing
#[utoipa::path(get, path = "/exams/{id}/sections/{section}", tag = "gradebook",
    params(("id" = u64, Path), ("section" = u64, Path)),
    responses((status = 200, body = SectionSheets), (status = 404, body = ApiError)))]
pub async fn section_sheets(
    a: Auth,
    Path((id, section)): Path<(u64, u64)>,
) -> Res<Json<SectionSheets>> {
    use gradebook_sheets::Column as Gs;
    let db = &a.db;
    let (exam, book, year) = place(db, id, section, false).await?;
    let y = year.model.id;
    let seen = a.subjects(Permission::SeeMarks, y).await?;
    if !seen.any(section) {
        return Err(NOT_FOUND);
    }
    let enter = a.subjects(Permission::EnterMarks, y).await?;
    let may_lock = !year.closed
        && a.sections(Permission::LockMarks, y)
            .await?
            .has(Some(section));
    let offered = class_subjects::of_sections(db, y, Some(section)).await?;
    let parts = parts_of(db, id).await?;
    let parts: Vec<_> = parts
        .into_iter()
        .filter(|p| offered.contains(&(section, p.subject_id)))
        .collect();
    let ids: Vec<u64> = parts.iter().map(|p| p.id).collect();
    let marks = stored(db, &ids).await?;
    let pupils = pupils(db, &year, section).await?;
    let enrolments: Vec<u64> = pupils.iter().map(|p| p.enrolment).collect();
    let taken = Taken::of(db, y, &enrolments).await?;
    let q = gradebook_sheets::Entity::find()
        .filter(Gs::ExamId.eq(id))
        .filter(Gs::SectionId.eq(section));
    let states: HashMap<u64, SheetState> = db
        .all(q)
        .await?
        .into_iter()
        .map(|s| (s.subject_id, s.state))
        .collect();
    let names = subject_names(db).await?;
    let subjects: BTreeSet<u64> = parts.iter().map(|p| p.subject_id).collect();
    let mut sheets = vec![];
    for subject in subjects.into_iter().filter(|s| seen.has(section, *s)) {
        let own: Vec<u64> = parts
            .iter()
            .filter(|p| p.subject_id == subject)
            .map(|p| p.id)
            .collect();
        let takers = pupils
            .iter()
            .filter(|p| taken.takes(p.enrolment, p.class_id, subject));
        let takers: Vec<&Pupil> = takers.collect();
        let entered = takers
            .iter()
            .filter(|p| {
                own.iter()
                    .all(|part| marks.contains_key(&(*part, p.enrolment)))
            })
            .count();
        let state = states.get(&subject).copied().unwrap_or(SheetState::Open);
        let name = names.get(&subject);
        sheets.push(SheetSummary {
            subject_id: subject,
            subject: name.map_or(String::new(), |s| s.name.clone()),
            subject_hi: name.and_then(|s| s.name_hi.clone()),
            state,
            students: takers.len(),
            entered,
            may_enter: !year.closed && state == SheetState::Open && enter.has(section, subject),
        });
    }
    sheets.sort_by(|a, b| a.subject.cmp(&b.subject));
    let named = section_named(db, section).await?;
    Ok(Json(SectionSheets {
        exam_id: id,
        exam: exam.name,
        section_id: section,
        class_name: book.class_name,
        section_name: named.section_name,
        closed: year.closed,
        may_lock,
        sheets,
    }))
}

// ── One sheet ───────────────────────────────────────────────────────────────

/// What stands for one student in one part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, ToSchema)]
pub struct ExamMark {
    #[schema(value_type = Option<f64>)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marks: Option<Decimal>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub absent: bool,
    /// Not a zero: ill, or came after the exam
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub excused: bool,
    /// Of a subject that has only grades
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grade: Option<String>,
}

impl ExamMark {
    fn of(m: &marks::Model) -> Self {
        Self {
            marks: m.marks,
            absent: m.is_absent,
            excused: m.is_excused,
            grade: m.grade.clone(),
        }
    }

    fn is_empty(&self) -> bool {
        *self == ExamMark::default()
    }

    /// Refuses what does not fit this part.
    /// A grade comes back as the scale writes it.
    fn checked(mut self, part: &exam_subjects::Model, grades: &[String]) -> Res<Self> {
        let kinds = [
            self.marks.is_some(),
            self.absent,
            self.excused,
            self.grade.is_some(),
        ];
        if kinds.iter().filter(|k| **k).count() > 1 {
            return Err(bad("not_understood"));
        }
        if let Some(m) = self.marks {
            let max = part.max_marks.ok_or(bad("not_understood"))?;
            if m < Decimal::ZERO || m.round_dp(2) != m {
                return Err(bad("not_understood"));
            }
            if m > max {
                return Err(bad("marks_too_high"));
            }
        }
        if let Some(g) = &self.grade {
            let mut scale = grades
                .iter()
                .filter(|s| s.to_lowercase() == g.trim().to_lowercase());
            match (part.max_marks, scale.next()) {
                (None, Some(s)) => self.grade = Some(s.clone()),
                _ => return Err(bad("grade_unknown")),
            }
        }
        Ok(self)
    }
}

#[derive(Serialize, ToSchema)]
pub struct SheetPart {
    pub id: u64,
    /// Empty: the whole subject
    pub part: String,
    #[schema(value_type = Option<f64>)]
    pub max_marks: Option<Decimal>,
    #[schema(value_type = Option<f64>)]
    pub passing_marks: Option<Decimal>,
}

#[derive(Serialize, ToSchema)]
pub struct SheetStudent {
    pub id: u64,
    pub student_id: String,
    pub name: String,
    pub name_hi: Option<String>,
    pub roll_no: Option<u16>,
    /// By the `id` of the part. A part left out has nothing yet
    pub marks: BTreeMap<u64, ExamMark>,
}

#[derive(Serialize, ToSchema)]
pub struct Sheet {
    pub exam_id: u64,
    pub exam: String,
    pub section_id: u64,
    pub class_name: String,
    pub section_name: String,
    pub subject_id: u64,
    pub subject: String,
    pub subject_hi: Option<String>,
    pub state: SheetState,
    /// Send it back with a save or a change of state
    pub version: u32,
    pub closed: bool,
    pub parts: Vec<SheetPart>,
    /// Of the scale of the gradebook, from the highest, where a part has only grades
    pub grades: Vec<String>,
    /// Who takes the subject, by roll number
    pub students: Vec<SheetStudent>,
    /// This person may enter marks now
    pub may_enter: bool,
    /// May lock the sheet or give it back
    pub may_lock: bool,
    /// May change a mark with a reason, also when it is locked or the year is over
    pub may_correct: bool,
}

/// Everything about one sheet, read inside the transaction.
struct Held {
    exam: exams::Model,
    book: gradebooks::Model,
    year: Year,
    section: u64,
    subject: u64,
    parts: Vec<exam_subjects::Model>,
    takers: Vec<Pupil>,
    /// Student IDs of those in the section who do not take the subject, in small letters
    others: HashSet<String>,
    row: Option<gradebook_sheets::Model>,
}

impl Held {
    /// 404 when the subject is not one of the exam, or this person does not see it here.
    async fn take(a: &Auth, exam: u64, section: u64, subject: u64, hold: bool) -> Res<Self> {
        let db = &a.db;
        if hold {
            // Before the exam: no new year starts while marks are saved
            shared_year(db).await?;
        }
        let (exam, book, year) = place(db, exam, section, hold).await?;
        let y = year.model.id;
        if !a
            .subjects(Permission::SeeMarks, y)
            .await?
            .has(section, subject)
        {
            return Err(NOT_FOUND);
        }
        let parts = parts_of(db, exam.id).await?.into_iter();
        let parts: Vec<_> = parts.filter(|p| p.subject_id == subject).collect();
        if parts.is_empty() {
            return Err(NOT_FOUND);
        }
        let pupils = pupils(db, &year, section).await?;
        let enrolments: Vec<u64> = pupils.iter().map(|p| p.enrolment).collect();
        let taken = Taken::of(db, y, &enrolments).await?;
        let (takers, others): (Vec<Pupil>, Vec<Pupil>) = pupils
            .into_iter()
            .partition(|p| taken.takes(p.enrolment, p.class_id, subject));
        let row = sheet_row(db, exam.id, section, subject).await?;
        Ok(Self {
            others: others.iter().map(|p| p.student_id.to_lowercase()).collect(),
            takers,
            row,
            exam,
            book,
            year,
            section,
            subject,
            parts,
        })
    }

    fn state(&self) -> SheetState {
        self.row.as_ref().map_or(SheetState::Open, |r| r.state)
    }

    fn version(&self) -> u32 {
        self.row.as_ref().map_or(0, |r| r.version)
    }

    async fn may_enter(&self, a: &Auth) -> Res<bool> {
        let enter = a
            .subjects(Permission::EnterMarks, self.year.model.id)
            .await?;
        let open = !self.year.closed && self.state() == SheetState::Open;
        Ok(open && enter.has(self.section, self.subject))
    }

    async fn may_lock(&self, a: &Auth) -> Res<bool> {
        let lock = a
            .sections(Permission::LockMarks, self.year.model.id)
            .await?;
        Ok(!self.year.closed && lock.has(Some(self.section)))
    }

    /// Writes the next version of the sheet, or its first.
    async fn bump(&self, a: &Auth, state: SheetState) -> Res<u32> {
        use gradebook_sheets::Column as Gs;
        let db = &a.db;
        let version = self.version() + 1;
        match &self.row {
            Some(row) => {
                let q = gradebook_sheets::Entity::update_many()
                    .col_expr(Gs::Version, Expr::value(version))
                    .col_expr(Gs::State, Expr::value(state.to_value()))
                    .col_expr(Gs::ChangedBy, Expr::value(a.user.id))
                    .filter(Gs::Id.eq(row.id));
                db.update(q).await?;
            }
            None => {
                db.insert(gradebook_sheets::ActiveModel {
                    exam_id: Set(self.exam.id),
                    section_id: Set(self.section),
                    subject_id: Set(self.subject),
                    state: Set(state),
                    version: Set(version),
                    changed_by: Set(a.user.id),
                    ..Default::default()
                })
                .await?;
            }
        }
        Ok(version)
    }

    fn about(&self) -> Value {
        json!({ "exam": self.exam.id, "section": self.section, "subject": self.subject })
    }
}

/// One sheet: the parts of the subject, the students who take it, and their marks
#[utoipa::path(get, path = "/exams/{id}/sections/{section}/subjects/{subject}", tag = "gradebook",
    params(("id" = u64, Path), ("section" = u64, Path), ("subject" = u64, Path)),
    responses((status = 200, body = Sheet), (status = 404, body = ApiError)))]
pub async fn get_sheet(
    a: Auth,
    Path((id, section, subject)): Path<(u64, u64, u64)>,
) -> Res<Json<Sheet>> {
    let db = &a.db;
    let held = Held::take(&a, id, section, subject, false).await?;
    let ids: Vec<u64> = held.parts.iter().map(|p| p.id).collect();
    let marks = stored(db, &ids).await?;
    let names = subject_names(db).await?;
    let name = names.get(&subject);
    let named = section_named(db, section).await?;
    let students = held.takers.iter().map(|p| SheetStudent {
        id: p.id,
        student_id: p.student_id.clone(),
        name: p.name.clone(),
        name_hi: p.name_hi.clone(),
        roll_no: p.roll_no,
        marks: ids
            .iter()
            .filter_map(|part| {
                marks
                    .get(&(*part, p.enrolment))
                    .map(|m| (*part, ExamMark::of(m)))
            })
            .collect(),
    });
    let graded = held.parts.iter().any(|p| p.max_marks.is_none());
    let grades = match graded {
        true => grades_of(db, held.book.grade_scale_id).await?,
        false => vec![],
    };
    let parts = held.parts.iter().map(|p| SheetPart {
        id: p.id,
        part: p.part.clone(),
        max_marks: p.max_marks,
        passing_marks: p.passing_marks,
    });
    Ok(Json(Sheet {
        may_enter: held.may_enter(&a).await?,
        may_lock: held.may_lock(&a).await?,
        may_correct: a.rights.has(Permission::CorrectMarks),
        exam_id: id,
        exam: held.exam.name.clone(),
        section_id: section,
        class_name: held.book.class_name.clone(),
        section_name: named.section_name,
        subject_id: subject,
        subject: name.map_or(String::new(), |s| s.name.clone()),
        subject_hi: name.and_then(|s| s.name_hi.clone()),
        state: held.state(),
        version: held.version(),
        closed: held.year.closed,
        parts: parts.collect(),
        grades,
        students: students.collect(),
    }))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OneExamMark {
    /// The student, by `id`
    pub student_id: u64,
    /// The part, by its `id` in `parts`
    pub exam_subject_id: u64,
    /// None of the four: the mark is taken away
    #[schema(value_type = Option<f64>)]
    #[serde(default)]
    pub marks: Option<Decimal>,
    #[serde(default)]
    pub absent: bool,
    /// Not a zero: ill, or came after the exam
    #[serde(default)]
    pub excused: bool,
    /// Where the part has only grades
    #[serde(default)]
    pub grade: Option<String>,
}

impl OneExamMark {
    fn of(student_id: u64, exam_subject_id: u64, m: ExamMark) -> Self {
        Self {
            student_id,
            exam_subject_id,
            marks: m.marks,
            absent: m.absent,
            excused: m.excused,
            grade: m.grade,
        }
    }

    fn mark(self) -> ExamMark {
        ExamMark {
            marks: self.marks,
            absent: self.absent,
            excused: self.excused,
            grade: self.grade,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveMarks {
    /// Of the sheet that was loaded. 409 `marks_changed` when somebody saved meanwhile
    version: u32,
    /// Up to 2000. Students and parts not named keep what they have
    marks: Vec<OneExamMark>,
    /// Needed in a sheet that was handed in or locked, and in an earlier year: why it is changed.
    /// Up to 300 letters
    reason: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct SheetSaved {
    /// The sheet's version now
    pub version: u32,
}

/// Writes these marks into a held sheet. `version`: None from an Excel file, which replaces what it
/// names. Refuses whatever this person may not do there.
async fn write_marks(
    a: &Auth,
    held: &Held,
    wanted: Vec<OneExamMark>,
    version: Option<u32>,
    reason: Option<String>,
) -> Res<u32> {
    let db = &a.db;
    let reason = reason
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty());
    if reason
        .as_ref()
        .is_some_and(|r| r.chars().count() > REASON_MAX)
    {
        return Err(bad("reason_too_long"));
    }
    // Who corrects needs a reason; everybody else an open sheet of the own subject
    let shut = match (held.year.closed, held.state()) {
        (true, _) => Some("year_closed"),
        (false, SheetState::Locked) => Some("sheet_locked"),
        (false, SheetState::HandedIn) => Some("sheet_handed_in"),
        (false, SheetState::Open) => None,
    };
    let correcting = match shut {
        Some(code) if !a.rights.has(Permission::CorrectMarks) => return Err(bad(code)),
        Some(_) if reason.is_none() || version.is_none() => return Err(bad("reason_needed")),
        Some(_) => true,
        None if !held.may_enter(a).await? => return Err(NOT_FOUND),
        None => false,
    };
    if wanted.len() > MARKS_MAX {
        return Err(bad("too_many_rows"));
    }
    let y = held.year.model.id;
    let offered = class_subjects::of_sections(db, y, Some(held.section)).await?;
    if !offered.contains(&(held.section, held.subject)) {
        return Err(bad("not_in_class"));
    }
    let grades = grades_of(db, held.book.grade_scale_id).await?;
    let parts: HashMap<u64, &exam_subjects::Model> = held.parts.iter().map(|p| (p.id, p)).collect();
    let takers: HashMap<u64, u64> = held.takers.iter().map(|p| (p.id, p.enrolment)).collect();
    let ids: Vec<u64> = held.parts.iter().map(|p| p.id).collect();
    let old = stored(db, &ids).await?;
    let mut asked: BTreeMap<(u64, u64), ExamMark> = BTreeMap::new();
    for m in wanted {
        let part = parts.get(&m.exam_subject_id).ok_or(NOT_FOUND)?;
        let enrolment = *takers.get(&m.student_id).ok_or(bad("not_taking_subject"))?;
        let mark = m.mark();
        // What stands there already is no change, also when the rules changed since
        let same = old.get(&(part.id, enrolment)).map(ExamMark::of) == Some(mark.clone());
        let mark = match same {
            true => mark,
            false => mark.checked(part, &grades)?,
        };
        if asked.insert((part.id, enrolment), mark).is_some() {
            return Err(bad("not_understood"));
        }
    }
    let changed: Vec<(&(u64, u64), &ExamMark)> = asked
        .iter()
        .filter(|(key, mark)| old.get(key).map(ExamMark::of).unwrap_or_default() != **mark)
        .collect();
    // Saved again as it is, also because the answer was lost, is no change
    if changed.is_empty() {
        return Ok(held.version());
    }
    if version.is_some_and(|v| v != held.version()) {
        return Err(err(StatusCode::CONFLICT, "marks_changed"));
    }
    for part in &ids {
        let gone = changed.iter().filter(|((p, _), _)| p == part);
        let gone: Vec<u64> = gone.map(|((_, e), _)| *e).collect();
        if gone.is_empty() {
            continue;
        }
        let q = marks::Entity::delete_many()
            .filter(Mk::ExamSubjectId.eq(*part))
            .filter(Mk::EnrollmentId.is_in(gone));
        db.delete(q).await?;
    }
    let rows = changed.iter().filter(|(_, m)| !m.is_empty());
    let rows = rows.map(|((part, enrolment), m)| marks::ActiveModel {
        exam_subject_id: Set(*part),
        enrollment_id: Set(*enrolment),
        marks: Set(m.marks),
        is_absent: Set(m.absent),
        is_excused: Set(m.excused),
        grade: Set(m.grade.clone()),
        entered_by: Set(a.user.id),
        ..Default::default()
    });
    db.insert_many(rows.collect()).await?;
    let version = held.bump(a, held.state()).await?;
    let student_of: HashMap<u64, u64> = held.takers.iter().map(|p| (p.enrolment, p.id)).collect();
    let line =
        |(part, enrolment): &(u64, u64), m: &ExamMark| json!([student_of[enrolment], part, m]);
    let after: Vec<Value> = changed.iter().map(|(k, m)| line(k, m)).collect();
    let mut about = held.about();
    about["changed"] = json!(changed.len());
    match correcting {
        true => {
            let before: Vec<Value> = changed
                .iter()
                .map(|(k, _)| line(k, &old.get(k).map(ExamMark::of).unwrap_or_default()))
                .collect();
            let change = crate::db::Change {
                before: Some(json!({ "about": about, "student_part_mark": before })),
                after: Some(json!({ "about": about, "student_part_mark": after })),
            };
            let reason = reason.unwrap_or_default();
            db.audit_because(
                &a.actor,
                "marks_corrected",
                ("exam", held.exam.id),
                change,
                reason,
            )
            .await?;
        }
        false => {
            let after = Some(json!({ "about": about, "student_part_mark": after }));
            db.audit(
                &a.actor,
                "marks_saved",
                "exam",
                Some(held.exam.id),
                None,
                after,
            )
            .await?;
        }
    }
    Ok(version)
}

/// Save marks of one sheet
///
/// Only the students and parts that are named. Marks, absent, excused, or a grade where the part has
/// only grades; nothing takes the mark away.
///
/// 404 also for whoever may not enter this subject in this section. 409 `marks_changed`.
/// 422 `sheet_handed_in`, `sheet_locked`, `year_closed`: only a correction with a reason.
/// 422 `marks_too_high`, `grade_unknown`, `not_taking_subject`: the student does not take it.
#[utoipa::path(put, path = "/exams/{id}/sections/{section}/subjects/{subject}", tag = "gradebook",
    params(("id" = u64, Path), ("section" = u64, Path), ("subject" = u64, Path)),
    responses((status = 200, body = SheetSaved), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn save_sheet(
    a: Auth,
    Path((id, section, subject)): Path<(u64, u64, u64)>,
    Json(b): Json<SaveMarks>,
) -> Res<Json<SheetSaved>> {
    let held = Held::take(&a, id, section, subject, true).await?;
    let version = write_marks(&a, &held, b.marks, Some(b.version), b.reason).await?;
    a.db.commit().await?;
    Ok(Json(SheetSaved { version }))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSheetState {
    /// HANDED_IN by its teacher. OPEN, giving it back, or LOCKED by the class teacher or the office
    state: SheetState,
    /// Of the sheet that was looked at. 409 `marks_changed` when somebody saved meanwhile
    version: u32,
}

/// Hand a sheet in, give it back to its teacher, or lock it
///
/// A locked sheet stays locked: a mark there changes only with a reason.
///
/// 422 `sheet_locked`, `year_closed`, `not_understood`: from this state not to that one.
#[utoipa::path(put, path = "/exams/{id}/sections/{section}/subjects/{subject}/state", tag = "gradebook",
    params(("id" = u64, Path), ("section" = u64, Path), ("subject" = u64, Path)),
    responses((status = 200, body = SheetSaved), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn set_sheet_state(
    a: Auth,
    Path((id, section, subject)): Path<(u64, u64, u64)>,
    Json(b): Json<SetSheetState>,
) -> Res<Json<SheetSaved>> {
    use SheetState::*;
    let db = &a.db;
    let held = Held::take(&a, id, section, subject, true).await?;
    if held.year.closed {
        return Err(bad("year_closed"));
    }
    let now = held.state();
    if now == b.state {
        return Ok(Json(SheetSaved {
            version: held.version(),
        }));
    }
    let enter = a
        .subjects(Permission::EnterMarks, held.year.model.id)
        .await?;
    let allowed = match (now, b.state) {
        (Locked, _) => return Err(bad("sheet_locked")),
        (Open, HandedIn) => enter.has(section, subject),
        (Open | HandedIn, Locked) | (HandedIn, Open) => held.may_lock(&a).await?,
        _ => return Err(bad("not_understood")),
    };
    if !allowed {
        return Err(FORBIDDEN);
    }
    if b.version != held.version() {
        return Err(err(StatusCode::CONFLICT, "marks_changed"));
    }
    let version = held.bump(&a, b.state).await?;
    let before = Some(json!({ "about": held.about(), "state": now }));
    let after = Some(json!({ "about": held.about(), "state": b.state }));
    db.audit(&a.actor, "sheet_state_set", "exam", Some(id), before, after)
        .await?;
    a.db.commit().await?;
    Ok(Json(SheetSaved { version }))
}

// ── From an Excel file (`import.rs`) ────────────────────────────────────────

/// One line of the file: the student by Student ID, the part by name, and what stands there.
pub(crate) struct MarkLine {
    pub(crate) row: usize,
    pub(crate) student_id: String,
    pub(crate) part: String,
    pub(crate) mark: String,
}

/// What `import.rs` reports for a line: its row, the column key and the error code.
pub(crate) type LineError = (usize, &'static str, &'static str);

/// "AB" absent, "EX" excused, a number, or a grade where the part has only grades. Empty: nothing.
fn mark_of(typed: &str, part: &exam_subjects::Model) -> Option<ExamMark> {
    let t = typed.trim();
    let mut m = ExamMark::default();
    match t.to_ascii_uppercase().as_str() {
        "" => {}
        "AB" | "ABSENT" => m.absent = true,
        "EX" | "EXCUSED" => m.excused = true,
        _ if part.max_marks.is_none() => m.grade = Some(t.to_string()),
        _ => m.marks = Some(t.parse().ok()?),
    }
    Some(m)
}

/// Checks the lines of a file against one sheet, and saves them when there is no error and `save`.
/// Only into an open sheet of the current year, by its teacher.
pub(crate) async fn import(
    a: &Auth,
    (exam, section, subject): (u64, u64, u64),
    lines: Vec<MarkLine>,
    save: bool,
) -> Res<Vec<LineError>> {
    let held = Held::take(a, exam, section, subject, save).await?;
    if !held.may_enter(a).await? {
        let code = match (held.year.closed, held.state()) {
            (true, _) => "year_closed",
            (_, SheetState::Locked) => "sheet_locked",
            (_, SheetState::HandedIn) => "sheet_handed_in",
            _ => return Err(NOT_FOUND),
        };
        return Err(bad(code));
    }
    let grades = grades_of(&a.db, held.book.grade_scale_id).await?;
    let by_id: HashMap<String, u64> = held
        .takers
        .iter()
        .map(|p| (p.student_id.to_lowercase(), p.id))
        .collect();
    let mut errors = vec![];
    let mut seen = HashSet::new();
    let mut wanted = vec![];
    for l in lines {
        let id = l.student_id.trim().to_lowercase();
        let Some(student) = by_id.get(&id) else {
            let code = match held.others.contains(&id) {
                true => "not_taking_subject",
                false => "id_unknown",
            };
            errors.push((l.row, "student_id", code));
            continue;
        };
        let wanted_part = l
            .part
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let part = held
            .parts
            .iter()
            .find(|p| p.part.to_lowercase() == wanted_part);
        let Some(part) = part else {
            errors.push((l.row, "part", "not_understood"));
            continue;
        };
        if !seen.insert((*student, part.id)) {
            errors.push((l.row, "student_id", "twice_in_file"));
            continue;
        }
        let mark = mark_of(&l.mark, part).ok_or(bad("not_understood"));
        match mark.and_then(|m| m.checked(part, &grades)) {
            Ok(mark) => wanted.push(OneExamMark::of(*student, part.id, mark)),
            Err(e) => errors.push((l.row, "mark", e.code)),
        }
    }
    if save && errors.is_empty() {
        write_marks(a, &held, wanted, None, None).await?;
    }
    Ok(errors)
}
