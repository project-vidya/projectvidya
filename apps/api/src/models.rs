//! Tables the code uses so far, matching `migrations/`. A table is added here in the phase that
//! needs it. Columns that MySQL works out itself are left out.

use crate::{
    db::{Platform, SchoolId, Table},
    modules::Module,
    pay::{Esi, ExtraKind, PartKind},
    rights::{Permission, Reach},
};
use rust_decimal::Decimal;
use sea_orm::{entity::prelude::*, sea_query::Condition};

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Role {
    SchoolAdmin,
    Principal,
    Accountant,
    Teacher,
    Driver,
    /// Works here in another way, such as a helper, a guard or a clerk
    OtherStaff,
    Parent,
    Student,
}
pub const STAFF: &[Role] = &[
    Role::SchoolAdmin,
    Role::Principal,
    Role::Accountant,
    Role::Teacher,
    Role::Driver,
    Role::OtherStaff,
];

/// How a child, or somebody who works here, was on one day
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Mark {
    Present,
    Absent,
    Late,
    HalfDay,
    /// The school knows why
    Leave,
}

/// What a save has made of a register
#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
pub enum SyncKind {
    Marked,
    /// By the office, with a reason
    Corrected,
    TakenBack,
}

/// What an entry of the school calendar says about its days
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EntryKind {
    Holiday,
    /// School on a day that would be off
    SchoolDay,
    /// Changes nothing about the day
    Event,
}

/// What the teacher found about the homework of a child. The table also knows SUBMITTED, for handing
/// work in through the app. Nothing writes that yet, and whoever reads leaves such a row out
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HomeworkCheck {
    /// Done
    Checked,
    /// To be done once more
    Redo,
    NotDone,
}

/// Which half of the day. The middle of it is worked out in `substitutes.rs`
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Half {
    First,
    Second,
}

/// What became of a leave somebody has asked for
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LeaveStatus {
    /// Nobody has decided yet
    Pending,
    Approved,
    Refused,
    /// By the person or by the office, also after it was approved
    Cancelled,
}

/// What a row of the payroll rules is about
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RuleKind {
    /// What of a salary counts as wages
    Wage,
    /// Provident fund
    Pf,
    /// State insurance
    Esi,
    /// Income tax, the new regime
    Tax,
    Gratuity,
    /// How much may be cut from a salary
    Cuts,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RunKind {
    /// Everybody in a month
    Month,
    /// The final settlement of one person who leaves
    Final,
}

/// How far a pay run is. An open one has no row, so it is never stored as OPEN
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RunStatus {
    Open,
    /// By the accountant
    Checked,
    /// By the admin: nothing in it changes any more
    Approved,
}

/// How far the sheet of one subject in one section has come.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SheetState {
    /// Its teacher fills it in
    Open,
    /// By its teacher: the class teacher checks it
    HandedIn,
    /// A mark changes only with a reason
    Locked,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PaidHow {
    Bank,
    Cash,
    Cheque,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TaxBy {
    /// Worked out from the salary
    Auto,
    /// The same amount every month
    Fixed,
}

// ── Fees (`fees.rs`, `fee_desk.rs`) ──────────────────────────────────────────

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
/// How often a fee is billed in a school year
pub enum FeeCycle {
    Monthly,
    Quarterly,
    HalfYearly,
    Yearly,
    /// Once, such as the admission fee
    OneTime,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
/// The late fee after the last day and the grace days
pub enum FineType {
    None,
    /// The same amount once
    Flat,
    /// So much for each day, up to the cap
    PerDay,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConcessionType {
    Percent,
    Flat,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PaymentKind {
    Payment,
    /// Undoes a payment that was entered by mistake: the same amount below zero
    Reversal,
    Refund,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
/// How the money came. `Online` only through the payment company, not built
pub enum PaymentMode {
    Cash,
    Cheque,
    Upi,
    Bank,
    Online,
}

macro_rules! table {
    ($scope:ident $name:ident $sql:literal { $($(#[$a:meta])* $f:ident: $t:ty),* $(,)? }) => {
        pub mod $name {
            use super::*;
            #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
            #[sea_orm(table_name = $sql)]
            pub struct Model { $($(#[$a])* pub $f: $t),* }
            #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
            pub enum Relation {}
            impl ActiveModelBehavior for ActiveModel {}
            table!(@$scope);
        }
    };
    (@school) => {
        impl Table<SchoolId> for Entity {
            fn limit(s: &SchoolId) -> Condition {
                Condition::all().add(Column::SchoolId.eq(s.get()))
            }
            fn stamp(row: &mut ActiveModel, s: &SchoolId) {
                row.school_id = sea_orm::ActiveValue::Set(s.get());
            }
        }
    };
    (@platform) => {
        impl Table<Platform> for Entity {
            fn limit(_: &Platform) -> Condition { Condition::all() }
            fn stamp(_: &mut ActiveModel, _: &Platform) {}
        }
    };
}

table!(platform schools "schools" {
    #[sea_orm(primary_key)] id: u64,
    code: String, slug: String, name: String, name_hi: Option<String>, board: String,
    address: Option<String>, district: Option<String>, status: String,
});
table!(platform super_admins "super_admins" {
    #[sea_orm(primary_key)] id: u64,
    email: String, name: String, password_hash: String,
    totp_secret_enc: Option<Vec<u8>>, totp_enabled: bool, totp_last_step: Option<u64>,
    session_epoch: u32, is_active: bool,
});
table!(platform super_refresh_tokens "super_refresh_tokens" {
    #[sea_orm(primary_key)] id: u64,
    super_admin_id: u64, family: String, token_hash: String, expires_at: DateTimeUtc,
    used_at: Option<DateTimeUtc>, revoked_at: Option<DateTimeUtc>,
});
table!(platform super_audit_logs "super_audit_logs" {
    #[sea_orm(primary_key)] id: u64,
    super_admin_id: Option<u64>, about_school_id: Option<u64>, action: String, entity: String,
    entity_id: Option<u64>, before_data: Option<Json>, after_data: Option<Json>, ip: Option<String>,
    created_at: DateTimeUtc,
});
// What a school has bought. Tables of the platform: a `SchoolDb` cannot write them, it does not
// compile. `SchoolDb::bought` reads those of its own school.
table!(platform plans "plans" {
    #[sea_orm(primary_key)] id: u64,
    name: String, max_students: Option<u32>, is_active: bool, includes_all: bool,
});
table!(platform plan_features "plan_features" {
    #[sea_orm(primary_key, auto_increment = false)] plan_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] feature: Module,
});
table!(platform subscriptions "subscriptions" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    plan_id: u64, status: String, period_start: Date,
    /// For one student and month, agreed with this school. Empty: `billing::PRICE`
    price: Option<Decimal>,
});
// Vidya's own bill to a school (`billing.rs`), never mixed with the fees of its families. A `SchoolDb`
// reads those of its own school with `vidya_bills`, and cannot write them.
table!(platform subscription_invoices "subscription_invoices" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, invoice_no: String, kind: String, period_start: Option<Date>,
    period_end: Option<Date>, student_count: Option<u32>, price_per_student: Option<Decimal>,
    amount: Decimal, tax_percent: Decimal, tax_amount: Decimal, total: Decimal, status: String,
    due_on: Date, made_by: Option<u64>, sent_at: Option<DateTimeUtc>, sent_by: Option<u64>,
    paid_on: Option<Date>, paid_by_mode: Option<PaymentMode>, paid_reference: Option<String>,
    marked_paid_by: Option<u64>, created_at: DateTimeUtc,
});
table!(platform school_features "school_features" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] feature: Module,
    is_enabled: bool, ends_on: Option<Date>, reason: Option<String>, set_by: Option<u64>,
    set_at: DateTimeUtc,
});
table!(school school_hidden_features "school_hidden_features" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] feature: Module,
    hidden_by: u64, hidden_at: DateTimeUtc,
});
// The rates of the law. A `SchoolDb` reads them with `payroll_rules`, and cannot write them
table!(platform payroll_rules "payroll_rules" {
    #[sea_orm(primary_key)] id: u64,
    kind: RuleKind, from_month: Date, value: Json, source: String, checked_on: Date,
    created_by: Option<u64>, created_at: DateTimeUtc,
});
table!(platform login_attempts "login_attempts" {
    #[sea_orm(primary_key)] id: u64,
    school_id: Option<u64>, login_id: String, ip: String, created_at: DateTimeUtc,
});
table!(school school_branding "school_branding" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    app_name: String, primary_color: String, secondary_color: String,
    /// The fingerprint of its picture in `school_logos`
    logo_key: Option<String>,
    phone: Option<String>, email: Option<String>,
});
table!(school school_logos "school_logos" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    png: Vec<u8>,
});
table!(school users "users" {
    #[sea_orm(primary_key)] id: u64,
    /// What the school calls this person in its lists
    school_id: u64, name: String, login_id: String,
    /// What this person logs in with, see `numbers.rs`. Empty for students, who log in with a code
    login_number: Option<String>,
    /// Empty for students too
    password_hash: Option<String>,
    must_change_password: bool, session_epoch: u32, phone: Option<String>, email: Option<String>,
    totp_secret_enc: Option<Vec<u8>>, totp_enabled: bool, totp_last_step: Option<u64>,
    is_active: bool,
    /// By `set_active`, which alone opens it again. Otherwise the last child left
    blocked_by_hand: bool, last_login_at: Option<DateTimeUtc>,
    /// Of a staff member, see `files.rs`
    photo_file_id: Option<u64>,
});
table!(school user_roles "user_roles" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] user_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] role: Role,
});
table!(school access_roles "access_roles" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, role: Option<Role>, name: Option<String>,
});
table!(school access_role_permissions "access_role_permissions" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] access_role_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] permission: Permission,
    reach: Reach,
});
table!(school user_permissions "user_permissions" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] user_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] permission: Permission,
    reach: Reach, ends_on: Option<Date>, given_by: u64, given_at: DateTimeUtc,
});
table!(school refresh_tokens "refresh_tokens" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: u64, family: String, token_hash: String, device: Option<String>,
    expires_at: DateTimeUtc, used_at: Option<DateTimeUtc>, revoked_at: Option<DateTimeUtc>,
    created_at: DateTimeUtc,
});
table!(school student_codes "student_codes" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, student_id: u64, code_hash: String, code_enc: Option<Vec<u8>>,
    created_at: DateTimeUtc, created_by: Option<u64>, replaced_at: Option<DateTimeUtc>,
});
table!(school student_code_phones "student_code_phones" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] code_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] phone_hash: String,
    name: String, first_used_at: DateTimeUtc,
});
table!(school password_requests "password_requests" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: u64, created_at: DateTimeUtc,
    done_at: Option<DateTimeUtc>, done_by: Option<u64>,
});
table!(school open_as_sessions "open_as_sessions" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, opener_id: u64, target_id: u64, opener_epoch: u32, target_epoch: u32,
    reason: String, device: String, ip: String,
    started_at: DateTimeUtc, expires_at: DateTimeUtc, ended_at: Option<DateTimeUtc>,
});
table!(school audit_logs "audit_logs" {
    open_as_id: Option<u64>, target_id: Option<u64>,
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: Option<u64>, action: String, entity: String, entity_id: Option<u64>,
    before_data: Option<Json>, after_data: Option<Json>, reason: Option<String>, ip: Option<String>,
    created_at: DateTimeUtc,
});
table!(school academic_years "academic_years" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, name: String, starts_on: Date, ends_on: Date,
    /// One sign for each weekday from Monday, see `calendar.rs`
    days_off: String, is_current: bool,
});
table!(school calendar_entries "calendar_entries" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, kind: EntryKind, title: String, title_hi: Option<String>, from_date: Date,
    to_date: Date, created_by: Option<u64>, created_at: DateTimeUtc,
});
// No row for an entry: it is for the whole school
table!(school calendar_entry_classes "calendar_entry_classes" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] entry_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] class_id: u64,
});
// A photo of an event of the calendar, in its place in the album (`events.rs`)
table!(school event_photos "event_photos" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, entry_id: u64, file_id: u64, position: u32, uploaded_by: u64,
    created_at: DateTimeUtc,
});
table!(school classes "classes" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, name: String, sort_order: i16, is_active: bool,
});
table!(school sections "sections" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, class_id: u64, name: String, is_active: bool,
});
table!(school subjects "subjects" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, name: String, name_hi: Option<String>, code: Option<String>, is_active: bool,
});
// What a class has in a year
table!(school class_subjects "class_subjects" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, academic_year_id: u64, class_id: u64, subject_id: u64, optional: bool,
});
table!(school library_copies "library_copies" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, accession_no: String, title: String, author: Option<String>,
});
table!(school library_loans "library_loans" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, copy_id: u64, student_id: u64, client_id: String, issued_by: u64,
    issued_on: Date, due_on: Date, returned_on: Option<Date>, open_copy_id: Option<u64>,
});
table!(school students "students" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: Option<u64>, admission_no: String, name: String,
    name_hi: Option<String>, date_of_birth: Option<Date>, gender: Option<String>,
    blood_group: Option<String>, address: Option<String>, srn: Option<String>,
    ppp_family_id: Option<String>, pen: Option<String>, apaar_id: Option<String>, status: String,
    admitted_on: Option<Date>, left_on: Option<Date>, photo_file_id: Option<u64>,
});
table!(school student_enrollments "student_enrollments" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, student_id: u64, academic_year_id: u64, class_id: u64, section_id: u64,
    roll_no: Option<u16>, outcome: String,
});
// The optional subjects of a student. Whether one counts says `class_subjects.rs`
table!(school student_subjects "student_subjects" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, enrollment_id: u64, subject_id: u64,
});
table!(school guardians "guardians" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: Option<u64>, name: String, phone: Option<String>,
});
table!(school student_guardians "student_guardians" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] student_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] guardian_id: u64,
    relation: String, is_primary: bool,
});
table!(school teachers "teachers" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: u64, employee_no: String, qualification: Option<String>,
});
// Everybody with a staff role, made together with the first one. It stays when they leave
table!(school staff_members "staff_members" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] user_id: u64,
    job_title: Option<String>, joined_on: Option<Date>,
    /// The last working day. After it the staff roles do not count, see `staff.rs`
    left_on: Option<Date>,
});
table!(school teacher_assignments "teacher_assignments" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, academic_year_id: u64, teacher_id: u64, section_id: u64,
    subject_id: Option<u64>,
});
table!(school timetable_periods "timetable_periods" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, name: String, starts_at: Time, ends_at: Time, is_break: bool,
});
table!(school timetable_entries "timetable_entries" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, academic_year_id: u64, section_id: u64,
    /// 1 for Monday
    weekday: u8,
    period_id: u64, subject_id: u64,
    /// Always named for this subject, section and year in `teacher_assignments`. Empty: nobody yet
    teacher_id: Option<u64>,
    room: Option<String>,
});
// ── Gradebook (`gradebook.rs`) ──
table!(school grade_scales "grade_scales" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, name: String,
});
table!(school grade_bands "grade_bands" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] grade_scale_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] min_percent: Decimal,
    grade: String, remark: Option<String>,
});
table!(school gradebooks "gradebooks" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, academic_year_id: u64, class_id: u64, class_name: String,
    grade_scale_id: Option<u64>,
});
table!(school exams "exams" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, academic_year_id: u64, gradebook_id: u64, name: String,
    name_hi: Option<String>, weight: Decimal, position: u16,
});
table!(school exam_subjects "exam_subjects" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, exam_id: u64, class_id: u64, subject_id: u64, part: String,
    /// None: only a grade
    max_marks: Option<Decimal>, passing_marks: Option<Decimal>,
    exam_date: Option<Date>, starts_at: Option<Time>, ends_at: Option<Time>,
});
// The working copy. Parents and students never read this table
table!(school marks "marks" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, exam_subject_id: u64, enrollment_id: u64, marks: Option<Decimal>,
    is_absent: bool, is_excused: bool, grade: Option<String>, entered_by: u64,
});
table!(school gradebook_sheets "gradebook_sheets" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, exam_id: u64, section_id: u64, subject_id: u64, state: SheetState,
    version: u32, changed_by: u64,
});
// Results: the class teacher's remark for a report card, and the published copies (exam 0: the year)
table!(school report_remarks "report_remarks" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, gradebook_id: u64, exam_id: u64, enrollment_id: u64, remark: String,
    written_by: u64,
});
table!(school report_cards "report_cards" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, gradebook_id: u64, academic_year_id: u64, exam_id: u64, student_id: u64,
    enrollment_id: u64, section_id: u64, version: u16, card: Json, reason: Option<String>,
    published_by: u64, published_at: DateTimeUtc,
});
// A class test of a subject in a section. It never counts on the report card
table!(school class_tests "class_tests" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, academic_year_id: u64, section_id: u64, subject_id: u64, held_on: Date,
    topic: String, max_marks: Decimal, version: u32, created_by: u64,
    told_at: Option<DateTimeUtc>, shared_at: Option<DateTimeUtc>, shared_by: Option<u64>,
});
table!(school class_test_marks "class_test_marks" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, class_test_id: u64, enrollment_id: u64, marks: Option<Decimal>,
    is_absent: bool, entered_by: u64,
});
table!(school homework "homework" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, academic_year_id: u64, section_id: u64, subject_id: u64, created_by: u64,
    title: String, body: Option<String>, due_on: Date, created_at: DateTimeUtc,
    /// Taken back: gone for everybody
    deleted_at: Option<DateTimeUtc>,
});
table!(school homework_files "homework_files" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] homework_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] file_id: u64,
});
table!(school homework_submissions "homework_submissions" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, homework_id: u64, student_id: u64, status: HomeworkCheck,
    remarks: Option<String>, checked_by: Option<u64>, checked_at: Option<DateTimeUtc>,
});
// A parent has seen the homework a child got on a day, the day it was given in India
table!(school homework_seen "homework_seen" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, student_id: u64, set_on: Date, user_id: u64, seen_at: DateTimeUtc,
});
// A student says "I've done it". The teacher's check stays what counts
table!(school homework_said_done "homework_said_done" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, homework_id: u64, student_id: u64, said_at: DateTimeUtc,
});
table!(school notifications "notifications" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, kind: String, title: String, body: String, audience: String,
    section_id: Option<u64>, role: Option<Role>, about_student_id: Option<u64>, status: String,
    created_by: Option<u64>, created_at: DateTimeUtc,
});
table!(school notification_deliveries "notification_deliveries" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, notification_id: u64, user_id: u64, channel: String, status: String,
    read_at: Option<DateTimeUtc>,
});
table!(school buses "buses" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, name: String, registration_no: String,
});
table!(school bus_trips "bus_trips" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, bus_id: u64, driver_user_id: u64, name: String, direction: String,
    weekdays: u8, track_from: Time, track_to: Time, is_active: bool,
});
table!(school bus_students "bus_students" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] student_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] trip_id: u64,
    stop_id: Option<u64>,
});
// Stops of a trip, in the order of their times
table!(school bus_stops "bus_stops" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, trip_id: u64, name: String, lat: f64, lng: f64, due_at: Time,
});
// What the driver tapped for a child on a run: ON or NOT_COMING. No row: not on yet
table!(school bus_boardings "bus_boardings" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, run_id: u64, student_id: u64, state: String, at: DateTimeUtc, by_user_id: u64,
});
// A parent wants the messages about the bus of this child
table!(school bus_alerts "bus_alerts" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: u64, student_id: u64,
});
// NEAR or ON about this child went to this parent on this run
table!(school bus_alerts_sent "bus_alerts_sent" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, run_id: u64, student_id: u64, user_id: u64, kind: String,
});
table!(school bus_runs "bus_runs" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, trip_id: u64, on_date: Date, driver_user_id: u64, started_at: DateTimeUtc,
    ended_at: Option<DateTimeUtc>, last_lat: Option<f64>, last_lng: Option<f64>,
    last_at: Option<DateTimeUtc>,
});
table!(school attendance_syncs "attendance_syncs" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, client_id: String, section_id: u64, on_date: Date, kind: SyncKind,
    marked_by: u64, marked_at: DateTimeUtc,
});
table!(school attendance "attendance" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, enrollment_id: u64, section_id: u64, on_date: Date, status: Mark,
    marked_by: u64,
    /// The parents were told that the child is absent, and nothing else since
    alerted_at: Option<DateTimeUtc>,
});
table!(school staff_breaks "staff_breaks" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: u64, from_date: Date, to_date: Date,
});
// The newest row of a day is the version of its register
table!(school staff_attendance_saves "staff_attendance_saves" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, on_date: Date, marked_by: u64, marked_at: DateTimeUtc,
    /// A day that was saved before, changed later with a reason
    corrected: bool,
});
table!(school staff_attendance "staff_attendance" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: u64, on_date: Date, status: Mark, marked_by: u64,
});
table!(school leave_types "leave_types" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, name: String, name_hi: Option<String>, is_paid: bool,
    /// Empty: no limit
    days_per_year: Option<Decimal>,
    /// Every day of the calendar counts
    counts_days_off: bool, is_active: bool,
});
// Only where one person has another number of days than the type says
table!(school leave_entitlements "leave_entitlements" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] user_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] leave_type_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] academic_year_id: u64,
    days: Decimal,
});
// How many days it has is worked out in `staff_leave.rs`
table!(school staff_leaves "staff_leaves" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: u64, leave_type_id: u64, from_date: Date, to_date: Date,
    /// Empty: whole days
    half: Option<Half>,
    reason: String, status: LeaveStatus, requested_by: u64, created_at: DateTimeUtc,
    /// Who approved, refused or cancelled it, the last one
    decided_by: Option<u64>, decided_at: Option<DateTimeUtc>, decision_note: Option<String>,
});
// Of a student, whole days only. How many days it has is worked out in `student_leave.rs`
table!(school leave_requests "leave_requests" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, client_id: String, student_id: u64, from_date: Date, to_date: Date,
    reason: String, status: LeaveStatus, requested_by: u64, created_at: DateTimeUtc,
    decided_by: Option<u64>, decided_at: Option<DateTimeUtc>, decision_note: Option<String>,
    /// Empty although it is cancelled: the server closed it
    cancelled_by: Option<u64>, cancelled_at: Option<DateTimeUtc>, cancel_note: Option<String>,
});

// ── The family desk: parents' requests, certificates, the syllabus ──────────

/// What a parent writes to the school about
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(40))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RequestKind {
    Complaint,
    Request,
    Suggestion,
}

/// Where a parent's request stands. The table knows two more, which are not used
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RequestStatus {
    /// Waits for the school: new, or the parent wrote again
    #[sea_orm(string_value = "OPEN")]
    #[serde(rename = "WAITING")]
    Waiting,
    /// The school has answered
    #[sea_orm(string_value = "RESOLVED")]
    #[serde(rename = "ANSWERED")]
    Answered,
    Closed,
}

table!(school complaints "complaints" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, client_id: String, raised_by: u64, student_id: Option<u64>,
    category: RequestKind, message: String, status: RequestStatus, created_at: DateTimeUtc,
    updated_at: DateTimeUtc,
});
table!(school complaint_replies "complaint_replies" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, complaint_id: u64, user_id: u64, message: String,
    /// Never shown to the family
    is_internal: bool, created_at: DateTimeUtc,
});

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CertificateKind {
    Bonafide,
    Character,
    /// Transfer certificate: the student leaves
    Tc,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CertificateState {
    Waiting,
    Issued,
    Refused,
    /// Taken back by the family, or closed because the student left
    Cancelled,
}

table!(school certificate_requests "certificate_requests" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, client_id: String, student_id: u64, kind: CertificateKind, purpose: String,
    state: CertificateState, requested_by: u64, created_at: DateTimeUtc,
    academic_year_id: Option<u64>, number: Option<String>, decided_by: Option<u64>,
    decided_at: Option<DateTimeUtc>, note: Option<String>, dues_reason: Option<String>,
});
/// Where an admission enquiry stands. Each step is one way, except that a closed one can be opened again
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EnquiryStage {
    New,
    /// The family has seen the school
    Visited,
    FormFilled,
    /// The child is a student now
    Admitted,
    /// The family does not come
    Closed,
}

/// How the family came to ask
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EnquirySource {
    /// At the gate or in the office
    Visit,
    Phone,
    Website,
    /// Another family told them
    Referred,
    Other,
}

table!(school admission_enquiries "admission_enquiries" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, client_id: String, name: String, name_hi: Option<String>, class_id: u64,
    academic_year_id: u64, parent_name: String, relation: Option<String>, phone: String,
    source: EnquirySource, date_of_birth: Option<Date>, gender: Option<String>, notes: Option<String>,
    stage: EnquiryStage, enquired_on: Date, visited_on: Option<Date>, form_on: Option<Date>,
    admitted_on: Option<Date>, closed_on: Option<Date>, student_id: Option<u64>, added_by: u64,
    created_at: DateTimeUtc, updated_at: DateTimeUtc,
});
/// A step of the new year that the office does and that is then stored
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(20))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum YearStep {
    /// 1. The dates of the year, and last year's holidays moved into it
    Dates,
    /// 3. Students who leave, those with a TC among them, come off the lists at the start
    Leavers,
    /// 4. Sections, and who is class teacher, go on as they are
    Sections,
    /// 5. Subjects of each class and the syllabus copied; teachers and the timetable at the start
    Subjects,
    /// 6. The fees of each class, with their last day
    Fees,
}

table!(school year_steps "year_steps" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, academic_year_id: u64, step: YearStep, done_by: u64, done_at: DateTimeUtc,
});
table!(school syllabus_chapters "syllabus_chapters" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, academic_year_id: u64, class_id: u64, subject_id: u64, exam_id: Option<u64>,
    position: u16, title: String, title_hi: Option<String>,
});
/// How PTM works in a school
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(10))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PtmMode {
    /// One day for the whole school, set by the office
    School,
    /// Each class teacher sets one for the own section
    Class,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::N(10))",
    rename_all = "SCREAMING_SNAKE_CASE"
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PtmState {
    On,
    Cancelled,
}

table!(school ptm_settings "ptm_settings" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    mode: PtmMode, changed_by: u64, changed_at: DateTimeUtc,
});
table!(school ptm_events "ptm_events" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, client_id: String, academic_year_id: u64, section_id: Option<u64>, on_date: Date,
    starts_at: Time, ends_at: Time, slot_minutes: Option<u8>, room: Option<String>, note: Option<String>,
    calendar_entry_id: Option<u64>, state: PtmState, created_by: u64, created_at: DateTimeUtc,
    cancelled_by: Option<u64>, cancelled_at: Option<DateTimeUtc>,
});
table!(school ptm_bookings "ptm_bookings" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, event_id: u64, section_id: u64, student_id: u64, booked_by: u64, slot_at: Time,
    created_at: DateTimeUtc,
});
table!(school lesson_substitutes "lesson_substitutes" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, on_date: Date, academic_year_id: u64, section_id: u64, period_id: u64,
    absent_teacher_id: u64, teacher_id: u64, created_by: u64,
});
table!(school payroll_settings "payroll_settings" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    pf: bool, esi: bool, pt: Json, welfare: Option<Json>,
});
table!(school salaries "salaries" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: u64, from_month: Date, created_by: u64, created_at: DateTimeUtc,
});
table!(school salary_parts "salary_parts" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] salary_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] position: u8,
    name: String, kind: PartKind, monthly: Decimal,
});
table!(school pay_details "pay_details" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] user_id: u64,
    paid_here: bool, pf_member: bool, pf_full_wage: bool, pf_pension: bool, esi: Esi,
    esi_kept_until: Option<Date>, tax: TaxBy, tax_fixed: Option<Decimal>,
    uan_enc: Option<Vec<u8>>, esi_no_enc: Option<Vec<u8>>, before_year: Option<Date>,
    before_taxable: Option<Decimal>, before_tax: Option<Decimal>,
});
table!(school pay_by_hand "pay_by_hand" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] user_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] month: Date,
    days: u8, note: String, created_by: u64,
});
table!(school pay_extras "pay_extras" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: u64, month: Date, kind: ExtraKind, name: String, amount: Decimal,
    created_by: u64,
    /// The approved payslip that has it
    payslip_id: Option<u64>,
});
table!(school advances "advances" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, user_id: u64, given_on: Date, amount: Decimal, monthly: Decimal,
    first_month: Date, note: Option<String>, created_by: u64,
});
table!(school advance_returns "advance_returns" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, advance_id: u64, on_date: Date, amount: Decimal, note: Option<String>,
    created_by: u64,
});
// Only of approved runs
table!(school advance_cuts "advance_cuts" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] payslip_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] advance_id: u64,
    amount: Decimal,
});
table!(school payroll_runs "payroll_runs" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, kind: RunKind, month: Date, user_id: Option<u64>, status: RunStatus,
    version: String, rules: Json, checked_by: u64, checked_at: DateTimeUtc,
    approved_by: Option<u64>, approved_at: Option<DateTimeUtc>,
});
table!(school payslips "payslips" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, run_id: u64, user_id: u64, month: Date, about: Json, slip: Json,
    gross: Decimal, taxable: Decimal, tax: Decimal, net: Decimal, has_esi: bool,
    paid_on: Option<Date>, paid_how: Option<PaidHow>,
});

// ── Files and PDF (`files.rs`, `pdf.rs`) ──
// A picture in storage. `purpose` says who may read it
table!(school files "files" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, storage_key: String, original_name: String, mime: String, size_bytes: u32,
    purpose: String, uploaded_by: Option<u64>,
});
// A link that opens one PDF once. Only the hash of its token is kept
table!(school pdf_links "pdf_links" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, token_hash: String, user_id: u64,
    /// Exactly one of the three
    report_card_id: Option<u64>, receipt_id: Option<u64>, certificate_id: Option<u64>, lang: String,
    expires_at: DateTimeUtc, used_at: Option<DateTimeUtc>,
});
// ── Fees ──
table!(school fee_heads "fee_heads" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, name: String, name_hi: Option<String>, is_optional: bool, is_active: bool,
});
table!(school fee_structures "fee_structures" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, academic_year_id: u64, class_id: u64, fee_head_id: u64, cycle: FeeCycle,
    amount: Decimal, due_day: u8, fine_type: FineType, fine_amount: Decimal,
    fine_cap: Option<Decimal>, grace_days: u8,
});
table!(school student_optional_fees "student_optional_fees" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] enrollment_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] fee_structure_id: u64,
    amount: Option<Decimal>, from_date: Date, to_date: Option<Date>,
});
table!(school concessions "concessions" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, enrollment_id: u64, fee_head_id: Option<u64>,
    #[sea_orm(column_name = "type")] kind: ConcessionType,
    value: Decimal, reason: String, from_date: Date, to_date: Option<Date>, approved_by: u64,
    created_at: DateTimeUtc,
});
// `balance` is worked out by MySQL: amount - concession + fine - paid
table!(school student_fees "student_fees" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, student_id: u64, enrollment_id: u64, fee_structure_id: u64, period_start: Date,
    due_on: Date, amount: Decimal, concession: Decimal, fine: Decimal, paid: Decimal,
});
table!(school payments "payments" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, student_id: u64, kind: PaymentKind, original_payment_id: Option<u64>,
    amount: Decimal, mode: PaymentMode, paid_on: Date, reference: Option<String>,
    note: Option<String>, received_by: Option<u64>, idempotency_key: String,
    created_at: DateTimeUtc,
});
table!(school payment_allocations "payment_allocations" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] payment_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] student_fee_id: u64,
    amount: Decimal,
});
table!(school number_sequences "number_sequences" {
    #[sea_orm(primary_key, auto_increment = false)] school_id: u64,
    #[sea_orm(primary_key, auto_increment = false)] name: String,
    next_value: u32,
});
table!(school receipts "receipts" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, payment_id: u64, receipt_no: String, created_at: DateTimeUtc,
    cancelled_at: Option<DateTimeUtc>, cancelled_by: Option<u64>, cancel_reason: Option<String>,
});
table!(school fee_reminders "fee_reminders" {
    #[sea_orm(primary_key)] id: u64,
    school_id: u64, student_id: u64, sent_on: Date, sent_by: u64,
});
