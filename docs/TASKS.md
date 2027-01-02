# ProjectVidya: task list

Use this tracker to pick remaining work and record its status. Feature documents contain the detailed rules and acceptance checks. “In progress” and “CI pending” are not complete. Owner screen checks and live provider setup stay separate from application implementation.

## Current work

| Status | Task | Branch or pull request |
| --- | --- | --- |
| Merged | Open as another user | PR #41; full CI passed |
| Merged | Homework photo attachments, teacher uploads and family viewing | PR #42; full CI passed |
| Merged | Driver trip start reminder | PR #43; full CI passed |
| Merged | Per-school monthly billing price | PR #45; full CI passed |
| Merged | Library catalog, lending, returns and family loans | PR #47; full CI passed |
| In review | PTM booking and cancellation, including a school year change | PR #49 on `ptm`, final checks pending |
| In review | Push notification delivery | Draft PR #48; Android registration and a durable demo worker, with live Firebase delivery pending |
| In review | Events and photo albums | Branch `events` |
| Merged | Subject syllabus and exam chapters | PR #44 |
| Merged | Family requests, certificates and transfer certificates | PR #39 |
| In progress | Admissions merged; new school year active | PR #50 merged; PR #52 active, including syllabus retry checks |
| Merged | Fee receipt and certificate PDFs, class tests on the panel, copying a gradebook's set-up | PR #54 |

## Application work

### Open as another user

- [x] Server rules, scoped read-only access, session ending, audit record and notification are implemented on PR #41.
- [x] Complete CI and merge PR #41.
- [ ] Review staff preview and session history in the school panel, and student and family previews on Android.

See [Phase 1 redesign, step 7](PHASE_1_REDESIGN.md#3-open-as-another-user).

### Homework photos

- [x] Complete CI and merge PR #42.
- [ ] Confirm teacher upload, edit and removal, authenticated family viewing, and the three-photo / 5 MiB limits.

See [Homework](ASSIGNMENTS.md).

### Driver reminder and bus alerts

- [x] Complete CI and merge PR #43; server and mobile tests cover assignment and one reminder per trip.
- [ ] Review reminder delivery on an Android device.
- [ ] Add the documented child-get-off and bus-reached-school alerts, with the same opt-in, trip and once-per-run rules as existing bus alerts.
- [ ] Add the missing alert control for a driver whose own child rides that driver's trip.
- [ ] Consider ETA only after speed and road-route inputs are specified; it needs road data and is not part of the reminder.

See [Bus stops](BUS_STOPS.md). Closed-app delivery depends on push work below.

### Push delivery

- [ ] Implement demo-mode push registration, send, token refresh/removal and failure handling for existing notification kinds, while preserving school, recipient and permission scoping.
- [ ] Cover attendance alerts, homework/request messages and existing bus alerts. Keep polling as the fallback when push is unavailable.
- [ ] Add configured Firebase delivery and test closed-app delivery after the owner creates the Firebase project and supplies server/app configuration.

The demo implementation can proceed before account setup. Live device delivery is a separate provider-dependent check. See [Resources](RESOURCES.md), [Attendance](ATTENDANCE.md) and [Bus stops](BUS_STOPS.md).

### Fees and billing

- [ ] Add audited correction paths for a paid Vidya bill and bill cancellation, preserving invoice history and one-bill-per-school/month rules.
- [ ] Implement payment-provider demo mode: fee order creation, checkout handoff, signature-verified and idempotent webhook credit, and family receipt visibility.
- [ ] Add autopay mandate setup and recurring fee collection after the payment path; keep each school's mandate and status isolated.
- [ ] Add settlement import/reconciliation so the school can match provider transfers, fees and included payments.
- [x] Render fee receipt PDFs from their existing records (PR #54).
- [ ] Render Vidya invoice PDFs from their existing records.
- [ ] Add optional SMS only after the owner provisions a DLT-registered sender and chooses a provider; do not make SMS a prerequisite for in-app messages.

Demo-mode provider implementation may proceed without live credentials. Real payments, recurring debit and settlement delivery require each school’s Razorpay account/KYC and provider configuration. See [Fees](FEES.md), [Billing](BILLING.md) and [Resources](RESOURCES.md).

### Files and document output

- [ ] Add attachments and read receipts for notices and student leave, with authenticated downloads and the same tenant and recipient scoping as the parent records.
- [x] Add PDFs for fee receipts, certificates and transfer certificates (PR #54).
- [ ] Add a PDF of Vidya bills. Use the existing document/PDF foundation and preserve Hindi/English output.
- [ ] Add a storage sweep for files left without a database row after a failed save.

See [Files and PDF](FILES.md), [Fees](FEES.md), [Certificates](CERTIFICATES.md) and [Billing](BILLING.md). Local development does not need an S3 account; the production bucket/provider is a launch setup item.

### Syllabus progress

- [ ] Add chapter completion tracking for a child, limited to that child’s class, subjects and exam/year syllabus.
- [ ] Notify the appropriate families when a syllabus list changes, without exposing another child’s progress or unrelated class data.
- [ ] Decide whether progress is marked by students, teachers, or both before implementing write permissions and UI.

See [Syllabus](SYLLABUS.md), which currently specifies chapter lists and read access but explicitly leaves progress and change messages unbuilt.

### Support and school setup

- [ ] Finish integration of [PTM](PTM.md) in PR #49 and verify booking, cancellation, capacity, access and reminders.
- [x] Admissions and applicant-to-student conversion merged through PR #50. See [Admissions](ADMISSIONS.md).
- [ ] Complete the new school year flow in PR #52.
- [ ] Define and implement UDISE+ export against the required current school/year format and validation rules.
- [ ] Finish school branding review and specify the paid study-content scope, licensing and plan price before building content distribution.

Family requests, certificates, admissions and the library are merged. PTM and the new school year remain active. UDISE+ still needs field and format requirements. See [Plan](PLAN.md), [Requests](REQUESTS.md), [Syllabus](SYLLABUS.md) and [Legal questions](LEGAL_TO_CONFIRM.md).

## Phase inventory

| Phase | Status | Remaining work |
| --- | --- | --- |
| 1. Base | Built | — |
| 1. Redesign | All 7 steps merged | Complete the panel and Android owner review. See [Phase 1 redesign](PHASE_1_REDESIGN.md). |
| 2. School setup | Core setup, class subjects and student/staff photos built; billing price PR #45 is merged | Branding and study-content decisions; school billing price is merged; other plan pricing remains. See [Class subjects](CLASS_SUBJECTS.md), [Files](FILES.md) and [Billing](BILLING.md). |
| 3. Mobile app | Android built | Choose app ID prefix and finish store setup before first upload. |
| Notifications | In-app inbox/polling built | Demo push implementation, then Firebase account configuration and delivery test. |
| 4. Every day | Attendance, calendar, timetable, homework and phone homes built | Homework photos PR #42 is merged; notice/student-leave attachments and read receipts; push delivery and any fixes found in owner review. |
| 5. Buses | Live tracking, stops and alerts built | Start reminder PR #43 is merged; remaining bus alerts are listed above. |
| 6. Money | Fee records and Vidya billing built | Billing price PR #45 is merged; payment demo, autopay, settlement, corrections, cancellations and PDFs; live provider setup separately. |
| 7. Support | Family requests, certificates, TC and syllabus merged | PTM scheduling and syllabus progress/messages. |
| 8. More | Staff attendance, leave, payroll, admissions and library merged | UDISE+ requirements/implementation; new school year PR #52. |
| 9. Launch | Not started | Production hosting, backups, security/load checks and store release; see [Resources](RESOURCES.md) and [Legal questions](LEGAL_TO_CONFIRM.md). |

## Owner and provider checks

These are not implementation completion criteria and must not be marked done by an agent without the relevant person or account:

- [ ] Owner reviews the built screens and Hindi text below, then records fixes in the feature document.
- [ ] Owner reviews the OpenAs panel and Android screens (step 7 above).
- [ ] School accountant verifies payroll rates and rules before real payroll use. See [Payroll](PAYROLL.md).
- [ ] Configure Firebase and verify closed-app push delivery on a real device.
- [ ] Each school completes Razorpay onboarding/KYC and enables the provider features needed for live fee payments/autopay.
- [ ] Owner chooses production S3-compatible storage, provisions the domain/server/backups and supplies the app ID prefix/store accounts.
- [ ] Resolve legal/accounting questions in [LEGAL_TO_CONFIRM.md](LEGAL_TO_CONFIRM.md) before real schools use the affected features.

### Built features awaiting owner screen review

- [ ] [Gradebook](GRADEBOOK.md), [report cards](REPORT_CARDS.md), and [class tests](CLASS_TESTS.md)
- [ ] [Class subjects](CLASS_SUBJECTS.md), [student leave](STUDENT_LEAVE.md), [phone homes](PHONE_HOMES.md), and [panel office](PANEL_OFFICE.md)
- [ ] [Staff attendance](STAFF_ATTENDANCE.md), [staff leave](STAFF_LEAVE.md), and [payroll](PAYROLL.md)
- [ ] [Fees](FEES.md), [platform billing](BILLING.md), [files and report-card PDF](FILES.md), and [bus stops](BUS_STOPS.md)
- [ ] [Family requests](REQUESTS.md), [certificates and TC](CERTIFICATES.md), and [syllabus](SYLLABUS.md)
- [ ] [Admissions](ADMISSIONS.md) and [the new school year](NEW_YEAR.md)

## Recommended next task

Complete the security review and integration of demo-mode push delivery, which improves several existing features at once. Continue with the payment demo path and the remaining application checklist above; complete live provider checks only after accounts are configured.
