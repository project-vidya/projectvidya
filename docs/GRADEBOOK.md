# Gradebook and term exams

Status: **built** on 31/12/2026: the server (pull request #27) and the panel (branch `gradebook-panel`). The panel screens and the Hindi texts were not yet checked by the owner. This is step 5 of [PHASE_1_REDESIGN.md](PHASE_1_REDESIGN.md) (section 6, "A gradebook for each class", and "Earlier years, for all changes"). Report cards, class tests and marks on the phone come after it, each in its own file.

## What you decided

| Question | Decision |
| --- | --- |
| One gradebook for the class, or one per section? | One for the class and school year, so that all sections are measured the same way. A section is a page in it, a subject a sheet |
| Who enters marks? | The teacher of the subject in that section, on the panel or from Excel. A class teacher may enter every subject of the own section |
| Who checks? | The class teacher sees the whole page of the section and what is missing, and locks or gives a sheet back. The principal sees all and can lock too |
| Families | Never see marks. They see a report card once it is published (next step) |
| Earlier years | Only to look. A mistake found later is corrected by the school admin with a reason, which the log keeps |
| Marks | "Excused" beside "absent"; parts of a subject such as written and internal; subjects with a grade and no marks; marks only for a subject of the class and of the student |
| Year choice | On top of the panel, for the office and teachers |

## How it works

- `gradebooks`: one per class and year, with its grade scale and the class name as it was that year. `exams` belong to a gradebook (Half-yearly, Annual), with how much each counts. `exam_subjects`: each subject of an exam, one row per part (`part` is empty for the whole subject), with highest and passing marks, or none for a subject with grades only, and the day and times of the date sheet.
- `marks`: one row per part and student enrolment: marks, absent, excused, or a grade. The marks hang on the child's year, so a child who changes the section takes them along.
- `gradebook_sheets`: one subject of an exam in one section. It goes from **open** to **handed in** to **locked**. No row means open and never saved. Each save raises its `version`; a save that sends an older version is refused (`marks_changed`), so two teachers who save at the same moment lose no mark. Saves of one exam take turns on its row.
- Who may do what (`rights.rs`, module Exams): `SEE_MARKS` (teachers: the sections they teach, a class teacher every subject there), `ENTER_MARKS` (teachers: their own subjects), `LOCK_MARKS` (class teachers, the principal), `CORRECT_MARKS` (the admin), `MANAGE_EXAMS` (the admin: gradebooks, exams, subjects, grade scales, the date sheet).
- A locked sheet, and every sheet of an earlier year, changes only through `CORRECT_MARKS` with a reason. The log keeps the old and the new mark. The set-up of an earlier year does not change at all.
- Excel: `POST /imports/marks` with the columns Student ID, Part (empty without parts) and Marks (a number, AB, EX or a grade), only into an open sheet of the current year.
- Routes: `GET /gradebooks?year=`, `GET /gradebooks/{id}`, `PUT /classes/{id}/gradebook`, `POST /gradebooks/{id}/exams`, `PUT/DELETE /exams/{id}`, `PUT /exams/{id}/subjects`, `PUT /exams/{id}/date-sheet`, `GET /exams/{id}/sections/{section}`, `GET/PUT /exams/{id}/sections/{section}/subjects/{subject}`, `PUT .../state`, `GET/POST/PUT /grade-scales`.

## The panel

"Exams and marks" in the menu, for everybody with `SEE_MARKS`. On top the school year; an earlier one says "only looking".

- The classes of the year, each with its exams. The admin sets up a gradebook for a class, and keeps the grade scales.
- A gradebook: its exams, each with the date sheet and the marks of each section. The admin changes exams, subjects, parts and highest marks there.
- The page of a section: every subject that this person sees, with its state and how many students have marks.
- A sheet: roll number, name and a box for each part; Enter goes down to the next student. AB is absent, EX excused, a subject with grades only gets a choice. Save, hand in, lock or give back, and Excel (template and upload). A correction asks for the reason first.

## Copying a set-up

Built on 02/01/2027 (branch `gaps`, stream S9 of the wave 3 plan; your yes of 31/12/2026: "dont wait for my approval after plan pick them"). An empty gradebook (no exam yet) takes the set-up of another class of the same year, or of the same class in an earlier year: "Copy a set-up" under Exams and subjects. Copied are the exams with name, Hindi name and weight, their subjects in parts with highest and passing marks, and the grade scale. Never marks, sheets, days of the date sheet, report cards or the syllabus. A subject that the class does not have that year is left out and named. A gradebook with an exam refuses the copy (`not_empty`), and so does any other source (`copy_wrong`) and a year that is over (`year_closed`). Routes: `GET /gradebooks/{id}/copy-sources`, `POST /gradebooks/{id}/copy` (`MANAGE_EXAMS`).

## Left for later

- Report cards and publishing (step 6), class tests and term marks on the phone: built, see [REPORT_CARDS.md](REPORT_CARDS.md) and [CLASS_TESTS.md](CLASS_TESTS.md).
- The total of the year from the weights of the exams: on the report card of the whole year, see [REPORT_CARDS.md](REPORT_CARDS.md).
