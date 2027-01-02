# ProjectVidya: plan

See [TASKS.md](TASKS.md) for completed work, open tasks and manual checks.

Status: **Phases 1 and 3 are done**, and the first part of phase 2. You asked for the mobile app before the school set-up. On 27/12/2026 you asked for 7 changes to phase 1. They are planned in [PHASE_1_REDESIGN.md](PHASE_1_REDESIGN.md) and built one by one, each after your yes. **Built: step 1, permissions as switches, step 2, modules by plan, step 3, student codes, and step 4, parent links.** Step 5, the gradebook, and step 6, report cards, are also built. Step 7, opening as another user, is merged through PR #41; manual screen review is pending. On 28/12/2026 you put **attendance** before them, and its first version is built: [ATTENDANCE.md](ATTENDANCE.md). Then you asked for the calendar with holidays, the timetable and assignments, in this order. All three are built in a first version: [CALENDAR.md](CALENDAR.md), [TIMETABLE.md](TIMETABLE.md) and [ASSIGNMENTS.md](ASSIGNMENTS.md). On 31/12/2026 assignments became **Homework** for people, with a daily diary for families. **Staff attendance**, the first part of the group Staff, is built in a first version too, and so are **staff leave and substitute teachers**. The pages of both were not yet seen on a screen: [STAFF_ATTENDANCE.md](STAFF_ATTENDANCE.md) and [STAFF_LEAVE.md](STAFF_LEAVE.md). The panel home is a to-do list since 31/12/2026, with a set-up checklist and a code slip: [PANEL_OFFICE.md](PANEL_OFFICE.md). On 31/12/2026 **fees records** were built (server first, screens after): [FEES.md](FEES.md); online payment is not. Photos of students and staff, and the report card as a PDF with the logo, are built since 31/12/2026: [FILES.md](FILES.md). On 02/01/2027 fee receipts and certificates came as PDFs too, class tests on the panel, and copying a gradebook's set-up ([GRADEBOOK.md](GRADEBOOK.md)). On 1/1/2027 the super panel got a page to add a school and **Vidya's own monthly bill** to each school: [BILLING.md](BILLING.md). The full schema is in [0001_init.sql](../apps/api/migrations/0001_init.sql). Services and costs: [RESOURCES.md](RESOURCES.md).

**Payroll**, the third part of the group Staff, is built in a first version, its pages not yet seen on a screen: [PAYROLL.md](PAYROLL.md). The accountant of a school has to check it before anybody is paid with it.

## 1. Architecture

```mermaid
flowchart LR
  M["One app for all schools<br/>+ own apps as a paid extra<br/>Expo, React Native"] --> A
  W["Web panels<br/>/admin and /super<br/>React, Vite"] --> A
  A["Rust API /api/v1<br/>Axum"] --> DB[("MySQL 8<br/>data + job queue")]
  A --> S["Private files<br/>S3 / MinIO"]
  J["Job worker<br/>same Rust program"] --> DB
  J --> S
  J --> P["Push, SMS, WhatsApp"]
  A --> R["Razorpay<br/>each school's own account"]
```

### Your stack, with Rust as the backend

Rust replaces NestJS. The parts of the brief that only work with Node need a Rust equivalent. Everything not listed stays as you wrote it.

| Brief | Becomes | Why |
| --- | --- | --- |
| NestJS | Axum 0.8 | Same as ProjectSafar |
| Prisma + migrations | SeaORM 2, migrations in plain SQL | An ORM, so almost no raw SQL, and one place to add the school filter |
| BullMQ + Redis | `jobs` table in MySQL | BullMQ is Node only. Built when the first job is needed |
| Swagger from NestJS | `utoipa` + Swagger UI | Written from the Rust types |
| Shared Zod schemas used by the server | Server checks in Rust. TypeScript types are generated from Swagger into `packages/shared`, next to the Zod form schemas | App, web and server cannot drift apart: a changed field fails the type check |
| PDF | Typst with Noto Sans Devanagari | Joins Hindi letters correctly, no browser on the server |
| Excel | `calamine` reads, `rust_xlsxwriter` writes | |

### Keeping schools apart: four layers

1. **Token.** The school comes only from the verified token. No request type has a `school_id` field.
2. **Code.** A request handler never gets the plain database connection. It gets `SchoolDb`, made only from a verified token (or from a job's own school), and that adds `school_id` to every read, change, insert and delete. A handler without it does not compile.
3. **Database.** Links between school tables use `(school_id, id)`. MySQL itself refuses an ABC student in an XYZ class, even if the code has a mistake.
4. **Tests.** Every endpoint is listed in one test that calls it as an ABC user with XYZ ids. A new endpoint missing from that list fails the test.

File paths start with `schools/<school_id>/` and jobs carry their school. Super Admin has its own tables, token type, login and routes. A school token is refused there, and the other way round.

### Login

Parents and staff: ID and password. Students: a random code only. No OTP, so no cost for each login. You chose this on 25/12/2026, and the code for students on 27/12/2026. How the codes work: [PHASE_1_REDESIGN.md](PHASE_1_REDESIGN.md#1-students-log-in-with-a-code).

| Who | What they log in with |
| --- | --- |
| Student | A code of 8 signs such as `K7M4XPA2`, only in the app. No ID and no password |
| Parent | A number of 6 digits or the mobile number, with a password. One login for all children in the school |
| Teacher, driver, admin, principal, accountant, other staff | The same: a number of 6 digits and a password. An authenticator code can be switched on |
| Super Admin | Email, password, authenticator code always |

Nobody types a school, in the app or on the web: numbers and codes are random and there only once on the whole platform, so they say which school it is. Somebody who works at two schools has two numbers. There are 900,000 numbers with 6 digits; when they get full, new ones get 7 by themselves. The staff ID and P + student ID stay as names in the school's lists. Passwords come from the Excel file or are made at random, and must be changed at the first login. Forgotten: the person asks in the app, the office checks who it is and gives a new one. Five wrong tries from one place stop that number there for 15 minutes.

Parents may type their mobile number instead, with the same password. It opens only a login that is a parent and nothing else: whoever also works at the school uses the number of 6 digits. Two parents may share a phone, and one may have children at two schools. Then the password decides, and when it fits several the person chooses. A mobile number is no password.

Access token 15 minutes, refresh token 30 days, for parents 6 months, and changed on every use: who opens the app within that time stays logged in. A new password or a block ends it at once. If an old refresh token is used again, that login is closed on the spot.

### Look

White background, black text, saffron `#CC4A00` with white text on it, light mode only. This is the saffron ProjectSafar uses now. White on it has a contrast of 4.6, above the 4.5 needed for easy reading. No pale tints. Both web panels always look like this. The phone app is different, as you decided on 25/12/2026: white page, black glass buttons, and a living sky that follows the clock on top; the school's own colour is only in the icon and the start picture, and the app is not built with a colour on which white is hard to read.

## 2. Database

79 tables. An earlier version with 70 was loaded into a real MySQL 8.0.46 and given 15 wrong rows, such as an XYZ student in an ABC class, a double-tapped payment, a payment reversed twice and one teacher in two rooms. MySQL refused all 15. The bus and autopay tables came later and get the same test in their phases.

```mermaid
erDiagram
  schools ||--o{ users : has
  schools ||--|| subscriptions : "pays platform"
  subscriptions }o--|| plans : on
  users ||--o{ user_roles : has
  users ||--o| teachers : "may be"
  users ||--o| staff_members : "may be"
  staff_members ||--o{ staff_attendance : ""
  staff_members ||--o{ staff_leaves : ""
  leave_types ||--o{ staff_leaves : ""
  users ||--o{ guardians : "may be"
  users ||--o| students : "may be"
  students ||--o{ student_guardians : ""
  guardians ||--o{ student_guardians : ""
  students ||--o{ student_enrollments : "one per year"
  academic_years ||--o{ student_enrollments : ""
  classes ||--o{ sections : ""
  sections ||--o{ student_enrollments : ""
  teachers ||--o{ teacher_assignments : ""
  sections ||--o{ teacher_assignments : ""
  student_enrollments ||--o{ attendance : ""
  student_enrollments ||--o{ student_fees : owes
  fee_structures ||--o{ student_fees : ""
  payments ||--o{ payment_allocations : ""
  student_fees ||--o{ payment_allocations : ""
  payments ||--o| receipts : ""
  exams ||--o{ exam_subjects : ""
  exam_subjects ||--o{ marks : ""
  student_enrollments ||--o{ marks : ""
  exams ||--o{ published_results : ""
  notifications ||--o{ notification_deliveries : ""
  staff_members ||--o{ salaries : ""
  payroll_runs ||--o{ payslips : ""
  staff_members ||--o{ payslips : ""
```

Tables added to your list, and why:

| Added | Why |
| --- | --- |
| `super_refresh_tokens`, `super_audit_logs` | Super Admin stays fully apart from schools |
| `school_settings` | Fee cap, quiet hours, alert delay: changeable without new code |
| `attendance_syncs` | A late retry from an offline phone cannot undo a correction |
| `student_optional_fees` | Who takes transport, and at what price |
| `payment_orders`, `payment_order_items`, `payment_webhook_events`, `platform_webhook_events` | An online attempt becomes a payment only after the signature is checked, and once only |
| `number_sequences` | Receipt numbers when two payments happen together |
| `timetable_periods`, `grade_scales`, `grade_bands`, `report_card_templates` | Needed by timetable, grades and editable report cards |
| `homework_files`, `homework_submission_files` | Several photos on one homework |
| `message_templates` | SMS and WhatsApp accept only approved texts |
| `data_requests` | Families asking for export, correction or deletion |
| `login_attempts`, `password_requests` | Slowing down guessing, and the office's list of forgotten passwords |
| `buses`, `bus_trips`, `bus_stops`, `bus_students`, `bus_runs`, `bus_locations` | Bus tracking with the driver's phone and set hours |
| `fee_mandates`, `settlements` | Autopay, and what reached the school's bank |
| `app_builds`, `jobs` | App details in Super Admin, and background work |

The redesign adds tables, not counted in the 79. For permissions there are three: `access_roles`, `access_role_permissions` and `user_permissions`. For modules two: `plan_features` and `school_hidden_features`. For student codes two: `student_codes` and `student_code_phones`. Staff attendance adds four: `staff_members`, `staff_breaks`, `staff_attendance` and `staff_attendance_saves`. Staff leave adds four: `leave_types`, `leave_entitlements`, `staff_leaves` and `lesson_substitutes`. Those for gradebooks, report cards and "open as" come with their steps, see [PHASE_1_REDESIGN.md](PHASE_1_REDESIGN.md).

Payroll adds twelve: `payroll_rules`, which is one list for all schools, and for each school `payroll_settings`, `salaries`, `salary_parts`, `pay_details`, `pay_extras`, `advances`, `advance_returns`, `payroll_runs`, `payslips`, `advance_cuts` and `pay_by_hand`.

Two rules to know:

- **Results stay hidden by design.** Parents and students read only `published_results`, never `marks`. The redesign turns that table into `report_cards` and keeps the rule.
- **A deletion request removes personal details, not payments.** Name, photo, phone and IDs are cleared. Payment rows stay, because you asked that payments are never deleted. How long to keep what goes into `LEGAL_TO_CONFIRM.md`.

## 3. Folders

```
apps/api/        Rust server: migrations/, src/ (one file per feature), tests/api.rs
apps/web/        React: src/admin, src/super, src/common, src/components/ui (shadcn)
apps/mobile/     Expo app: src/app (screens), src/ui.tsx, schools/ (one folder per school)
packages/shared/ API types, login client, Hindi and English texts
scripts/         dev.sh, test.sh, types.sh, mysql.sh
docs/            PLAN, PHASE_1_REDESIGN, RESOURCES, LEGAL_TO_CONFIRM, and one for each part: ATTENDANCE,
                 CALENDAR, TIMETABLE, ASSIGNMENTS, STAFF_ATTENDANCE, STAFF_LEAVE,
                 PAYROLL
```

## 4. Phases

[Parent-teacher meetings](PTM.md) are in integration testing on branch `ptm` (PR #49). The library catalog and loans merged in PR #47. See [the task tracker](TASKS.md) for current status.

On 01/01/2027, the owner authorized continuing the remaining application tasks. Provider integrations use demo mode until accounts are configured. The task checklist is maintained in [TASKS.md](TASKS.md); live rollout and owner reviews remain separate checks.

| Phase | Content |
| --- | --- |
| **1. Base (done)** | Server, separate schools, login, roles, Excel upload, school panel, Super Admin panel, Hindi and English |
| **1. Redesign (all 7 steps built)** | Done: permissions as switches, teachers open only their own classes, modules by plan, student login with a code, parents linked to students. Also done: a gradebook for each class with earlier years (built on 31/12/2026, see [GRADEBOOK.md](GRADEBOOK.md)), a report card for each student (built on 31/12/2026, with class tests, see [REPORT_CARDS.md](REPORT_CARDS.md) and [CLASS_TESTS.md](CLASS_TESTS.md)). Step 7, open as another user, is merged through PR #41; manual screen review is pending. See [PHASE_1_REDESIGN.md](PHASE_1_REDESIGN.md) |
| **2. School set-up (first part done)** | Done: school years, classes, sections, subjects, which teacher teaches what, adding and changing one student or staff member by hand, students and staff who leave or come back, moving to the next class. Also done: class and student subjects ([CLASS_SUBJECTS.md](CLASS_SUBJECTS.md)) and student and staff photos ([FILES.md](FILES.md)). Left: review the remaining school branding work, study content as a priced extra, and plan pricing |
| **3. Mobile app (done, Android)** | React Native app with each school's name, icon and colour; login, first password, forgot password; home screens for parent, student, teacher, driver and office; Hindi and English |
| **Notifications (done early, you asked for it)** | The admin sends to everyone, students, parents, teachers, or chosen IDs, typed or from Excel; bell and phone alert in the app; how many have seen it |
| **4. Every day (attendance, calendar, timetable, assignments done)** | Done: attendance, also without internet, see [ATTENDANCE.md](ATTENDANCE.md), the calendar with holidays, see [CALENDAR.md](CALENDAR.md), the timetable, see [TIMETABLE.md](TIMETABLE.md), and homework with its daily diary, see [ASSIGNMENTS.md](ASSIGNMENTS.md). Leave of a student is built too (31/12/2026), see [STUDENT_LEAVE.md](STUDENT_LEAVE.md). The phone homes follow the proposed prototype (31/12/2026): Today card, child switch, next lesson with its buttons, homes for two roles, see [PHONE_HOMES.md](PHONE_HOMES.md). Left: files with homework, notices, instant push with Firebase |
| **5. Buses** | Driver starts and stops, the office sets the hours, and the office and parents see the bus on a map. Stops with times, boarding, the "bus is near" message, and a phone reminder for the driver at the scheduled start are built. See [BUS_STOPS.md](BUS_STOPS.md) |
| **6. Money (fees records and your monthly bill done)** | Done: fees records with receipts, see [FEES.md](FEES.md), and your monthly bill to each school, made and marked paid by hand on the super panel (1/1/2027), see [BILLING.md](BILLING.md). Left: online payment, autopay, settlement |
| **7. Support (requests and certificates done)** | Parents' requests and certificates with the TC are built (01/01/2027), see [REQUESTS.md](REQUESTS.md) and [CERTIFICATES.md](CERTIFICATES.md). The syllabus of each class is built too, see [SYLLABUS.md](SYLLABUS.md). Events of the calendar with photo albums are built too (02/01/2027), see [EVENTS.md](EVENTS.md). Left: meetings (PTM). Marks and report cards moved to the redesign of phase 1 on 27/12/2026 |
| **8. More, you choose (staff attendance, leave and payroll done)** | Done: staff attendance, see [STAFF_ATTENDANCE.md](STAFF_ATTENDANCE.md), leave of the staff with substitute teachers, see [STAFF_LEAVE.md](STAFF_LEAVE.md), and payroll, see [PAYROLL.md](PAYROLL.md). The library catalog and loans are implemented on `school-library`, pending merge. Admissions, from the enquiry to the student, are built too (01/01/2027), see [ADMISSIONS.md](ADMISSIONS.md), and the new school year in six steps with repeatable syllabus copying on `new-school-year`, pending merge. See [NEW_YEAR.md](NEW_YEAR.md). Left: UDISE+ export. Transfer certificates are built with the family desk, see [CERTIFICATES.md](CERTIFICATES.md) |
| **9. Launch** | Server, backups, security check, load test, store upload |

## 5. Decided

| Question | Decision |
| --- | --- |
| Server | Rust with Axum and SeaORM |
| Redis | Left out. Can be added when several servers are needed |
| Docker, 30/12/2026 | For development: `docker compose up` starts everything, so a Windows computer needs only Docker Desktop and Git. `npm run dev` still works without it. Production comes later |
| Demo schools | ABC black, XYZ dark green |
| App, 30/12/2026 | One shared app for all schools. After login it shows the name, logo and colour of the school. A school's own app stays possible as a paid extra |
| Testing the app, 30/12/2026 | A test app from GitHub, made only when somebody presses the button. It gets its code from the owner's computer over the Wi-Fi, after a scan of a QR code, and shows changes at once |
| Login, 25/12/2026 | ID and password for everybody. Still so for parents and staff |
| Login without a school, 30/12/2026 | Nobody types a school code. Parents and staff: a number of 6 digits and the password. Students: only their code, now with 8 signs, because it has to be the only one on the whole platform |
| Parents, 30/12/2026 | Can also log in with their mobile number, and stay logged in for 6 months without opening the app |
| Login of students, 27/12/2026 | A sign-in code only, about 6 letters and digits, random, which class teachers and the school office can look up. Replaces the line above for students. Built on 28/12/2026 |
| Changes to phase 1, 27/12/2026 | The 7 in [PHASE_1_REDESIGN.md](PHASE_1_REDESIGN.md) |
| Order of these changes, 28/12/2026 | Permissions first, "open as another user" last. Ready-made roles first, own roles of a school later |
| Attendance, 28/12/2026 | Before the gradebook. The class teacher marks, also without internet; families see each day and the month; the office corrects with a reason; parents of an absent child get a message in the app the same day |
| Calendar, timetable, assignments, 28/12/2026 | In this order, before the rest. All three built on 28/12/2026 |
| Start from the classes, 30/12/2026 | Everybody who works at a school starts from its classes, in the app and on the panel. The page of a class has assignments, attendance, students, timetable and what happened there. The gradebook comes next and gets its place on that page |
| Subjects of a class, 30/12/2026 | For each class and school year, copied at the new year. Optional subjects with the students who take them. Teacher assignments, lessons and homework only in a subject of the class. See [CLASS_SUBJECTS.md](CLASS_SUBJECTS.md) |
| Payroll | The office checks, the admin approves, the school pays from its own bank and notes it, staff see the payslip in the app. With advances, months in part and a final settlement. Without Excel reports. Built on 29/12/2026 |

Still needed from you before the first store upload: the start of the app IDs, such as `in.yourbrand.abcschool`. It cannot be changed after the first upload to a store. Each app shows only its school's name.
