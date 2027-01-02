pub mod admissions;
pub mod attendance;
pub mod auth;
pub mod billing;
pub mod bus;
pub mod bus_stops;
pub mod byhand;
pub mod calendar;
pub mod certificates;
pub mod class_page;
pub mod class_subjects;
pub mod class_tests;
pub mod codes;
pub mod crypto;
pub mod db;
pub mod documents;
pub mod error;
pub mod events;
pub mod fee_desk;
pub mod fee_rules;
pub mod fees;
pub mod files;
pub mod gradebook;
pub mod homework;
pub mod import;
pub mod library;
mod limits;
pub mod look;
pub mod models;
pub mod modules;
pub mod new_year;
pub mod notify;
pub mod numbers;
pub mod open_as;
pub mod parents;
pub mod pay;
pub mod payroll;
mod payroll_month;
pub mod payroll_rules;
pub mod pdf;
pub mod people;
pub mod ptm;
pub mod report_cards;
pub mod requests;
pub mod rights;
pub mod salaries;
pub mod seed;
pub mod setup;
pub mod staff;
pub mod staff_attendance;
pub mod staff_leave;
pub mod student_leave;
pub mod substitutes;
pub mod superadmin;
pub mod syllabus;
pub mod timetable;
pub mod todo;

use auth::{Allowed, BeforePasswordChange, Need};
use axum::{
    Extension, Router,
    extract::DefaultBodyLimit,
    http::{HeaderName, HeaderValue, header},
    middleware::from_fn,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use models::Role;
use modules::{InModule, Module};
use rights::Permission::{self, *};
use std::sync::Arc;
use tower_http::set_header::SetResponseHeaderLayer;
use utoipa::openapi::security::{Http, HttpAuthScheme, SecurityRequirement, SecurityScheme};
use utoipa_axum::{
    router::{OpenApiRouter, UtoipaMethodRouter, UtoipaMethodRouterExt as _},
    routes,
};

pub struct Settings {
    pub db: db::Db,
    pub jwt_secret: String,
    /// Opens the columns ending in `_enc` and finds the students' codes. Losing it means setting
    /// two-step login up again and giving every student a new code.
    pub data_key: [u8; 32],
    pub production: bool,
    pub trust_proxy: bool,
    /// See `auth::WRONG_CODES_ALL`. Another number only in tests
    pub wrong_codes_all: u64,
    /// Where photos are kept, see `files.rs`
    pub files: files::Files,
}
pub type App = Arc<Settings>;

const CONNECTIONS: u32 = 20;

impl Settings {
    /// Refuses to start on a missing or weak setting instead of running unsafely.
    pub async fn from_env() -> Result<Self, String> {
        let get =
            |k: &str| std::env::var(k).map_err(|_| format!("{k} is not set, see .env.example"));
        let production = match get("APP_ENV")?.as_str() {
            "production" => true,
            "development" => false,
            _ => return Err("APP_ENV must be development or production".into()),
        };
        let jwt_secret = get("JWT_SECRET")?;
        if jwt_secret.len() < 32 {
            return Err("JWT_SECRET needs at least 32 characters".into());
        }
        let data_key = STANDARD
            .decode(get("DATA_KEY")?)
            .ok()
            .and_then(|k| k.try_into().ok())
            .ok_or("DATA_KEY must be 32 bytes in base64: openssl rand -base64 32")?;
        let storage = files::Storage::read(production, |k| std::env::var(k).ok())?;
        let files = files::Files::open(storage)?;
        let db = db::Db::connect(&get("DATABASE_URL")?, CONNECTIONS)
            .await
            .map_err(|e| format!("database: {e}"))?;
        Ok(Self {
            db,
            jwt_secret,
            data_key,
            production,
            trust_proxy: std::env::var("TRUST_PROXY").is_ok_and(|v| v == "1"),
            wrong_codes_all: auth::WRONG_CODES_ALL,
            files,
        })
    }
}

/// These routes, for those who have one of these permissions.
fn with(any: &'static [Permission], routes: OpenApiRouter<App>) -> OpenApiRouter<App> {
    routes.layer(Extension(Allowed(Need::OneOf(any))))
}

/// These routes belong to a module: `module_off` while the school does not have it.
fn part_of(module: Module, routes: OpenApiRouter<App>) -> OpenApiRouter<App> {
    in_module(module, None, false, routes)
}

/// The same for routes that need two parts. They answer only while the school has both.
fn part_of_both(module: Module, also: Module, routes: OpenApiRouter<App>) -> OpenApiRouter<App> {
    in_module(module, Some(also), false, routes)
}

/// The same for routes that only show: they also answer when the module went off and left
/// something behind. The handler sees that in `Auth::looking_back`.
fn past_of(module: Module, routes: OpenApiRouter<App>) -> OpenApiRouter<App> {
    in_module(module, None, true, routes)
}

fn in_module(
    module: Module,
    also: Option<Module>,
    look_back: bool,
    routes: OpenApiRouter<App>,
) -> OpenApiRouter<App> {
    // With a group a route would stay open when its own part is off
    assert!(!module.is_group(), "a route belongs to a part");
    routes.layer(Extension(InModule {
        module,
        also,
        look_back,
    }))
}

/// A route that takes a file. It has its own limits, which look at `Allowed` too.
fn file(any: &'static [Permission], route: UtoipaMethodRouter<App>) -> OpenApiRouter<App> {
    let route = route.layer(DefaultBodyLimit::max(import::MAX_FILE));
    with(
        any,
        OpenApiRouter::new()
            .routes(route)
            .layer(from_fn(limits::files)),
    )
}

/// The routes of the gradebook. Functions of their own: a debug build keeps all of `api` on the stack,
/// and its tests run on a small one. Each group here takes its stack only while it is built.
#[inline(never)]
fn gradebook_routes() -> OpenApiRouter<App> {
    OpenApiRouter::new()
        .merge(marks_seen())
        .merge(marks_entered())
        .merge(exams_set_up())
}

#[inline(never)]
fn marks_seen() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    with(
        &[SeeMarks],
        past_of(
            Module::Exams,
            new()
                .routes(routes!(gradebook::list_gradebooks))
                .routes(routes!(gradebook::get_gradebook))
                .routes(routes!(gradebook::section_sheets))
                .routes(routes!(gradebook::get_sheet)),
        ),
    )
}

#[inline(never)]
fn marks_entered() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let save = with(
        &[EnterMarks, CorrectMarks],
        part_of(Module::Exams, new().routes(routes!(gradebook::save_sheet))),
    );
    let state = with(
        &[EnterMarks, LockMarks],
        part_of(
            Module::Exams,
            new().routes(routes!(gradebook::set_sheet_state)),
        ),
    );
    let template = with(
        &[EnterMarks],
        part_of(Module::Exams, new().routes(routes!(import::marks_template))),
    );
    save.merge(state).merge(template)
}

#[inline(never)]
fn exams_set_up() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    with(
        &[ManageExams],
        part_of(
            Module::Exams,
            new()
                .routes(routes!(gradebook::list_scales, gradebook::add_scale))
                .routes(routes!(gradebook::change_scale))
                .routes(routes!(gradebook::set_gradebook))
                .routes(routes!(gradebook::add_exam))
                .routes(routes!(gradebook::change_exam, gradebook::delete_exam))
                .routes(routes!(gradebook::set_exam_subjects))
                .routes(routes!(gradebook::set_date_sheet)),
        ),
    )
}

/// Report cards and class tests, in functions of their own as the gradebook.
#[inline(never)]
fn results_routes() -> OpenApiRouter<App> {
    OpenApiRouter::new()
        .merge(report_cards_of_staff())
        .merge(class_tests_of_staff())
}

#[inline(never)]
fn report_cards_of_staff() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    // The class teacher and who publishes: the handlers ask for the section
    let seen = with(
        &[SeeMarks, WriteRemarks, PublishReportCards],
        past_of(
            Module::Exams,
            new()
                .routes(routes!(report_cards::section_cards))
                .routes(routes!(report_cards::one_card)),
        ),
    );
    let remarks = with(
        &[WriteRemarks],
        part_of(
            Module::Exams,
            new().routes(routes!(report_cards::set_remarks)),
        ),
    );
    let publish = with(
        &[PublishReportCards],
        part_of(Module::Exams, new().routes(routes!(report_cards::publish))),
    );
    seen.merge(remarks).merge(publish)
}

#[inline(never)]
fn class_tests_of_staff() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let seen = with(
        &[SeeMarks],
        part_of(
            Module::Exams,
            new()
                .routes(routes!(class_tests::section_tests))
                .routes(routes!(class_tests::one_test)),
        ),
    );
    let entered = with(
        &[EnterMarks],
        part_of(
            Module::Exams,
            new()
                .routes(routes!(class_tests::plan))
                .routes(routes!(class_tests::save_marks))
                .routes(routes!(class_tests::share))
                .routes(routes!(class_tests::take_back)),
        ),
    );
    seen.merge(entered)
}

/// What families read of results: only what is published or shared, of their own child.
#[inline(never)]
fn results_of_families() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    past_of(
        Module::Exams,
        new()
            .routes(routes!(report_cards::my_cards))
            .routes(routes!(report_cards::my_card))
            .routes(routes!(report_cards::my_date_sheet)),
    )
    .merge(part_of(
        Module::Exams,
        new().routes(routes!(class_tests::my_tests)),
    ))
    .layer(Extension(Allowed(Need::Anyone)))
}

/// Photos and PDFs (`files.rs`), in a function of their own as the gradebook. The uploads are in
/// `photo_uploads`, with the limits of a file.
#[inline(never)]
fn files_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    // Whose photo: decided in the handler
    let photos = new()
        .routes(routes!(files::student_photo))
        .routes(routes!(files::staff_photo))
        .layer(Extension(Allowed(Need::Anyone)));
    let removed = with(
        &[ChangeStudents],
        new().routes(routes!(files::remove_student_photo)),
    )
    .merge(with(
        &[ChangeStaff],
        new().routes(routes!(files::remove_staff_photo)),
    ));
    let staff_pdf = with(
        &[SeeMarks, WriteRemarks, PublishReportCards],
        past_of(
            Module::Exams,
            new().routes(routes!(files::card_pdf_of_staff)),
        ),
    );
    let family_pdf = past_of(
        Module::Exams,
        new().routes(routes!(files::my_card_pdf_link)),
    )
    .layer(Extension(Allowed(Need::Anyone)));
    // Before login: the link itself is the key
    let by_link = new().routes(routes!(files::pdf_by_link));
    photos
        .merge(removed)
        .merge(staff_pdf)
        .merge(family_pdf)
        .merge(by_link)
}

#[inline(never)]
fn photo_uploads() -> OpenApiRouter<App> {
    file(&[ChangeStudents], routes!(files::set_student_photo))
        .merge(file(&[ChangeStaff], routes!(files::set_staff_photo)))
}

/// Fees records and the fee desk, in functions of their own as the gradebook. Receipt pages belong to
/// FeeReceipts too; families read only their own children, and a student's login is never let in.
#[inline(never)]
fn fees_routes() -> OpenApiRouter<App> {
    OpenApiRouter::new()
        .merge(fees_seen())
        .merge(fees_set_up())
        .merge(fee_desk_routes())
        .merge(fees_of_families())
}

#[inline(never)]
fn fees_seen() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let seen = past_of(
        Module::FeeRecords,
        new()
            .routes(routes!(fees::list_fee_heads))
            .routes(routes!(fees::list_class_fees))
            .routes(routes!(fees::list_takers))
            .routes(routes!(fees::list_dues))
            .routes(routes!(fees::fee_summary))
            .routes(routes!(fees::student_fees))
            .routes(routes!(fee_desk::day_payments)),
    );
    let receipt = part_of_both(
        Module::FeeReceipts,
        Module::FeeRecords,
        new().routes(routes!(fee_desk::get_receipt)),
    );
    with(&[SeeFees], seen.merge(receipt))
}

#[inline(never)]
fn fees_set_up() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    with(
        &[ManageFees],
        part_of(
            Module::FeeRecords,
            new()
                .routes(routes!(fees::add_fee_head))
                .routes(routes!(fees::change_fee_head))
                .routes(routes!(fees::set_class_fee))
                .routes(routes!(fees::delete_class_fee))
                .routes(routes!(fees::set_takers))
                .routes(routes!(fees::make_dues))
                .routes(routes!(fees::add_concession))
                .routes(routes!(fees::end_concession))
                .routes(routes!(fee_desk::reverse_payment)),
        ),
    )
}

#[inline(never)]
fn fee_desk_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    with(
        &[CollectFees],
        part_of(
            Module::FeeRecords,
            new()
                .routes(routes!(fee_desk::take_payment))
                .routes(routes!(fee_desk::remind)),
        ),
    )
}

#[inline(never)]
fn fees_of_families() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    part_of(Module::FeeRecords, new().routes(routes!(fees::my_fees)))
        .merge(part_of_both(
            Module::FeeReceipts,
            Module::FeeRecords,
            new().routes(routes!(fee_desk::my_receipt)),
        ))
        .layer(Extension(Allowed(Need::NotAStudent)))
}

/// Bus stops, who got on, and the message that the bus is near. Each needs the live bus too.
#[inline(never)]
fn bus_stop_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let both = |routes| part_of_both(Module::BusStops, Module::Buses, routes);
    let office = with(
        &[ChangeBuses],
        both(new().routes(routes!(bus_stops::set_stops))),
    );
    let driver = both(new().routes(routes!(bus_stops::board)))
        .layer(Extension(Allowed(Need::Role(Role::Driver))));
    let parents = both(new().routes(routes!(bus_stops::set_alert)))
        .layer(Extension(Allowed(Need::Role(Role::Parent))));
    office.merge(driver).merge(parents)
}

/// The family desk: parents' requests, certificates and the TC, in functions of their own as the gradebook.
/// Families read what they have also while a part is off; they write only while it is on.
#[inline(never)]
fn family_desk_routes() -> OpenApiRouter<App> {
    OpenApiRouter::new()
        .merge(requests_of_families())
        .merge(certificates_of_families())
        .merge(requests_of_office())
        .merge(certificates_of_office())
}

/// Gaps of the last round (wave 3, stream S9): copying a gradebook's set-up, and fee receipts and
/// certificates as PDFs (`documents.rs`; the one-time link opens with `files::pdf_by_link`).
#[inline(never)]
fn gaps_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let copy = with(
        &[ManageExams],
        part_of(
            Module::Exams,
            new()
                .routes(routes!(gradebook::copy_sources))
                .routes(routes!(gradebook::copy_gradebook)),
        ),
    );
    let receipt = with(
        &[SeeFees],
        part_of_both(
            Module::FeeReceipts,
            Module::FeeRecords,
            new().routes(routes!(documents::receipt_pdf)),
        ),
    );
    let family_receipt = part_of_both(
        Module::FeeReceipts,
        Module::FeeRecords,
        new().routes(routes!(documents::my_receipt_pdf_link)),
    )
    .layer(Extension(Allowed(Need::NotAStudent)));
    let certificate = with(
        &[IssueCertificates],
        past_of(
            Module::Certificates,
            new().routes(routes!(documents::certificate_pdf)),
        ),
    );
    let family_certificate = past_of(
        Module::Certificates,
        new().routes(routes!(documents::my_certificate_pdf_link)),
    )
    .layer(Extension(Allowed(Need::Role(Role::Parent))));
    copy.merge(receipt)
        .merge(family_receipt)
        .merge(certificate)
        .merge(family_certificate)
}

#[inline(never)]
fn requests_of_families() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    past_of(Module::Requests, new().routes(routes!(requests::mine)))
        .merge(part_of(
            Module::Requests,
            new()
                .routes(routes!(requests::write))
                .routes(routes!(requests::write_again))
                .routes(routes!(requests::close_mine)),
        ))
        .layer(Extension(Allowed(Need::Role(Role::Parent))))
}

#[inline(never)]
fn certificates_of_families() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    past_of(
        Module::Certificates,
        new().routes(routes!(certificates::mine)),
    )
    .merge(part_of(
        Module::Certificates,
        new()
            .routes(routes!(certificates::ask))
            .routes(routes!(certificates::take_back)),
    ))
    .layer(Extension(Allowed(Need::Role(Role::Parent))))
}

#[inline(never)]
fn requests_of_office() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let seen = with(
        &[SeeRequests],
        past_of(
            Module::Requests,
            new()
                .routes(routes!(requests::list))
                .routes(routes!(requests::one)),
        ),
    );
    let answered = with(
        &[AnswerRequests],
        part_of(
            Module::Requests,
            new()
                .routes(routes!(requests::answer))
                .routes(routes!(requests::set_request_status)),
        ),
    );
    seen.merge(answered)
}

#[inline(never)]
fn certificates_of_office() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let seen = with(
        &[IssueCertificates],
        past_of(
            Module::Certificates,
            new()
                .routes(routes!(certificates::list))
                .routes(routes!(certificates::one)),
        ),
    );
    let issued = with(
        &[IssueCertificates],
        part_of(
            Module::Certificates,
            new()
                .routes(routes!(certificates::make))
                .routes(routes!(certificates::issue))
                .routes(routes!(certificates::refuse)),
        ),
    );
    seen.merge(issued)
}

/// Admissions, in a function of its own as the gradebook. The list also shows while the part is off;
/// the steps are of the parts Enquiries, AdmissionForms and Enrolment. Admitting asks for
/// `ChangeStudents` too, in `admissions.rs`.
#[inline(never)]
fn admissions_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let seen = past_of(Module::Enquiries, new().routes(routes!(admissions::list)));
    let asked = part_of(
        Module::Enquiries,
        new()
            .routes(routes!(admissions::add))
            .routes(routes!(admissions::change))
            .routes(routes!(admissions::step)),
    );
    let form = part_of_both(
        Module::AdmissionForms,
        Module::Enquiries,
        new().routes(routes!(admissions::form)),
    );
    let admit = part_of_both(
        Module::Enrolment,
        Module::Enquiries,
        new()
            .routes(routes!(admissions::next_number))
            .routes(routes!(admissions::admit)),
    );
    with(
        &[ManageAdmissions],
        seen.merge(asked).merge(form).merge(admit),
    )
}

/// The six steps to the next school year, in a function of their own as the gradebook.
#[inline(never)]
fn new_year_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    with(
        &[ManageYear],
        new()
            .routes(routes!(new_year::steps))
            .routes(routes!(new_year::do_step)),
    )
}

/// The syllabus of a class: the office changes it, staff of the class and families read it.
#[inline(never)]
fn syllabus_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let staff = past_of(Module::Study, new().routes(routes!(syllabus::of_class)))
        .layer(Extension(Allowed(Need::Staff)));
    let change = with(
        &[ChangeSyllabus],
        part_of(Module::Study, new().routes(routes!(syllabus::set_chapters))),
    );
    let families = past_of(Module::Study, new().routes(routes!(syllabus::mine)))
        .layer(Extension(Allowed(Need::Anyone)));
    staff.merge(change).merge(families)
}

/// Parent-teacher meetings: staff who see them or set them up, and families who book a time.
#[inline(never)]
fn ptm_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let seen = with(
        &[SeePtm, SetupPtm],
        past_of(
            Module::Ptm,
            new()
                .routes(routes!(ptm::overview))
                .routes(routes!(ptm::one)),
        ),
    );
    let set = with(
        &[SetupPtm],
        part_of(
            Module::Ptm,
            new()
                .routes(routes!(ptm::set_mode))
                .routes(routes!(ptm::set_up))
                .routes(routes!(ptm::cancel)),
        ),
    );
    let families = past_of(Module::Ptm, new().routes(routes!(ptm::mine)))
        .merge(part_of(
            Module::Ptm,
            new()
                .routes(routes!(ptm::book))
                .routes(routes!(ptm::take_back)),
        ))
        .layer(Extension(Allowed(Need::Role(Role::Parent))));
    seen.merge(set).merge(families)
}

/// Events of the calendar and their photos. Everybody looks, as on the calendar, and `events.rs` decides
/// which events each sees; the office adds, orders and removes photos. The upload is in `event_uploads`.
#[inline(never)]
fn events_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    // With the part off, the office still looks and removes what is left, as when a parent asks
    let seen = new()
        .routes(routes!(events::list_events))
        .routes(routes!(events::event_album))
        .routes(routes!(events::photo_of_event))
        .layer(Extension(Allowed(Need::Anyone)));
    let removed = with(
        &[ChangeEvents],
        new().routes(routes!(events::remove_event_photo)),
    );
    let ordered = with(
        &[ChangeEvents],
        new().routes(routes!(events::order_event_photos)),
    );
    past_of(Module::Events, seen.merge(removed)).merge(part_of(Module::Events, ordered))
}

#[inline(never)]
fn event_uploads() -> OpenApiRouter<App> {
    part_of(
        Module::Events,
        file(&[ChangeEvents], routes!(events::add_event_photo)),
    )
}

/// Vidya's own bill: the platform owner's routes, guarded by `SuperAuth` in each handler, and the page of
/// the school, which only reads its own.
#[inline(never)]
fn billing_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let owner = new()
        .routes(routes!(billing::billing))
        .routes(routes!(billing::make_bills))
        .routes(routes!(billing::set_school_price))
        .routes(routes!(billing::send_bill))
        .routes(routes!(billing::mark_bill_paid));
    owner.merge(with(&[SeeSchool], new().routes(routes!(billing::my_bills))))
}

#[inline(never)]
fn library_routes() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let catalog = with(
        &[SeeLibrary],
        new()
            .routes(routes!(library::library_catalog))
            .routes(routes!(library::library_history)),
    );
    let circulation = with(
        &[ManageLibrary],
        new()
            .routes(routes!(library::add_library_copy))
            .routes(routes!(library::edit_library_copy))
            .routes(routes!(library::issue_library_copy))
            .routes(routes!(library::return_library_copy)),
    );
    let family = new()
        .routes(routes!(library::my_library_loans))
        .layer(Extension(Allowed(Need::Anyone)));
    part_of(Module::Library, catalog.merge(circulation).merge(family))
}

/// Every route, who may use it, and its module when it has one. A school route without `Allowed` answers 500, never data.
fn api() -> OpenApiRouter<App> {
    let new = OpenApiRouter::new;
    let first = new()
        .routes(routes!(auth::me))
        .routes(routes!(auth::logout_all))
        .layer(Extension(Allowed(Need::Anyone)))
        .layer(Extension(BeforePasswordChange));
    let own_password = new()
        .routes(routes!(auth::change_password))
        .layer(Extension(Allowed(Need::NotAStudent)))
        .layer(Extension(BeforePasswordChange));
    let everyone = new()
        .routes(routes!(notify::inbox))
        .routes(routes!(notify::seen))
        .merge(part_of(
            Module::Attendance,
            new()
                .routes(routes!(attendance::my_month))
                .routes(routes!(student_leave::mine)),
        ))
        .merge(part_of(
            Module::Calendar,
            new().routes(routes!(calendar::get_calendar)),
        ))
        .merge(part_of(
            Module::Timetable,
            new().routes(routes!(timetable::my_timetable)),
        ))
        .merge(part_of(
            Module::Assignments,
            new()
                .routes(routes!(homework::my_homework))
                .routes(routes!(homework::photos::my_photo))
                .routes(routes!(homework::mark_seen))
                .routes(routes!(homework::say_done)),
        ))
        .layer(Extension(Allowed(Need::Anyone)));
    // A student has no password, and shows no bus: a code can be read by others
    let not_students = new()
        .routes(routes!(auth::two_step_setup))
        .routes(routes!(auth::two_step))
        .merge(part_of(Module::Buses, new().routes(routes!(bus::my_trips))))
        .layer(Extension(Allowed(Need::NotAStudent)));
    // Only a parent asks for leave of a child, and takes it back
    let parents = part_of(
        Module::Attendance,
        new()
            .routes(routes!(student_leave::ask))
            .routes(routes!(student_leave::take_back)),
    )
    .layer(Extension(Allowed(Need::Role(Role::Parent))));
    let driver = new()
        // Of no module: it only forgets the place, and a driver on the road must be able to end it
        .routes(routes!(bus::stop))
        .merge(part_of(
            Module::Buses,
            new()
                .routes(routes!(bus::my_reminders))
                .routes(routes!(bus::start))
                .routes(routes!(bus::place)),
        ))
        .layer(Extension(Allowed(Need::Role(Role::Driver))));
    let staff = part_of(
        Module::StaffAttendance,
        new().routes(routes!(staff_attendance::my_days)),
    )
    .merge(part_of(
        Module::StaffLeave,
        new()
            .routes(routes!(staff_leave::my_leaves, staff_leave::ask))
            .routes(routes!(staff_leave::cancel_mine))
            .routes(routes!(staff_leave::list_types)),
    ))
    .merge(past_of(
        Module::Payroll,
        new()
            .routes(routes!(payroll::my_payslips))
            .routes(routes!(payroll::my_payslip)),
    ))
    // Of no module: each part of a class asks for its own
    .merge(
        new()
            .routes(routes!(class_page::my_classes))
            .routes(routes!(class_page::activity)),
    )
    .layer(Extension(Allowed(Need::Staff)));
    let groups = [
        with(&[OpenAs], new().routes(routes!(open_as::start))),
        new()
            .routes(routes!(open_as::stop))
            .layer(Extension(Allowed(Need::Staff))),
        new()
            .routes(routes!(open_as::sessions))
            .layer(Extension(Allowed(Need::ReviewOpenAs))),
        with(
            &[SeeStudents],
            new()
                .routes(routes!(people::list_students))
                .routes(routes!(byhand::get_student)),
        ),
        with(
            &[SeeStudents, SeeSchool],
            new().routes(routes!(people::list_classes)),
        ),
        with(
            &[SeeStudents],
            new().routes(routes!(class_subjects::list_student_subjects)),
        ),
        with(
            &[ChangeStudents],
            new()
                .routes(routes!(byhand::add_student))
                .routes(routes!(byhand::change_student))
                .routes(routes!(byhand::set_status))
                .routes(routes!(class_subjects::set_student_subjects))
                .routes(routes!(import::student_template)),
        ),
        with(
            &[SeeStaff],
            new()
                .routes(routes!(people::list_staff))
                .routes(routes!(byhand::get_staff)),
        ),
        with(
            &[ChangeStaff],
            new()
                .routes(routes!(byhand::add_staff))
                .routes(routes!(byhand::change_staff))
                .routes(routes!(staff::set_leaving))
                .routes(routes!(import::staff_template)),
        ),
        with(
            &[ManageLogins],
            new()
                .routes(routes!(people::set_active))
                .routes(routes!(people::reset_passwords))
                .routes(routes!(people::list_requests)),
        ),
        with(
            &[LinkParents],
            new()
                .routes(routes!(parents::list_parents, parents::add_parent))
                .routes(routes!(parents::remove_parent))
                .routes(routes!(parents::first_contact))
                .routes(routes!(parents::find_parents))
                .routes(routes!(parents::join_parents))
                .routes(routes!(parents::separate_parents)),
        ),
        with(
            &[StudentCodes],
            new()
                .routes(routes!(codes::show))
                .routes(routes!(codes::renew)),
        ),
        with(
            &[SeeAttendance],
            past_of(
                Module::Attendance,
                new()
                    .routes(routes!(attendance::day))
                    .routes(routes!(attendance::register)),
            ),
        ),
        with(
            &[MarkAttendance],
            part_of(Module::Attendance, new().routes(routes!(attendance::save))),
        ),
        with(
            &[CorrectAttendance],
            part_of(
                Module::Attendance,
                new().routes(routes!(attendance::take_back)),
            ),
        ),
        with(
            &[SeeStudentLeave],
            past_of(
                Module::Attendance,
                new().routes(routes!(student_leave::list)),
            ),
        ),
        with(
            &[DecideStudentLeave],
            part_of(
                Module::Attendance,
                new()
                    .routes(routes!(student_leave::enter))
                    .routes(routes!(student_leave::decide))
                    .routes(routes!(student_leave::cancel)),
            ),
        ),
        with(
            &[SeeStaffAttendance],
            past_of(
                Module::StaffAttendance,
                new()
                    .routes(routes!(staff_attendance::day))
                    .routes(routes!(staff_attendance::month)),
            ),
        ),
        with(
            &[MarkStaffAttendance],
            part_of(
                Module::StaffAttendance,
                new().routes(routes!(staff_attendance::save)),
            ),
        ),
        with(
            &[SeeStaffLeave],
            past_of(
                Module::StaffLeave,
                new()
                    .routes(routes!(staff_leave::list_leaves))
                    .routes(routes!(staff_leave::one_leave))
                    .routes(routes!(staff_leave::days_of_person)),
            ),
        ),
        with(
            &[DecideStaffLeave],
            part_of(
                Module::StaffLeave,
                new()
                    .routes(routes!(staff_leave::enter))
                    .routes(routes!(staff_leave::decide))
                    .routes(routes!(staff_leave::cancel))
                    .routes(routes!(staff_leave::add_type))
                    .routes(routes!(staff_leave::change_type))
                    .routes(routes!(staff_leave::set_days_of_person)),
            ),
        ),
        with(
            &[SeeTimetable],
            part_of_both(
                Module::StaffLeave,
                Module::Timetable,
                new().routes(routes!(substitutes::lessons_to_cover)),
            ),
        ),
        with(
            &[ChangeTimetable],
            part_of_both(
                Module::StaffLeave,
                Module::Timetable,
                new().routes(routes!(substitutes::set_substitute)),
            ),
        ),
        with(
            &[SeeSalaries],
            past_of(
                Module::Payroll,
                new()
                    .routes(routes!(payroll::payroll_overview))
                    .routes(routes!(payroll::get_run))
                    .routes(routes!(payroll::get_run_person))
                    .routes(routes!(salaries::get_payroll_settings))
                    .routes(routes!(salaries::get_pay)),
            ),
        ),
        with(
            &[PreparePayroll],
            part_of(
                Module::Payroll,
                new()
                    .routes(routes!(payroll::check_run))
                    .routes(routes!(payroll::uncheck_run))
                    .routes(routes!(payroll::mark_paid))
                    .routes(routes!(salaries::set_pay_details))
                    .routes(routes!(salaries::add_salary))
                    .routes(routes!(salaries::delete_salary))
                    .routes(routes!(salaries::add_extra))
                    .routes(routes!(salaries::add_extras))
                    .routes(routes!(salaries::delete_extra))
                    .routes(routes!(salaries::add_advance))
                    .routes(routes!(salaries::change_advance, salaries::delete_advance))
                    .routes(routes!(salaries::add_return))
                    .routes(routes!(salaries::delete_return))
                    .routes(routes!(salaries::add_by_hand))
                    .routes(routes!(salaries::delete_by_hand)),
            ),
        ),
        with(
            &[ApprovePayroll],
            part_of(
                Module::Payroll,
                new()
                    .routes(routes!(payroll::approve_run))
                    .routes(routes!(payroll::reopen_run))
                    .routes(routes!(salaries::set_payroll_settings)),
            ),
        ),
        with(
            &[SeeHomework],
            past_of(
                Module::Assignments,
                new()
                    .routes(routes!(homework::list))
                    .routes(routes!(homework::one))
                    .routes(routes!(homework::photos::photo)),
            ),
        ),
        with(
            &[SetHomework],
            part_of(
                Module::Assignments,
                new()
                    .routes(routes!(homework::places))
                    .routes(routes!(homework::set))
                    .routes(routes!(homework::change, homework::take_back))
                    .routes(routes!(homework::check)),
            ),
        ),
        gradebook_routes(),
        results_routes(),
        files_routes(),
        fees_routes(),
        with(
            &[ChangeCalendar],
            part_of(
                Module::Calendar,
                new()
                    .routes(routes!(calendar::add_entry))
                    .routes(routes!(calendar::change_entry, calendar::delete_entry))
                    .routes(routes!(calendar::set_days_off)),
            ),
        ),
        with(
            &[SeeTimetable],
            past_of(
                Module::Timetable,
                new()
                    .routes(routes!(timetable::overview))
                    .routes(routes!(timetable::of_section))
                    .routes(routes!(timetable::of_teacher)),
            ),
        ),
        with(
            &[ChangeTimetable],
            part_of(
                Module::Timetable,
                new()
                    .routes(routes!(timetable::save_periods))
                    .routes(routes!(timetable::save_section)),
            ),
        ),
        with(
            &[SeeSchool],
            new()
                .routes(routes!(people::dashboard))
                .routes(routes!(setup::list_years))
                .routes(routes!(setup::list_subjects))
                .routes(routes!(setup::section_teachers))
                .routes(routes!(setup::move_up_plan))
                .routes(routes!(class_subjects::list_class_subjects)),
        ),
        // The panel office: what the office still has to do
        with(&[SeeSchool], new().routes(routes!(todo::setup_checklist))),
        with(
            &[ChangeClasses],
            new()
                .routes(routes!(setup::add_class))
                .routes(routes!(setup::rename_class, setup::delete_class))
                .routes(routes!(setup::add_section))
                .routes(routes!(setup::rename_section, setup::delete_section))
                .routes(routes!(setup::add_subject))
                .routes(routes!(setup::change_subject, setup::delete_subject))
                .routes(routes!(setup::set_section_teachers))
                .routes(routes!(class_subjects::set_class_subjects)),
        ),
        with(
            &[ManageYear],
            new()
                .routes(routes!(setup::add_year))
                .routes(routes!(setup::start_year))
                .routes(routes!(setup::move_up)),
        ),
        with(
            &[SendNotifications],
            part_of(
                Module::Notices,
                new()
                    .routes(routes!(notify::send))
                    .routes(routes!(import::list_template)),
            ),
        ),
        with(
            &[SendNotifications],
            past_of(Module::Notices, new().routes(routes!(notify::list_sent))),
        ),
        with(
            &[SeeBuses],
            past_of(Module::Buses, new().routes(routes!(bus::list_trips))),
        ),
        with(
            &[ChangeBuses],
            part_of(
                Module::Buses,
                new()
                    .routes(routes!(bus::add_trip))
                    .routes(routes!(bus::change_trip)),
            ),
        ),
        with(&[SeeLog], new().routes(routes!(people::list_audit))),
        with(
            &[ChangePermissions],
            new()
                .routes(routes!(people::set_roles))
                .routes(routes!(rights::get_access))
                .routes(routes!(rights::set_role_right))
                .routes(routes!(rights::get_person))
                .routes(routes!(rights::set_person_right))
                .routes(routes!(rights::list_holders))
                .routes(routes!(modules::get_plan))
                .routes(routes!(modules::hide_module))
                .routes(routes!(look::remove_logo))
                .routes(routes!(look::set_color)),
        ),
    ];
    // Before login
    let open = OpenApiRouter::new()
        .routes(routes!(people::health))
        .routes(routes!(people::ready))
        .routes(routes!(look::logo))
        .routes(routes!(auth::login))
        .routes(routes!(auth::new_phone))
        .routes(routes!(auth::student_login))
        .routes(routes!(auth::refresh))
        .routes(routes!(auth::logout))
        .routes(routes!(auth::forgot))
        .routes(routes!(auth::super_login))
        .routes(routes!(auth::super_refresh));
    // Guarded by `SuperAuth` in each handler
    let owner = OpenApiRouter::new()
        .routes(routes!(auth::super_logout))
        .routes(routes!(superadmin::list_schools, superadmin::create_school))
        .routes(routes!(superadmin::list_admins))
        .routes(routes!(superadmin::reset_admin))
        .routes(routes!(superadmin::list_plans, superadmin::add_plan))
        .routes(routes!(superadmin::change_plan))
        .routes(routes!(superadmin::retire_plan))
        .routes(routes!(superadmin::school_plan, superadmin::move_school))
        .routes(routes!(superadmin::switch_module))
        .routes(routes!(
            payroll_rules::list_payroll_rules,
            payroll_rules::add_payroll_rule
        ))
        .routes(routes!(payroll_rules::delete_payroll_rule))
        .routes(routes!(superadmin::list_audit));
    let v1 = groups
        .into_iter()
        .fold(first, OpenApiRouter::merge)
        .merge(own_password)
        .merge(everyone)
        .merge(results_of_families())
        .merge(bus_stop_routes())
        .merge(family_desk_routes())
        .merge(library_routes())
        .merge(syllabus_routes())
        .merge(ptm_routes())
        .merge(events_routes())
        .merge(admissions_routes())
        .merge(new_year_routes())
        .merge(billing_routes())
        .merge(gaps_routes())
        .merge(not_students)
        .merge(parents)
        .merge(driver)
        .merge(staff)
        .merge(open)
        .merge(owner)
        .layer(from_fn(limits::small))
        .merge(part_of(
            Module::Notices,
            file(&[SendNotifications], routes!(import::check_recipients)),
        ))
        .merge(file(&[ChangeStudents], routes!(import::import_students)))
        .merge(file(&[ChangeStaff], routes!(import::import_staff)))
        .merge(part_of(
            Module::Exams,
            file(&[EnterMarks], routes!(import::import_marks)),
        ))
        .merge(file(&[ChangePermissions], routes!(look::set_logo)))
        .merge(part_of(
            Module::Assignments,
            file(&[SetHomework], routes!(homework::photos::set_with_photos)).merge(file(
                &[SetHomework],
                routes!(homework::photos::change_with_photos),
            )),
        ))
        .merge(photo_uploads())
        .merge(event_uploads())
        .layer(from_fn(open_as::guard));
    OpenApiRouter::new().nest("/api/v1", v1)
}

pub fn openapi() -> utoipa::openapi::OpenApi {
    let mut doc = api().into_openapi();
    doc.info.title = "Vidya API".into();
    doc.info.license = None;
    doc.components.get_or_insert_default().add_security_scheme(
        "login",
        SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
    );
    doc.security = Some(vec![SecurityRequirement::new(
        "login",
        Vec::<String>::new(),
    )]);
    doc
}

pub fn router(app: App) -> Router {
    let (mut router, _) = api().split_for_parts();
    if !app.production {
        router = router.merge(
            utoipa_swagger_ui::SwaggerUi::new("/api/docs").url("/api/openapi.json", openapi()),
        );
    }
    let set = |name: HeaderName, value: &'static str| {
        SetResponseHeaderLayer::overriding(name, HeaderValue::from_static(value))
    };
    // No CORS headers: the web panel is served from the same address, and apps do not need them
    router
        .layer(set(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(set(header::X_FRAME_OPTIONS, "DENY"))
        .layer(set(header::REFERRER_POLICY, "no-referrer"))
        // Only a logo says something else
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        // For `limits::files`, which has no other way to the settings
        .layer(Extension(app.clone()))
        .with_state(app)
}
