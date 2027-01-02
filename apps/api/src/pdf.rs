//! PDFs, made on request with Typst and Noto Sans (Devanagari for Hindi), see `docs/FILES.md`.
//! Nothing is stored: a PDF is made again each time from what was published. The fonts are in the
//! program itself, so the server needs nothing installed.
//!
//! What a document shows reaches Typst only as data (`/data.json`), never as markup: a name such as
//! `#panic()` stays a name.

use crate::{
    certificates::CertificatePage, error::*, fee_desk::Receipt, models::CertificateKind,
    report_cards::Card,
};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use std::sync::LazyLock;
use tokio::sync::Semaphore;
use typst::{
    Library, LibraryExt, World,
    diag::{FileError, FileResult},
    foundations::{Bytes, Datetime, Duration},
    syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot},
    text::{Font, FontBook},
    utils::LazyHash,
};
use typst_layout::PagedDocument;

const FONTS: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/NotoSans-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSans-Bold.ttf"),
    include_bytes!("../assets/fonts/NotoSansDevanagari-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSansDevanagari-Bold.ttf"),
];

const REPORT_CARD: &str = include_str!("../assets/report-card.typ");
const RECEIPT: &str = include_str!("../assets/fee-receipt.typ");
const CERTIFICATE: &str = include_str!("../assets/certificate.typ");

struct Fonts {
    book: LazyHash<FontBook>,
    all: Vec<Font>,
}

static LOADED: LazyLock<Fonts> = LazyLock::new(|| {
    let all: Vec<Font> = FONTS
        .iter()
        .flat_map(|data| Font::iter(Bytes::new(*data)))
        .collect();
    Fonts {
        book: LazyHash::new(FontBook::from_fonts(&all)),
        all,
    }
});

static LIBRARY: LazyLock<LazyHash<Library>> = LazyLock::new(|| LazyHash::new(Library::default()));

fn file(path: &str) -> FileId {
    let vpath = VirtualPath::new(path).expect("a plain path");
    RootedPath::new(VirtualRoot::Project, vpath).intern()
}

static MAIN: LazyLock<FileId> = LazyLock::new(|| file("/main.typ"));
static DATA: LazyLock<FileId> = LazyLock::new(|| file("/data.json"));
static LOGO: LazyLock<FileId> = LazyLock::new(|| file("/logo.png"));

/// One document: the template, its data and the logo. Nothing else can be read.
struct Document {
    main: Source,
    data: Bytes,
    logo: Option<Bytes>,
}

impl World for Document {
    fn library(&self) -> &LazyHash<Library> {
        &LIBRARY
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &LOADED.book
    }
    fn main(&self) -> FileId {
        *MAIN
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        match id == *MAIN {
            true => Ok(self.main.clone()),
            false => Err(FileError::AccessDenied),
        }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        match id {
            id if id == *DATA => Ok(self.data.clone()),
            id if id == *LOGO => self.logo.clone().ok_or(FileError::AccessDenied),
            _ => Err(FileError::AccessDenied),
        }
    }
    fn font(&self, index: usize) -> Option<Font> {
        LOADED.all.get(index).cloned()
    }
    // The template sets no date
    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// Typst takes much memory and goes deep, so only two are made at a time, each on a thread of its own
/// with a big stack.
static WORKERS: Semaphore = Semaphore::const_new(2);

async fn made(document: Document) -> Res<Vec<u8>> {
    let turn = WORKERS.acquire().await.map_err(internal)?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("pdf".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            // Held until the work ends, also when the request is given up
            let _turn = turn;
            tx.send(compiled(&document)).ok();
        })
        .map_err(internal)?;
    rx.await.map_err(internal)?
}

fn compiled(document: &Document) -> Res<Vec<u8>> {
    let laid_out = typst::compile::<PagedDocument>(document).output;
    let pdf = laid_out.and_then(|d| typst_pdf::pdf(&d, &typst_pdf::PdfOptions::default()));
    // Typst remembers work for the next time. Keep only what is used often
    typst::comemo::evict(10);
    pdf.map_err(|errors| {
        // The names stay out of the log: only what Typst says went wrong
        let said: Vec<&str> = errors.iter().map(|e| e.message.as_str()).collect();
        internal(format!("pdf: {}", said.join("; ")))
    })
}

// ── Texts ───────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    Hi,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Hi => "hi",
        }
    }

    pub fn of(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Lang::En),
            "hi" => Some(Lang::Hi),
            _ => None,
        }
    }

    /// A text of `results` in `packages/shared/src/en.json` and `hi.json`. A test keeps them the same.
    fn text(self, key: &str) -> &'static str {
        let row = TEXTS.iter().find(|(k, ..)| *k == key);
        let (_, en, hi) = row.expect("a text of TEXTS");
        match self {
            Lang::En => en,
            Lang::Hi => hi,
        }
    }

    fn with(self, key: &str, values: &[(&str, &str)]) -> String {
        filled(self.text(key), values)
    }

    /// A text of another part of `en.json` and `hi.json`, by its path such as `fees.total`. A test
    /// keeps them the same.
    fn said(self, path: &str) -> &'static str {
        let row = SHARED.iter().find(|(k, ..)| *k == path);
        let (_, en, hi) = row.expect("a text of SHARED");
        match self {
            Lang::En => en,
            Lang::Hi => hi,
        }
    }

    fn said_with(self, path: &str, values: &[(&str, &str)]) -> String {
        filled(self.said(path), values)
    }

    /// The Hindi name where there is one.
    fn name(self, name: &str, name_hi: &Option<String>) -> String {
        match (self, name_hi.as_deref().map(str::trim)) {
            (Lang::Hi, Some(hi)) if !hi.is_empty() => hi.into(),
            _ => name.into(),
        }
    }
}

const TEXTS: &[(&str, &str, &str)] = &[
    ("title", "Report card", "रिपोर्ट कार्ड"),
    ("wholeYear", "Whole year", "पूरा वर्ष"),
    (
        "of",
        "Class {{label}}, {{year}}",
        "कक्षा {{label}}, {{year}}",
    ),
    ("admissionNo", "Admission no. {{n}}", "प्रवेश संख्या {{n}}"),
    ("roll", "Roll no. {{n}}", "रोल नं. {{n}}"),
    ("subject", "Subject", "विषय"),
    ("grade", "Grade", "ग्रेड"),
    (
        "total",
        "Total: {{marks}} of {{max}}, {{percent}}%",
        "कुल: {{max}} में से {{marks}}, {{percent}}%",
    ),
    (
        "yearPercent",
        "Whole year: {{percent}}%",
        "पूरा वर्ष: {{percent}}%",
    ),
    ("overallGrade", "Grade {{grade}}", "ग्रेड {{grade}}"),
    ("passed", "Result: passed", "परिणाम: उत्तीर्ण"),
    ("notPassed", "Result: not passed", "परिणाम: अनुत्तीर्ण"),
    ("remark", "Class teacher's remark", "कक्षा अध्यापक की टिप्पणी"),
    (
        "legend",
        "AB absent, EX excused: not counted.",
        "AB अनुपस्थित, EX छूट: गिना नहीं गया।",
    ),
    ("counts", "counts {{n}}%", "{{n}}% गिना जाता है"),
    (
        "signatures",
        "Class teacher · Principal · Parent",
        "कक्षा अध्यापक · प्रधानाचार्य · अभिभावक",
    ),
];

fn filled(text: &str, values: &[(&str, &str)]) -> String {
    let mut text = text.to_string();
    for (name, value) in values {
        text = text.replace(&format!("{{{{{name}}}}}"), value);
    }
    text
}

/// Texts of the receipt and the certificates, by their path in `en.json` and `hi.json`: the same as
/// the panel prints.
const SHARED: &[(&str, &str, &str)] = &[
    ("fees.receiptTitle", "Fee receipt", "फ़ीस रसीद"),
    (
        "fees.receiptCancelled",
        "Cancelled on {{when}}",
        "{{when}} को रद्द",
    ),
    ("people.name", "Name", "नाम"),
    ("fees.admissionNo", "Admission no.", "प्रवेश संख्या"),
    ("people.class", "Class", "कक्षा"),
    ("fees.paidOn", "Paid on", "भुगतान की तिथि"),
    ("fees.mode", "How", "कैसे"),
    ("fees.takenBy", "Taken by", "किसने लिया"),
    ("fees.head", "Fee", "फ़ीस"),
    ("fees.amount", "Amount (₹)", "रकम (₹)"),
    ("fees.total", "Total", "कुल"),
    (
        "fees.lateIn",
        "Late fee {{fee}} included",
        "विलंब शुल्क {{fee}} शामिल",
    ),
    ("fees.modes.CASH", "Cash", "नकद"),
    ("fees.modes.CHEQUE", "Cheque", "चेक"),
    ("fees.modes.UPI", "UPI", "UPI"),
    ("fees.modes.BANK", "Bank transfer", "बैंक ट्रांसफ़र"),
    ("fees.modes.ONLINE", "Online", "ऑनलाइन"),
    ("fees.cycle.MONTHLY", "Monthly", "मासिक"),
    ("fees.cycle.QUARTERLY", "Quarterly", "तिमाही"),
    ("fees.cycle.HALF_YEARLY", "Half-yearly", "छमाही"),
    ("fees.cycle.YEARLY", "Yearly", "वार्षिक"),
    ("fees.cycle.ONE_TIME", "One time", "एक बार"),
    (
        "desk.printTitle.BONAFIDE",
        "Bonafide certificate",
        "बोनाफाइड प्रमाण पत्र",
    ),
    (
        "desk.printTitle.CHARACTER",
        "Character certificate",
        "चरित्र प्रमाण पत्र",
    ),
    (
        "desk.printTitle.TC",
        "Transfer certificate",
        "स्थानांतरण प्रमाण पत्र",
    ),
    ("desk.printNo", "No. {{number}}", "क्रमांक {{number}}"),
    ("desk.printDate", "Date: {{day}}", "दिनांक: {{day}}"),
    (
        "desk.printBonafide",
        "This is to certify that {{name}}, {{relation}}, admission no. {{admission}}, born on {{birth}}, is a student of this school in class {{class}} in the school year {{year}}.",
        "प्रमाणित किया जाता है कि {{name}}, {{relation}}, प्रवेश संख्या {{admission}}, जन्म तिथि {{birth}}, स्कूल वर्ष {{year}} में इस विद्यालय की कक्षा {{class}} के विद्यार्थी हैं।",
    ),
    (
        "desk.printCharacter",
        "This is to certify that {{name}}, {{relation}}, admission no. {{admission}}, studied in this school up to class {{class}}. To the best of our knowledge, the conduct and character of this student were good.",
        "प्रमाणित किया जाता है कि {{name}}, {{relation}}, प्रवेश संख्या {{admission}}, इस विद्यालय में कक्षा {{class}} तक पढ़े। हमारी जानकारी में इस विद्यार्थी का आचरण और चरित्र अच्छा रहा।",
    ),
    (
        "desk.printPurpose",
        "Issued on request, for: {{purpose}}",
        "अनुरोध पर जारी, उद्देश्य: {{purpose}}",
    ),
    (
        "desk.printChildOf",
        "child of {{names}}",
        "{{names}} की संतान",
    ),
    ("desk.tcRows.name", "Name of the student", "विद्यार्थी का नाम"),
    (
        "desk.tcRows.parents",
        "Parents' names",
        "माता-पिता/अभिभावक के नाम",
    ),
    ("desk.tcRows.admission", "Admission no.", "प्रवेश संख्या"),
    ("desk.tcRows.birth", "Date of birth", "जन्म तिथि"),
    ("desk.tcRows.admitted", "Date of admission", "प्रवेश की तिथि"),
    ("desk.tcRows.lastClass", "Class last studied", "अंतिम कक्षा"),
    ("desk.tcRows.left", "Date of leaving", "स्कूल छोड़ने की तिथि"),
    (
        "desk.tcRows.reason",
        "Reason for leaving",
        "स्कूल छोड़ने का कारण",
    ),
    ("desk.tcRows.conduct", "Conduct", "आचरण"),
    ("desk.tcRows.conductGood", "Good", "अच्छा"),
    ("desk.signature", "Principal", "प्रधानाचार्य"),
    ("desk.seal", "Seal of the school", "विद्यालय की मुहर"),
    ("relation.MOTHER", "Mother", "माता"),
    ("relation.FATHER", "Father", "पिता"),
    ("relation.GUARDIAN", "Guardian", "अभिभावक"),
];

/// The name of an enum as the app has it, such as `HALF_YEARLY`
fn key_of(value: impl Serialize) -> String {
    let v = serde_json::to_value(value).unwrap_or_default();
    v.as_str().unwrap_or_default().to_string()
}

/// 31/03/2027, as `dayText`
fn day(on: NaiveDate) -> String {
    on.format("%d/%m/%Y").to_string()
}

/// The day in India, as printed
fn day_in_india(at: DateTime<Utc>) -> String {
    let india = FixedOffset::east_opt(5 * 3600 + 1800).expect("India");
    day(at.with_timezone(&india).date_naive())
}

/// ₹1,20,000 and ₹118.50, as `rupees` in `payroll.ts`: Indian groups, paise only when there are some.
fn rupees(amount: Decimal) -> String {
    let paise = (amount.abs() * Decimal::ONE_HUNDRED).round();
    let paise = u128::try_from(paise).unwrap_or_default();
    let (whole, rest) = (paise / 100, paise % 100);
    let digits = whole.to_string();
    let mut grouped = String::new();
    let (head, last) = digits.split_at(digits.len().saturating_sub(3));
    let head: Vec<char> = head.chars().collect();
    for (i, c) in head.iter().enumerate() {
        // Groups of two before the last three digits
        if i > 0 && (head.len() - i).is_multiple_of(2) {
            grouped.push(',');
        }
        grouped.push(*c);
    }
    if !head.is_empty() {
        grouped.push(',');
    }
    grouped.push_str(last);
    let sign = match amount.is_sign_negative() && paise > 0 {
        true => "−",
        false => "",
    };
    match rest {
        0 => format!("{sign}₹{grouped}"),
        _ => format!("{sign}₹{grouped}.{rest:02}"),
    }
}

const MONTHS: [(&str, &str); 12] = [
    ("January", "जनवरी"),
    ("February", "फ़रवरी"),
    ("March", "मार्च"),
    ("April", "अप्रैल"),
    ("May", "मई"),
    ("June", "जून"),
    ("July", "जुलाई"),
    ("August", "अगस्त"),
    ("September", "सितंबर"),
    ("October", "अक्तूबर"),
    ("November", "नवंबर"),
    ("December", "दिसंबर"),
];

/// April 2026, in the language asked
fn month(lang: Lang, on: NaiveDate) -> String {
    use chrono::Datelike;
    let (en, hi) = MONTHS[on.month0() as usize];
    let name = match lang {
        Lang::En => en,
        Lang::Hi => hi,
    };
    format!("{name} {}", on.year())
}

/// The months a due is for, as `usePeriod` on the panel: one month, the first and the last, or the
/// cycle of a yearly or one-time fee.
fn period(lang: Lang, cycle: crate::models::FeeCycle, start: NaiveDate) -> String {
    use crate::models::FeeCycle as C;
    let months = match cycle {
        C::Monthly => 1,
        C::Quarterly => 3,
        C::HalfYearly => 6,
        C::Yearly | C::OneTime => {
            return lang.said(&format!("fees.cycle.{}", key_of(cycle))).into();
        }
    };
    use chrono::Datelike;
    let first = start.with_day0(0).unwrap_or(start);
    if months == 1 {
        return month(lang, first);
    }
    let last = first
        .checked_add_months(chrono::Months::new(months - 1))
        .unwrap_or(first);
    format!("{} - {}", month(lang, first), month(lang, last))
}

/// A number of marks as it is read: no zeros after the point, as `marksText` in `results.ts`.
fn marks(n: Decimal) -> String {
    n.normalize().to_string()
}

// ── The report card ─────────────────────────────────────────────────────────

#[derive(Serialize)]
struct Cell {
    main: String,
    /// The parts of a subject, in small letters under it
    small: String,
}

#[derive(Serialize)]
struct Printed {
    lang: &'static str,
    logo: bool,
    school: String,
    title: String,
    of: String,
    student: String,
    ids: String,
    head: Vec<String>,
    rows: Vec<Vec<Cell>>,
    total: String,
    legend: String,
    remark: String,
    signatures: String,
}

fn part_text(p: &crate::report_cards::CardPart) -> String {
    if p.absent {
        return "AB".into();
    }
    if p.excused {
        return "EX".into();
    }
    if let Some(g) = &p.grade {
        return g.clone();
    }
    p.marks.map(marks).unwrap_or_default()
}

/// As `subjectExamText` in `results.ts`.
fn subject_exam_text(e: &crate::report_cards::CardSubjectExam) -> String {
    if let (Some(m), Some(max)) = (e.marks, e.max_marks)
        && !max.is_zero()
    {
        return format!("{}/{}", marks(m), marks(max));
    }
    if let [one] = e.parts.as_slice() {
        return part_text(one);
    }
    match &e.grade {
        Some(g) => g.clone(),
        None if !e.parts.is_empty() => "EX".into(),
        None => String::new(),
    }
}

/// What the card says, in one language: the same as the panel's `ReportCard`.
fn printed(card: &Card, lang: Lang, logo: bool) -> Printed {
    use crate::report_cards::CardKind;
    let t = |key| lang.text(key).to_string();
    let exam = match card.kind {
        CardKind::Year => t("wholeYear"),
        CardKind::Exam => lang.name(&card.title, &card.title_hi),
    };
    let label = format!("{}-{}", card.class_name, card.section_name);
    let mut ids = lang.with("admissionNo", &[("n", &card.admission_no)]);
    if let Some(roll) = card.roll_no {
        ids = format!("{ids} · {}", lang.with("roll", &[("n", &roll.to_string())]));
    }
    let many = card.exams.len() > 1;
    let mut head = vec![t("subject")];
    for e in &card.exams {
        let name = lang.name(&e.name, &e.name_hi);
        head.push(match many {
            true => format!(
                "{name} ({})",
                lang.with("counts", &[("n", &marks(e.weight))])
            ),
            false => name,
        });
    }
    if many {
        head.push("%".into());
    }
    head.push(t("grade"));
    let rows = card
        .subjects
        .iter()
        .map(|s| {
            let plain = |main: String| Cell {
                main,
                small: String::new(),
            };
            let mut row = vec![plain(lang.name(&s.subject, &s.subject_hi))];
            for e in &s.exams {
                let small = match e.parts.len() > 1 {
                    true => {
                        let each = e
                            .parts
                            .iter()
                            .map(|p| format!("{} {}", p.part, part_text(p)));
                        each.collect::<Vec<_>>().join(", ")
                    }
                    false => String::new(),
                };
                row.push(Cell {
                    main: subject_exam_text(e),
                    small,
                });
            }
            if many {
                row.push(plain(s.percent.map(marks).unwrap_or_default()));
            }
            row.push(plain(s.grade.clone().unwrap_or_default()));
            row
        })
        .collect();
    let mut total = match (card.total, card.max_total, card.percent) {
        (Some(got), Some(max), Some(percent)) => lang.with(
            "total",
            &[
                ("marks", &marks(got)),
                ("max", &marks(max)),
                ("percent", &marks(percent)),
            ],
        ),
        (_, _, Some(percent)) => lang.with("yearPercent", &[("percent", &marks(percent))]),
        _ => String::new(),
    };
    if let Some(g) = &card.grade {
        let grade = lang.with("overallGrade", &[("grade", g)]);
        total = [total, grade]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
    }
    let result = t(if card.passed { "passed" } else { "notPassed" });
    total = [total, result]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    Printed {
        lang: lang.code(),
        logo,
        school: lang.name(&card.school, &card.school_hi),
        title: format!("{} · {exam}", t("title")),
        of: lang.with("of", &[("label", &label), ("year", &card.year)]),
        student: lang.name(&card.student, &card.student_hi),
        ids,
        head,
        rows,
        total,
        legend: t("legend"),
        remark: match &card.remark {
            Some(r) => format!("{}: {r}", t("remark")),
            None => String::new(),
        },
        signatures: t("signatures"),
    }
}

/// A report card as a PDF. `logo`: the school's PNG from `school_logos`.
pub async fn report_card(card: &Card, lang: Lang, logo: Option<Vec<u8>>) -> Res<Vec<u8>> {
    let data = serde_json::to_vec(&printed(card, lang, logo.is_some())).map_err(internal)?;
    made(Document {
        main: Source::new(*MAIN, REPORT_CARD.into()),
        data: Bytes::new(data),
        logo: logo.map(Bytes::new),
    })
    .await
}

// ── The fee receipt ─────────────────────────────────────────────────────────

/// The school as it stands on a receipt or a certificate
pub struct Letterhead {
    pub name: String,
    pub name_hi: Option<String>,
    /// Address, district and board, as the certificate prints them
    pub line: String,
    /// The school's PNG from `school_logos`
    pub logo: Option<Vec<u8>>,
}

#[derive(Serialize)]
struct ReceiptLinePrinted {
    main: String,
    small: String,
    amount: String,
}

#[derive(Serialize)]
struct ReceiptPrinted {
    lang: &'static str,
    logo: bool,
    school: String,
    title: String,
    cancelled: String,
    facts: Vec<[String; 2]>,
    head: [String; 2],
    lines: Vec<ReceiptLinePrinted>,
    total: [String; 2],
}

/// What the receipt says, in one language: the same as the panel's `FeeReceipt`. What the student
/// still has to pay stays out: it changes after the day of the receipt.
fn receipt_printed(r: &Receipt, lang: Lang, school: &Letterhead) -> ReceiptPrinted {
    let s = |path| lang.said(path).to_string();
    let mut facts = vec![
        [s("people.name"), lang.name(&r.name, &r.name_hi)],
        [s("fees.admissionNo"), r.admission_no.clone()],
    ];
    if let Some(section) = &r.section_name {
        facts.push([s("people.class"), section.clone()]);
    }
    facts.push([s("fees.paidOn"), day(r.paid_on)]);
    let mut how = lang
        .said(&format!("fees.modes.{}", key_of(r.mode)))
        .to_string();
    if let Some(reference) = &r.reference {
        how = format!("{how} · {reference}");
    }
    facts.push([s("fees.mode"), how]);
    if let Some(by) = &r.received_by {
        facts.push([s("fees.takenBy"), by.clone()]);
    }
    let lines = r.lines.iter().map(|l| ReceiptLinePrinted {
        main: format!(
            "{} · {}",
            lang.name(&l.head, &l.head_hi),
            period(lang, l.cycle, l.period_start)
        ),
        small: match l.late_fee > Decimal::ZERO {
            true => lang.said_with("fees.lateIn", &[("fee", &rupees(l.late_fee))]),
            false => String::new(),
        },
        amount: rupees(l.amount),
    });
    ReceiptPrinted {
        lang: lang.code(),
        logo: school.logo.is_some(),
        school: lang.name(&school.name, &school.name_hi),
        title: format!("{} {}", s("fees.receiptTitle"), r.receipt_no),
        cancelled: r.cancelled_at.map_or(String::new(), |at| {
            lang.said_with("fees.receiptCancelled", &[("when", &day_in_india(at))])
        }),
        facts,
        head: [s("fees.head"), s("fees.amount")],
        lines: lines.collect(),
        total: [s("fees.total"), rupees(r.amount)],
    }
}

/// A fee receipt as a PDF, also a cancelled one: it says so on top.
pub async fn receipt(r: &Receipt, lang: Lang, school: Letterhead) -> Res<Vec<u8>> {
    let data = serde_json::to_vec(&receipt_printed(r, lang, &school)).map_err(internal)?;
    made(Document {
        main: Source::new(*MAIN, RECEIPT.into()),
        data: Bytes::new(data),
        logo: school.logo.map(Bytes::new),
    })
    .await
}

// ── Certificates and the TC ─────────────────────────────────────────────────

#[derive(Serialize)]
struct TcRow {
    n: String,
    en: String,
    hi: String,
    value: String,
}

#[derive(Serialize)]
struct CertificatePrinted {
    logo: bool,
    school: String,
    school_hi: String,
    line: String,
    title: String,
    title_hi: String,
    number: String,
    date: String,
    rows: Vec<TcRow>,
    text: String,
    text_hi: String,
    purpose: String,
    seal: String,
    seal_hi: String,
    signature: String,
    signature_hi: String,
}

/// What a certificate says, in English and in Hindi at once: the same as the panel's `Printed`.
fn certificate_printed(p: &CertificatePage, school: &Letterhead) -> CertificatePrinted {
    let (en, hi) = (Lang::En, Lang::Hi);
    let dash = |d: Option<NaiveDate>| d.map_or("—".to_string(), day);
    let kind = key_of(p.row.kind);
    let names: Vec<&str> = p.parents.iter().map(|x| x.name.as_str()).collect();
    let names = names.join(", ");
    let relation = |lang: Lang| match names.is_empty() {
        true => String::new(),
        false => lang.said_with("desk.printChildOf", &[("names", &names)]),
    };
    let student = &p.row.student;
    let class = p.last_class.clone().unwrap_or_else(|| "—".into());
    let year = p.last_year.clone().unwrap_or_else(|| "—".into());
    let birth = dash(p.date_of_birth);
    let text = |lang: Lang, name: &str| {
        let key = match p.row.kind {
            CertificateKind::Bonafide => "desk.printBonafide",
            _ => "desk.printCharacter",
        };
        lang.said_with(
            key,
            &[
                ("name", name),
                ("relation", &relation(lang)),
                ("admission", &student.admission_no),
                ("birth", &birth),
                ("class", &class),
                ("year", &year),
            ],
        )
    };
    let tc = p.row.kind == CertificateKind::Tc;
    let rows = match tc {
        false => vec![],
        true => {
            let both = |path: &str| format!("{} / {}", en.said(path), hi.said(path));
            let parents = p.parents.iter().map(|x| {
                let path = format!("relation.{}", x.relation);
                match SHARED.iter().any(|(k, ..)| *k == path) {
                    true => format!("{}: {}", both(&path), x.name),
                    false => format!("{}: {}", x.relation, x.name),
                }
            });
            let parents = parents.collect::<Vec<_>>().join(", ");
            let name = match &student.name_hi {
                Some(hi) if !hi.trim().is_empty() => format!("{} / {hi}", student.name),
                _ => student.name.clone(),
            };
            let last = [p.last_class.clone(), p.last_year.clone()];
            let last: Vec<String> = last.into_iter().flatten().collect();
            let left = p.left_on.or(p.row.decided_at.map(|at| {
                let india = FixedOffset::east_opt(5 * 3600 + 1800).expect("India");
                at.with_timezone(&india).date_naive()
            }));
            let values = [
                ("name", name),
                (
                    "parents",
                    if parents.is_empty() {
                        "—".into()
                    } else {
                        parents
                    },
                ),
                ("admission", student.admission_no.clone()),
                ("birth", birth.clone()),
                ("admitted", dash(p.admitted_on)),
                (
                    "lastClass",
                    if last.is_empty() {
                        "—".into()
                    } else {
                        last.join(", ")
                    },
                ),
                ("left", dash(left)),
                ("reason", p.row.purpose.clone()),
                ("conduct", both("desk.tcRows.conductGood")),
            ];
            values
                .into_iter()
                .enumerate()
                .map(|(i, (key, value))| {
                    let path = format!("desk.tcRows.{key}");
                    TcRow {
                        n: (i + 1).to_string(),
                        en: en.said(&path).into(),
                        hi: hi.said(&path).into(),
                        value,
                    }
                })
                .collect()
        }
    };
    let name_hi = student.name_hi.clone().filter(|n| !n.trim().is_empty());
    let title = format!("desk.printTitle.{kind}");
    CertificatePrinted {
        logo: school.logo.is_some(),
        school: school.name.clone(),
        school_hi: school.name_hi.clone().unwrap_or_default(),
        line: school.line.clone(),
        title: en.said(&title).into(),
        title_hi: hi.said(&title).into(),
        number: en.said_with(
            "desk.printNo",
            &[("number", p.row.number.as_deref().unwrap_or_default())],
        ),
        date: en.said_with(
            "desk.printDate",
            &[("day", &p.row.decided_at.map_or("—".into(), day_in_india))],
        ),
        rows,
        text: match tc {
            true => String::new(),
            false => text(en, &student.name),
        },
        text_hi: match tc {
            true => String::new(),
            false => text(hi, name_hi.as_deref().unwrap_or(&student.name)),
        },
        purpose: match tc {
            true => String::new(),
            false => en.said_with("desk.printPurpose", &[("purpose", &p.row.purpose)]),
        },
        seal: en.said("desk.seal").into(),
        seal_hi: hi.said("desk.seal").into(),
        signature: en.said("desk.signature").into(),
        signature_hi: hi.said("desk.signature").into(),
    }
}

/// An issued certificate or TC as a PDF, in English and Hindi as on paper.
pub async fn certificate(p: &CertificatePage, school: Letterhead) -> Res<Vec<u8>> {
    let data = serde_json::to_vec(&certificate_printed(p, &school)).map_err(internal)?;
    made(Document {
        main: Source::new(*MAIN, CERTIFICATE.into()),
        data: Bytes::new(data),
        logo: school.logo.map(Bytes::new),
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_those_of_the_app() {
        let read = |lang: &str| {
            let path = format!(
                "{}/../../packages/shared/src/{lang}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let all: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            all["results"].clone()
        };
        let (en, hi) = (read("en"), read("hi"));
        for (key, our_en, our_hi) in TEXTS {
            assert_eq!(en[key], *our_en, "en {key}");
            assert_eq!(hi[key], *our_hi, "hi {key}");
        }
    }

    /// Every text a PDF says it shows: what its fonts map their letters to (`ToUnicode`).
    pub(crate) fn letters_of(pdf: &[u8]) -> String {
        use std::io::Read;
        let mut out = String::new();
        let mut rest = pdf;
        while let Some(at) = find(rest, b"stream") {
            let after = &rest[at + 6..];
            let start = after.iter().position(|b| *b == b'\n').map_or(0, |p| p + 1);
            let Some(end) = find(&after[start..], b"endstream") else {
                break;
            };
            let body = &after[start..start + end];
            let mut text = vec![];
            let opened = flate2::read::ZlibDecoder::new(body)
                .read_to_end(&mut text)
                .is_ok();
            let text = if opened { text } else { body.to_vec() };
            let text = String::from_utf8_lossy(&text);
            if text.contains("beginbfchar") || text.contains("beginbfrange") {
                for hex in text.split('<').filter_map(|p| p.split('>').next()) {
                    let units: Vec<u16> = (0..hex.len() / 4)
                        .filter_map(|i| u16::from_str_radix(hex.get(i * 4..i * 4 + 4)?, 16).ok())
                        .collect();
                    out.extend(char::decode_utf16(units).filter_map(Result::ok));
                }
            }
            rest = &after[start + end + 9..];
        }
        out
    }

    fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
        hay.windows(needle.len()).position(|w| w == needle)
    }

    #[tokio::test]
    async fn a_report_card_in_hindi_has_its_letters() {
        use crate::report_cards::*;
        use std::str::FromStr;
        let d = |s| Some(Decimal::from_str(s).unwrap());
        let part = CardPart {
            part: String::new(),
            max_marks: d("100"),
            marks: d("85"),
            ..Default::default()
        };
        let card = Card {
            kind: CardKind::Exam,
            school: "Model School".into(),
            school_hi: Some("मॉडल स्कूल".into()),
            year: "2026-27".into(),
            title: "Half-yearly".into(),
            title_hi: Some("अर्धवार्षिक".into()),
            student: "Aarav #panic() [x]".into(),
            student_hi: Some("आरव शर्मा".into()),
            admission_no: "1001".into(),
            roll_no: Some(4),
            class_name: "5".into(),
            section_name: "A".into(),
            exams: vec![CardExam {
                name: "Half-yearly".into(),
                name_hi: None,
                weight: Decimal::ONE_HUNDRED,
            }],
            subjects: vec![CardSubject {
                subject: "Hindi".into(),
                subject_hi: Some("हिंदी".into()),
                exams: vec![CardSubjectExam {
                    parts: vec![part],
                    marks: d("85"),
                    max_marks: d("100"),
                    grade: Some("A2".into()),
                }],
                percent: d("85"),
                grade: Some("A2".into()),
                passed: Some(true),
            }],
            total: d("85"),
            max_total: d("100"),
            percent: d("85"),
            grade: Some("A2".into()),
            passed: true,
            remark: Some("मेहनती".into()),
        };
        let hindi = report_card(&card, Lang::Hi, None).await.unwrap();
        assert!(hindi.starts_with(b"%PDF"));
        let letters = letters_of(&hindi);
        for word in ["आरव शर्मा", "हिंदी", "रिपोर्ट कार्ड", "मेहनती"]
        {
            for c in word.chars().filter(|c| !c.is_whitespace()) {
                assert!(letters.contains(c), "{c} of {word} is not in the PDF");
            }
        }
        // In English the names stay as written, also what looks like Typst
        let english = report_card(&card, Lang::En, None).await.unwrap();
        let letters = letters_of(&english);
        for c in "Aarav#panic()[x]Report card"
            .chars()
            .filter(|c| !c.is_whitespace())
        {
            assert!(letters.contains(c), "{c} is not in the PDF");
        }
        assert!(!letters.contains('आ'));
    }

    #[test]
    fn shared_texts_are_those_of_the_app() {
        let read = |lang: &str| {
            let path = format!(
                "{}/../../packages/shared/src/{lang}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let all: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            all
        };
        let (en, hi) = (read("en"), read("hi"));
        let at = |all: &serde_json::Value, path: &str| {
            let mut v = all;
            for key in path.split('.') {
                v = &v[key];
            }
            v.clone()
        };
        for (path, our_en, our_hi) in SHARED {
            assert_eq!(at(&en, path), *our_en, "en {path}");
            assert_eq!(at(&hi, path), *our_hi, "hi {path}");
        }
    }

    #[test]
    fn rupees_are_written_as_in_india() {
        use std::str::FromStr;
        let r = |s| rupees(Decimal::from_str(s).unwrap());
        assert_eq!(r("0"), "₹0");
        assert_eq!(r("500"), "₹500");
        assert_eq!(r("5000"), "₹5,000");
        assert_eq!(r("120000"), "₹1,20,000");
        assert_eq!(r("12345678.5"), "₹1,23,45,678.50");
        assert_eq!(r("-1200"), "−₹1,200");
    }

    #[test]
    fn a_due_names_its_months() {
        use crate::models::FeeCycle;
        let on = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(
            period(Lang::En, FeeCycle::Monthly, on("2026-04-01")),
            "April 2026"
        );
        assert_eq!(
            period(Lang::Hi, FeeCycle::Quarterly, on("2026-11-01")),
            "नवंबर 2026 - जनवरी 2027"
        );
        assert_eq!(
            period(Lang::En, FeeCycle::Yearly, on("2026-04-01")),
            "Yearly"
        );
    }

    fn head() -> Letterhead {
        Letterhead {
            name: "Model School".into(),
            name_hi: Some("मॉडल स्कूल".into()),
            line: "Main Road, Jaipur, CBSE".into(),
            logo: None,
        }
    }

    #[tokio::test]
    async fn a_receipt_in_hindi_has_its_letters() {
        use crate::fee_desk::{Receipt, ReceiptLine};
        use crate::models::{FeeCycle, PaymentMode};
        let on = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let r = Receipt {
            id: 1,
            receipt_no: "R-2026-27-0001".into(),
            payment_id: 1,
            student_id: 1,
            admission_no: "1001".into(),
            name: "Aarav #panic()".into(),
            name_hi: Some("आरव".into()),
            section_name: Some("5-A".into()),
            paid_on: on("2026-05-02"),
            amount: Decimal::from(12200),
            mode: PaymentMode::Cheque,
            reference: Some("004512".into()),
            received_by: Some("Office".into()),
            lines: vec![ReceiptLine {
                head: "Tuition".into(),
                head_hi: Some("शिक्षण शुल्क".into()),
                cycle: FeeCycle::Yearly,
                period_start: on("2026-04-01"),
                amount: Decimal::from(12200),
                late_fee: Decimal::from(200),
            }],
            to_pay_today: Decimal::ZERO,
            cancelled_at: Some(Utc::now()),
            cancel_reason: None,
            created_at: Utc::now(),
        };
        let hindi = receipt(&r, Lang::Hi, head()).await.unwrap();
        assert!(hindi.starts_with(b"%PDF"));
        let letters = letters_of(&hindi);
        for word in ["आरव", "शिक्षण शुल्क", "फ़ीस रसीद", "रद्द", "₹12,200", "चेक"]
        {
            for c in word.chars().filter(|c| !c.is_whitespace()) {
                assert!(letters.contains(c), "{c} of {word} is not in the PDF");
            }
        }
        let english = letters_of(&receipt(&r, Lang::En, head()).await.unwrap());
        for c in "Aarav#panic()Fee receiptCancelled"
            .chars()
            .filter(|c| !c.is_whitespace())
        {
            assert!(english.contains(c), "{c} is not in the PDF");
        }
    }

    #[tokio::test]
    async fn a_tc_is_printed_in_both_languages() {
        use crate::certificates::{
            CertificatePage, CertificateRow, CertificateSchool, ParentNamed,
        };
        use crate::models::{CertificateKind, CertificateState};
        let on = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let row = CertificateRow {
            id: 1,
            kind: CertificateKind::Tc,
            purpose: "Moving to Delhi".into(),
            state: CertificateState::Issued,
            number: Some("TC-2026-27-001".into()),
            student: crate::requests::DeskStudent {
                id: 1,
                admission_no: "1001".into(),
                name: "Aarav".into(),
                name_hi: Some("आरव".into()),
                status: "LEFT".into(),
                class_name: Some("5".into()),
                section_name: Some("A".into()),
            },
            asked_by: "Geeta".into(),
            asked_by_family: true,
            created_at: Utc::now(),
            decided_by: Some("Office".into()),
            decided_at: Some(Utc::now()),
            note: None,
            dues_reason: None,
            version: String::new(),
        };
        let page = CertificatePage {
            row,
            school: CertificateSchool {
                name: "Model School".into(),
                name_hi: None,
                address: None,
                district: None,
                board: "CBSE".into(),
            },
            date_of_birth: Some(on("2016-08-15")),
            gender: None,
            admitted_on: Some(on("2021-04-01")),
            left_on: Some(on("2027-01-02")),
            parents: vec![ParentNamed {
                relation: "MOTHER".into(),
                name: "Geeta".into(),
            }],
            last_class: Some("5-A".into()),
            last_year: Some("2026-27".into()),
            fees_open: false,
        };
        let pdf = certificate(&page, head()).await.unwrap();
        let letters = letters_of(&pdf);
        for word in [
            "TRANSFER",
            "स्थानांतरण",
            "माता",
            "Moving to Delhi",
            "15/08/2016",
            "TC-2026-27-001",
        ] {
            for c in word.chars().filter(|c| !c.is_whitespace()) {
                assert!(letters.contains(c), "{c} of {word} is not in the PDF");
            }
        }
    }

    #[test]
    fn marks_are_read_without_zeros() {
        use std::str::FromStr;
        let d = |s| Decimal::from_str(s).unwrap();
        assert_eq!(marks(d("41.50")), "41.5");
        assert_eq!(marks(d("100.00")), "100");
        assert_eq!(marks(d("0")), "0");
    }
}
