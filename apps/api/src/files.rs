//! Photos of students and staff, and the report card as a PDF (wave 3, stream S2), see
//! `docs/FILES.md`. A photo is made small, kept in a private S3 bucket, or in development in a folder,
//! and only this server reads it, after checking who asks. The school's logo stays in `school_logos`
//! (`look.rs`).

use crate::{
    App,
    auth::{Auth, my_students, roles_of},
    byhand::enrolment,
    crypto::sha256,
    db::SchoolDb,
    error::*,
    import::ImportForm,
    models::*,
    pdf::{self, Lang},
    people::current_year,
    report_cards::card_and_access,
    rights::Permission,
    staff::is_staff,
};
use axum::{
    Json,
    body::Bytes,
    extract::{Multipart, Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use image::{
    DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader, Limits,
    imageops::{self, FilterType},
    metadata::Orientation,
};
use object_store::{
    ClientOptions, ObjectStore, ObjectStoreExt, RetryConfig, aws::AmazonS3Builder,
    local::LocalFileSystem,
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QuerySelect, Set, sea_query::Expr};
use serde::{Deserialize, Serialize};
use std::{io::Cursor, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Semaphore;
use utoipa::{IntoParams, ToSchema};

const STORAGE_DOWN: ApiError = err(StatusCode::SERVICE_UNAVAILABLE, "storage_down");

// ── Storage ─────────────────────────────────────────────────────────────────

/// Where pictures are kept. No `Debug`: it holds the keys.
pub enum Storage {
    S3 {
        bucket: String,
        region: String,
        key_id: String,
        secret: String,
        endpoint: Option<String>,
    },
    Folder(PathBuf),
    /// Production without S3: commands such as `migrate` still run, the server does not start
    Missing(String),
}

impl Storage {
    /// Reads the settings through `get`. An empty one counts as not set.
    pub fn read(production: bool, get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |k: &str| {
            get(k)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        const NEEDED: [&str; 4] = [
            "S3_BUCKET",
            "S3_REGION",
            "S3_ACCESS_KEY_ID",
            "S3_SECRET_ACCESS_KEY",
        ];
        let endpoint = get("S3_ENDPOINT");
        match NEEDED.map(&get) {
            [Some(bucket), Some(region), Some(key_id), Some(secret)] => {
                if production
                    && endpoint
                        .as_ref()
                        .is_some_and(|e| !e.starts_with("https://"))
                {
                    return Err("S3_ENDPOINT must start with https:// in production".into());
                }
                Ok(Self::S3 {
                    bucket,
                    region,
                    key_id,
                    secret,
                    endpoint,
                })
            }
            values if endpoint.is_none() && values.iter().all(Option::is_none) => {
                if production {
                    let why = "S3_BUCKET is not set: production keeps photos only in S3, see .env.example";
                    return Ok(Self::Missing(why.into()));
                }
                Ok(Self::Folder(
                    get("FILES_DIR").unwrap_or(".data/files".into()).into(),
                ))
            }
            values => {
                let missing = NEEDED.iter().zip(values).find(|(_, v)| v.is_none());
                let name = missing.map_or("S3_BUCKET", |(name, _)| name);
                Err(format!("{name} is not set, but other S3 settings are"))
            }
        }
    }
}

#[derive(Clone)]
pub struct Files(Result<Arc<dyn ObjectStore>, String>);

impl Files {
    /// Why there is no storage. `serve` does not start then
    pub fn missing(&self) -> Option<&str> {
        self.0.as_ref().err().map(String::as_str)
    }

    fn store(&self) -> Res<&Arc<dyn ObjectStore>> {
        self.0.as_ref().map_err(|_| STORAGE_DOWN)
    }

    pub fn open(storage: Storage) -> Result<Self, String> {
        match storage {
            Storage::Missing(why) => Ok(Self(Err(why))),
            Storage::Folder(dir) => {
                let fail = |e: String| format!("FILES_DIR {}: {e}", dir.display());
                std::fs::create_dir_all(&dir).map_err(|e| fail(e.to_string()))?;
                let store =
                    LocalFileSystem::new_with_prefix(&dir).map_err(|e| fail(e.to_string()))?;
                Ok(Self(Ok(Arc::new(store.with_automatic_cleanup(true)))))
            }
            Storage::S3 {
                bucket,
                region,
                key_id,
                secret,
                endpoint,
            } => {
                let plain = endpoint.as_ref().is_some_and(|e| e.starts_with("http://"));
                let client = ClientOptions::new()
                    .with_timeout(Duration::from_secs(10))
                    .with_connect_timeout(Duration::from_secs(5))
                    .with_allow_http(plain);
                let retry = RetryConfig {
                    max_retries: 2,
                    retry_timeout: Duration::from_secs(15),
                    ..Default::default()
                };
                let mut s3 = AmazonS3Builder::new()
                    .with_bucket_name(bucket)
                    .with_region(region)
                    .with_access_key_id(key_id)
                    .with_secret_access_key(secret)
                    .with_client_options(client)
                    .with_retry(retry);
                if let Some(e) = endpoint {
                    s3 = s3.with_endpoint(e);
                }
                Ok(Self(Ok(Arc::new(
                    s3.build().map_err(|e| format!("S3: {e}"))?,
                ))))
            }
        }
    }

    pub(crate) async fn put(&self, key: &str, bytes: Vec<u8>) -> Res<()> {
        let done = self.store()?.put(&key.into(), bytes.into()).await;
        done.map(drop).map_err(|e| down(key, e))
    }

    async fn get(&self, key: &str) -> Res<Bytes> {
        let store = self.store()?;
        let read = async { store.get(&key.into()).await?.bytes().await };
        read.await.map_err(|e| match e {
            // Replaced a moment ago
            object_store::Error::NotFound { .. } => {
                tracing::warn!("storage, {key}: not there");
                NOT_FOUND
            }
            e => down(key, e),
        })
    }

    /// The database no longer names it, so a failure is only written to the log.
    pub(crate) async fn remove(&self, key: &str) {
        let Ok(store) = self.store() else { return };
        if let Err(e) = store.delete(&key.into()).await
            && !matches!(e, object_store::Error::NotFound { .. })
        {
            down(key, e);
        }
    }
}

/// The log gets what failed, never S3's answer: that can repeat the access key.
fn down(key: &str, e: object_store::Error) -> ApiError {
    let text = e.to_string();
    tracing::error!("storage, {key}: {}", text.split('<').next().unwrap_or(""));
    STORAGE_DOWN
}

/// A person's photo is kept twice: `key` for a page of its own, this one for lists.
pub(crate) fn small_key(key: &str) -> String {
    format!("{}-s.webp", key.trim_end_matches(".webp"))
}

// ── Pictures ────────────────────────────────────────────────────────────────

const SIDE_MAX: u32 = 8000;
const MEMORY_MAX: u64 = 200 * 1024 * 1024;
const BIG: u32 = 512;
const SMALL: u32 = 128;
const EVENT_SMALL: u32 = 320;

const WRONG: ApiError = bad("picture_wrong");

/// Pictures take much memory, so only two are made at a time.
static WORKERS: Semaphore = Semaphore::const_new(2);

async fn work<T: Send + 'static>(job: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    let turn = WORKERS.acquire().await.map_err(internal)?;
    let done = tokio::task::spawn_blocking(move || {
        // Held until the work ends, also when the request is given up
        let _turn = turn;
        job()
    });
    done.await.map_err(|e| {
        tracing::error!("picture: {e}");
        WRONG
    })?
}

/// The picture in an upload, judged by its content, and how the camera was held.
fn open(upload: &[u8]) -> Res<(DynamicImage, Orientation)> {
    let mut reader = ImageReader::new(Cursor::new(upload))
        .with_guessed_format()
        .map_err(|_| WRONG)?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
    ) {
        return Err(WRONG);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(SIDE_MAX);
    limits.max_image_height = Some(SIDE_MAX);
    limits.max_alloc = Some(MEMORY_MAX);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| WRONG)?;
    if decoder.total_bytes() > MEMORY_MAX {
        return Err(WRONG);
    }
    let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let picture = DynamicImage::from_decoder(decoder).map_err(|_| WRONG)?;
    Ok((picture, turn))
}

/// The new size, as RGB, or RGBA where the picture can be seen through.
fn resized(picture: DynamicImage, width: u32, height: u32) -> DynamicImage {
    if !picture.color().has_alpha() {
        let rgb = DynamicImage::ImageRgb8(picture.into_rgb8());
        return rgb.resize_exact(width, height, FilterType::Lanczos3);
    }
    let mut rgba = picture.into_rgba8();
    // Colours weighted by how solid they are, or the unseen colour of clear pixels leaves an edge
    for p in rgba.pixels_mut() {
        let a = u16::from(p[3]);
        for c in &mut p.0[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    let mut rgba = imageops::resize(&rgba, width, height, FilterType::Lanczos3);
    for p in rgba.pixels_mut() {
        let a = u16::from(p[3]);
        for c in &mut p.0[..3] {
            if let Some(v) = (u16::from(*c) * 255 + a / 2).checked_div(a) {
                *c = v.min(255) as u8;
            }
        }
    }
    DynamicImage::ImageRgba8(rgba)
}

/// Takes only what `resized` gives. Nothing else of the upload, such as the place a photo was taken,
/// comes along.
fn webp_of(picture: &DynamicImage, quality: f32) -> Res<Vec<u8>> {
    let (pixels, w, h) = (picture.as_bytes(), picture.width(), picture.height());
    let encoder = match picture.color().has_alpha() {
        true => webp::Encoder::from_rgba(pixels, w, h),
        false => webp::Encoder::from_rgb(pixels, w, h),
    };
    encoder
        .encode_simple(false, quality)
        .map(|bytes| bytes.to_vec())
        .map_err(|e| internal(format!("webp: {e:?}")))
}

/// A page of homework must stay whole, including the corners. Turn only after resizing, so a
/// phone photo needs no second full-size buffer. Never keep the camera metadata.
pub(crate) async fn homework_photo(bytes: Bytes) -> Res<Vec<u8>> {
    work(move || {
        let (picture, turn) = open(&bytes)?;
        let (w, h) = picture.dimensions();
        let longest = w.max(h);
        let side = |n: u32| (n * longest.min(1600)).div_ceil(longest);
        let mut page = resized(picture, side(w), side(h));
        page.apply_orientation(turn);
        webp_of(&page, 85.0)
    })
    .await
}

/// A photo of an event: the whole picture, at most 1600 pixels on its longest side, and the middle square of
/// it at 320 for the grid of the album, which a phone loads first. Never the camera metadata.
pub(crate) async fn event_photo(bytes: Bytes) -> Res<(Vec<u8>, Vec<u8>)> {
    work(move || {
        let (picture, turn) = open(&bytes)?;
        let (w, h) = picture.dimensions();
        let longest = w.max(h);
        let fit = |n: u32| (n * longest.min(1600)).div_ceil(longest);
        // Made small first: a second full-size copy of a phone photo would need much memory
        let big = resized(picture, fit(w), fit(h));
        let (w, h) = big.dimensions();
        let side = w.min(h);
        let square = big.crop_imm((w - side) / 2, (h - side) / 2, side, side);
        let mut small = resized(square, EVENT_SMALL, EVENT_SMALL);
        small.apply_orientation(turn);
        let mut big = big;
        big.apply_orientation(turn);
        Ok((webp_of(&big, 82.0)?, webp_of(&small, 72.0)?))
    })
    .await
}

/// The middle square of a photo, big and small.
fn person(upload: &[u8]) -> Res<(Vec<u8>, Vec<u8>)> {
    let (picture, turn) = open(upload)?;
    let (w, h) = picture.dimensions();
    let side = w.min(h);
    // Cut first: a very long picture scaled first would need gigabytes
    let square = picture.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    drop(picture);
    let mut big = resized(square, BIG, BIG);
    // Turned last, when it is small. The middle stays the middle
    big.apply_orientation(turn);
    let small = resized(big.clone(), SMALL, SMALL);
    Ok((webp_of(&big, 78.0)?, webp_of(&small, 72.0)?))
}

/// The file of a form. The body is already all here: `limits::files` took it in.
async fn file_of(mut form: Multipart) -> Res<Vec<u8>> {
    while let Some(f) = form.next_field().await.map_err(|_| bad("file_too_big"))? {
        if f.name() == Some("file") {
            return Ok(f.bytes().await.map_err(|_| bad("file_too_big"))?.into());
        }
    }
    Err(bad("no_file"))
}

// ── Changing ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
enum Person {
    Student,
    Staff,
}

/// The photo a person has now, after checking that the asker may change it. 404 for anybody who is not
/// one, or whom the asker does not cover. `lock`: until the commit, so two uploads at once cannot both
/// leave a photo behind.
async fn photo_of(a: &Auth, who: Person, id: u64, lock: bool) -> Res<Option<u64>> {
    let db = &a.db;
    match who {
        Person::Student => {
            let mut q = students::Entity::find_by_id(id);
            if lock {
                q = q.lock_exclusive();
            }
            let s = db.one(q).await?.ok_or(NOT_FOUND)?;
            let year = current_year(db).await?.id;
            let section = enrolment(db, year, id).await?.map(|e| e.section_id);
            if !a
                .sections(Permission::ChangeStudents, year)
                .await?
                .has(section)
            {
                return Err(NOT_FOUND);
            }
            Ok(s.photo_file_id)
        }
        Person::Staff => {
            if !is_staff(&roles_of(db, id).await?) {
                return Err(NOT_FOUND);
            }
            let mut q = users::Entity::find_by_id(id);
            if lock {
                q = q.lock_exclusive();
            }
            let u = db.one(q).await?.ok_or(NOT_FOUND)?;
            a.must_cover(&[id]).await?;
            Ok(u.photo_file_id)
        }
    }
}

/// New objects first, then the database, then the old objects. `None`: remove the photo.
async fn change_photo(
    app: App,
    a: Auth,
    who: Person,
    id: u64,
    upload: Option<Multipart>,
) -> Res<StatusCode> {
    // Before any work is done for somebody who is not there
    photo_of(&a, who, id, false).await?;
    let school = a.db.school_id();
    let (a, new) = match upload {
        Some(form) => {
            let bytes = file_of(form).await?;
            // The database connection goes back while the picture is made and stored
            let store = app.files.clone();
            a.away(&app, async move {
                let (big, small) = work(move || person(&bytes)).await?;
                let key = format!(
                    "schools/{school}/photos/{}.webp",
                    uuid::Uuid::new_v4().simple()
                );
                let size = (big.len() + small.len()) as u32;
                // shortcut: if saving fails from here on, or a delete below does, objects stay in
                // storage that no row names; sweep them once that takes real space
                store.put(&key, big).await?;
                store.put(&small_key(&key), small).await?;
                Ok(Some((key, size)))
            })
            .await?
        }
        None => (a, None),
    };
    let db = &a.db;
    let old = match photo_of(&a, who, id, true).await? {
        Some(file) => db.one(files::Entity::find_by_id(file)).await?,
        None => None,
    };
    if new.is_none() && old.is_none() {
        return Ok(StatusCode::NO_CONTENT);
    }
    let action = match new.is_some() {
        true => "photo_changed",
        false => "photo_removed",
    };
    let file = match new {
        Some((key, size)) => {
            let purpose = match who {
                Person::Student => "STUDENT_PHOTO",
                Person::Staff => "STAFF_PHOTO",
            };
            let row = files::ActiveModel {
                storage_key: Set(key),
                // Never the name of the uploaded file: it can say who or where
                original_name: Set("photo.webp".into()),
                mime: Set("image/webp".into()),
                size_bytes: Set(size),
                purpose: Set(purpose.into()),
                uploaded_by: Set(Some(a.user.id)),
                ..Default::default()
            };
            Some(db.insert(row).await?)
        }
        None => None,
    };
    let entity = match who {
        Person::Student => {
            let q = students::Entity::update_many()
                .col_expr(students::Column::PhotoFileId, Expr::value(file))
                .filter(students::Column::Id.eq(id));
            db.update(q).await?;
            "student"
        }
        Person::Staff => {
            let q = users::Entity::update_many()
                .col_expr(users::Column::PhotoFileId, Expr::value(file))
                .filter(users::Column::Id.eq(id));
            db.update(q).await?;
            "user"
        }
    };
    if let Some(old) = &old {
        let q = files::Entity::delete_many().filter(files::Column::Id.eq(old.id));
        db.delete(q).await?;
    }
    db.audit(&a.actor, action, entity, Some(id), None, None)
        .await?;
    a.db.commit().await?;
    if let Some(old) = old {
        app.files.remove(&old.storage_key).await;
        app.files.remove(&small_key(&old.storage_key)).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Add or replace a student's photo
///
/// A JPEG, PNG or WebP of at most 5 MB. Its middle square is kept, 512 and 128 pixels wide.
#[utoipa::path(put, path = "/students/{id}/photo", tag = "photos", params(("id" = u64, Path)),
    request_body(content = ImportForm, content_type = "multipart/form-data"),
    responses((status = 204), (status = 404, body = ApiError), (status = 422, body = ApiError), (status = 503, body = ApiError)))]
pub async fn set_student_photo(
    State(app): State<App>,
    a: Auth,
    Path(id): Path<u64>,
    form: Multipart,
) -> Res<StatusCode> {
    change_photo(app, a, Person::Student, id, Some(form)).await
}

/// Remove a student's photo
#[utoipa::path(delete, path = "/students/{id}/photo", tag = "photos", params(("id" = u64, Path)),
    responses((status = 204), (status = 404, body = ApiError)))]
pub async fn remove_student_photo(
    State(app): State<App>,
    a: Auth,
    Path(id): Path<u64>,
) -> Res<StatusCode> {
    change_photo(app, a, Person::Student, id, None).await
}

/// Add or replace a staff member's photo
///
/// As for a student.
#[utoipa::path(put, path = "/staff/{user_id}/photo", tag = "photos", params(("user_id" = u64, Path)),
    request_body(content = ImportForm, content_type = "multipart/form-data"),
    responses((status = 204), (status = 403, body = ApiError), (status = 404, body = ApiError), (status = 422, body = ApiError), (status = 503, body = ApiError)))]
pub async fn set_staff_photo(
    State(app): State<App>,
    a: Auth,
    Path(user_id): Path<u64>,
    form: Multipart,
) -> Res<StatusCode> {
    change_photo(app, a, Person::Staff, user_id, Some(form)).await
}

/// Remove a staff member's photo
#[utoipa::path(delete, path = "/staff/{user_id}/photo", tag = "photos", params(("user_id" = u64, Path)),
    responses((status = 204), (status = 403, body = ApiError), (status = 404, body = ApiError)))]
pub async fn remove_staff_photo(
    State(app): State<App>,
    a: Auth,
    Path(user_id): Path<u64>,
) -> Res<StatusCode> {
    change_photo(app, a, Person::Staff, user_id, None).await
}

// ── Showing ─────────────────────────────────────────────────────────────────

/// A browser that names what it has gets a 304, and storage is not asked.
pub(crate) async fn served(files: &Files, h: &HeaderMap, key: &str) -> Res<Response> {
    let etag = format!("\"{}\"", key.rsplit('/').next().unwrap_or(key));
    let has = h
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .any(|t| t.trim().trim_start_matches("W/") == etag)
        });
    // The browser may keep it, but asks every time, so that the next person on a shared computer
    // never gets it out of the cache
    let headers = [
        (header::ETAG, etag),
        (header::CACHE_CONTROL, "private, no-cache".to_string()),
        (header::VARY, "Authorization".to_string()),
    ];
    if has {
        return Ok((StatusCode::NOT_MODIFIED, headers).into_response());
    }
    let bytes = files.get(key).await?;
    let kind = [(header::CONTENT_TYPE, "image/webp")];
    Ok((headers, kind, bytes).into_response())
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum PhotoSize {
    Small,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct PhotoQuery {
    /// small: 128 pixels, for lists. Without it 512.
    #[param(inline)]
    size: Option<PhotoSize>,
    /// The `photo` of the person, so that a new one has a new address. Not checked
    #[allow(dead_code)]
    v: Option<u64>,
}

/// Call only when the asker may see this photo.
async fn send_photo(
    app: App,
    db: SchoolDb,
    file: Option<u64>,
    q: PhotoQuery,
    h: HeaderMap,
) -> Res<Response> {
    let file = files::Entity::find_by_id(file.ok_or(NOT_FOUND)?);
    let mut key = db.one(file).await?.ok_or(NOT_FOUND)?.storage_key;
    // The database connection goes back before storage is asked, which may be slow
    db.commit().await?;
    if q.size.is_some() {
        key = small_key(&key);
    }
    served(&app.files, &h, &key).await
}

/// A student's photo
///
/// For whoever sees the student (`SEE_STUDENTS`, a teacher only for the own sections), the
/// student's parents and the student. 404 for everybody else.
#[utoipa::path(get, path = "/students/{id}/photo", tag = "photos", params(("id" = u64, Path), PhotoQuery),
    responses((status = 200, body = Vec<u8>, content_type = "image/webp"), (status = 304),
        (status = 404, body = ApiError), (status = 503, body = ApiError)))]
pub async fn student_photo(
    State(app): State<App>,
    a: Auth,
    Path(id): Path<u64>,
    Query(q): Query<PhotoQuery>,
    h: HeaderMap,
) -> Res<Response> {
    let db = &a.db;
    let mine = students::Entity::find_by_id(id).filter(my_students(&a).await?);
    let s = match db.one(mine).await? {
        Some(s) => s,
        None => {
            let s = db
                .one(students::Entity::find_by_id(id))
                .await?
                .ok_or(NOT_FOUND)?;
            let year = current_year(db).await?.id;
            let section = enrolment(db, year, id).await?.map(|e| e.section_id);
            let covers = a.sections(Permission::SeeStudents, year).await?;
            if !covers.has(section) {
                return Err(NOT_FOUND);
            }
            s
        }
    };
    send_photo(app, a.db, s.photo_file_id, q, h).await
}

/// A staff member's photo
///
/// For the person, and whoever sees the staff (`SEE_STAFF`). Never for a student login. 404 for
/// everybody else.
#[utoipa::path(get, path = "/staff/{user_id}/photo", tag = "photos", params(("user_id" = u64, Path), PhotoQuery),
    responses((status = 200, body = Vec<u8>, content_type = "image/webp"), (status = 304),
        (status = 404, body = ApiError), (status = 503, body = ApiError)))]
pub async fn staff_photo(
    State(app): State<App>,
    a: Auth,
    Path(user_id): Path<u64>,
    Query(q): Query<PhotoQuery>,
    h: HeaderMap,
) -> Res<Response> {
    let own = a.user.id == user_id;
    let sees = a.rights.has(Permission::SeeStaff);
    if a.roles.contains(&Role::Student) || !(own || sees) {
        return Err(NOT_FOUND);
    }
    if !is_staff(&roles_of(&a.db, user_id).await?) {
        return Err(NOT_FOUND);
    }
    let user = a.db.one(users::Entity::find_by_id(user_id)).await?;
    let file = user.and_then(|u| u.photo_file_id);
    send_photo(app, a.db, file, q, h).await
}

// ── PDF ─────────────────────────────────────────────────────────────────────

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct PdfQuery {
    /// en or hi. Without it en
    #[param(inline)]
    pub(crate) lang: Option<Lang>,
}

/// `name`: a plain name of our own, such as report-card.pdf
pub(crate) fn pdf_answer(bytes: Vec<u8>, name: &'static str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "application/pdf".to_string()),
        (
            header::CONTENT_DISPOSITION,
            format!("inline; filename=\"{name}\""),
        ),
        // Marks and money: never kept by a browser or a proxy
        (header::CACHE_CONTROL, "private, no-store".to_string()),
    ];
    (headers, bytes).into_response()
}

/// The PDF of a published card, made while no database connection is held.
async fn card_pdf(
    app: &App,
    a: Auth,
    card: crate::report_cards::Card,
    lang: Lang,
) -> Res<Response> {
    let logo = a.db.one(school_logos::Entity::find()).await?.map(|l| l.png);
    let (_, bytes) = a
        .away(
            app,
            async move { pdf::report_card(&card, lang, logo).await },
        )
        .await?;
    Ok(pdf_answer(bytes, "report-card.pdf"))
}

/// One published version of a report card, as a PDF
///
/// For whoever may see it with `GET /report-cards/{id}`. 404 for everybody else.
#[utoipa::path(get, path = "/report-cards/{id}/pdf", tag = "report cards", params(("id" = u64, Path), PdfQuery),
    responses((status = 200, body = Vec<u8>, content_type = "application/pdf"), (status = 404, body = ApiError)))]
pub async fn card_pdf_of_staff(
    State(app): State<App>,
    a: Auth,
    Path(id): Path<u64>,
    Query(q): Query<PdfQuery>,
) -> Res<Response> {
    let card = card_and_access(&a, id, false).await?;
    card_pdf(&app, a, card, q.lang.unwrap_or(Lang::En)).await
}

#[derive(Serialize, ToSchema)]
pub struct PdfLink {
    /// Opens the PDF once, within five minutes, without the login: for the phone's browser.
    /// Starts with /api/v1
    pub path: String,
}

pub(crate) const LINK_LIFE: i64 = 5;

/// A one-time link to the PDF of my child's report card, or my own
///
/// For the same card as `GET /me/report-cards/{id}`: only its latest version. 404 for any other.
#[utoipa::path(post, path = "/me/report-cards/{id}/pdf-link", tag = "report cards", params(("id" = u64, Path), PdfQuery),
    responses((status = 200, body = PdfLink), (status = 404, body = ApiError)))]
pub async fn my_card_pdf_link(
    a: Auth,
    Path(id): Path<u64>,
    Query(q): Query<PdfQuery>,
) -> Res<Json<PdfLink>> {
    card_and_access(&a, id, true).await?;
    let lang = q.lang.unwrap_or(Lang::En);
    crate::documents::new_link(a, crate::documents::LinkTo::ReportCard(id), lang).await
}

/// A PDF, by a one-time link
///
/// Works once, within five minutes of `POST /me/report-cards/{id}/pdf-link`,
/// `POST /me/fee-receipts/{id}/pdf-link` or `POST /me/certificates/{id}/pdf-link`. 404 after that,
/// and for a link that never was.
#[utoipa::path(get, path = "/pdf/{token}", tag = "report cards", security(()), params(("token" = String, Path)),
    responses((status = 200, body = Vec<u8>, content_type = "application/pdf"), (status = 404, body = ApiError)))]
pub async fn pdf_by_link(State(app): State<App>, Path(token): Path<String>) -> Res<Response> {
    use pdf_links::Column as L;
    // Its letters are those of `random_token`; anything else was never made here
    if token.len() > 64
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(NOT_FOUND);
    }
    let hash = sha256(&token);
    let db = app.db.school_of_pdf_link(&hash).await?.ok_or(NOT_FOUND)?;
    let q = pdf_links::Entity::find()
        .filter(L::TokenHash.eq(hash))
        .lock_exclusive();
    let link = db.one(q).await?.ok_or(NOT_FOUND)?;
    if link.used_at.is_some() || link.expires_at < Utc::now() {
        return Err(NOT_FOUND);
    }
    let q = pdf_links::Entity::update_many()
        .col_expr(L::UsedAt, Expr::value(Utc::now()))
        .filter(L::Id.eq(link.id));
    db.update(q).await?;
    let lang = Lang::of(&link.lang).unwrap_or(Lang::En);
    let Some(card) = link.report_card_id else {
        // A receipt or a certificate
        let made = crate::documents::by_link(&db, &link, lang).await?;
        let made = made.ok_or(NOT_FOUND)?;
        db.commit().await?;
        return made.pdf().await;
    };
    let stored = db
        .one(report_cards::Entity::find_by_id(card))
        .await?
        .ok_or(NOT_FOUND)?;
    // Asked again: the login may have been blocked, the parent separated or a correction published since
    if !crate::report_cards::still_theirs(&db, link.user_id, &stored).await? {
        return Err(NOT_FOUND);
    }
    let card = crate::report_cards::card_of(&stored)?;
    let logo = db.one(school_logos::Entity::find()).await?.map(|l| l.png);
    // Used up before the PDF is made: a second open of the same link gets nothing
    db.commit().await?;
    Ok(pdf_answer(
        pdf::report_card(&card, lang, logo).await?,
        "report-card.pdf",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(production: bool, set: &[(&str, &str)]) -> Result<Storage, String> {
        Storage::read(production, |k| {
            set.iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        })
    }

    #[test]
    fn storage_settings_are_all_or_nothing() {
        let all = [
            ("S3_BUCKET", "b"),
            ("S3_REGION", "r"),
            ("S3_ACCESS_KEY_ID", "i"),
            ("S3_SECRET_ACCESS_KEY", "s"),
        ];
        assert!(matches!(read(true, &all), Ok(Storage::S3 { .. })));
        for (i, (missing, _)) in all.iter().enumerate() {
            for empty in [false, true] {
                let mut set = all.to_vec();
                if empty {
                    set[i].1 = "";
                } else {
                    set.remove(i);
                }
                for production in [false, true] {
                    let said = read(production, &set).err().unwrap();
                    assert!(said.starts_with(missing), "{said}");
                }
            }
        }
        // Nothing set: a folder, but never in production
        let empty = [("S3_BUCKET", ""), ("S3_ENDPOINT", " ")];
        let dir = |set: &[(&str, &str)]| match read(false, set) {
            Ok(Storage::Folder(dir)) => dir,
            _ => panic!("not a folder"),
        };
        assert_eq!(dir(&empty), PathBuf::from(".data/files"));
        assert_eq!(dir(&[("FILES_DIR", "/x")]), PathBuf::from("/x"));
        match read(true, &empty) {
            Ok(Storage::Missing(why)) => assert!(why.starts_with("S3_BUCKET")),
            _ => panic!("production needs S3"),
        }
        // An endpoint alone is half a setting too, and plain http is for development only
        assert!(read(false, &[("S3_ENDPOINT", "http://localhost:9000")]).is_err());
        let mut plain = all.to_vec();
        plain.push(("S3_ENDPOINT", "http://localhost:9000"));
        assert!(read(false, &plain).is_ok());
        assert!(read(true, &plain).is_err());
    }
}
