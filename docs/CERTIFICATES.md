# Certificates and the TC: the plan

Status: **built** on 01/01/2027 (branch `family-desk`). The screens on the phone and the panel were not yet seen by you. It is part
of phase 7 "Support" and of phase 8 "transfer certificate" in [PLAN.md](PLAN.md). You said yes on 31/12/2026: "dont wait for my
approval after plan pick them", for the plan of wave 3 and its defaults. Module: `CERTIFICATES`, a part of the group Family desk
(`SUPPORT`).

## What was decided for you (each can change on your word)

| # | Question | Default |
| --- | --- | --- |
| 1 | Which certificates? | Bonafide, character, and the transfer certificate (TC). Each prints on a page of the panel, and comes as a PDF (below) |
| 2 | Who asks? | A parent in the app, for their own child who is still at the school, with what it is for (for a TC: why the child leaves). One of each kind at a time. Or the office makes one itself, such as "Issue TC" in the list of students |
| 3 | Who issues? | Those with "Issue certificates" (admin at the start). A TC also needs "Change students", because the student leaves with it |
| 4 | Numbers | Given when it is issued, one after the other for each kind and school year, without gaps: BC-2026-27-001 (Bonafide), CC-2026-27-001 (character), TC-2026-27-001 |
| 5 | A TC | Ends the student's place through the one way a student leaves (`byhand::leaves`): LEFT from today, the year ends as left, what waits is closed, and the logins of the student, and of parents with no other child here, are blocked. One TC per student |
| 6 | Fees still open | While the school keeps its fees in Vidya and the student owes something, the office sees so and can still issue the TC with a reason, which stays in the office (default of wave 3). Until the fee records are on main this check finds nothing |
| 7 | Saying no | With a note for the family, who gets a message and reads the note in the app |
| 8 | Messages | "Certificate ready: name" to the parent who asked, without number or purpose: it is collected at the office |

## Data

`certificate_requests` in migration `0029_family_desk.sql`; counters in `number_sequences` of 0001 (`bc:2026-27`, `cc:…`, `tc:…`).
The printed page takes the student's details as they are now: name, parents, admission no., birth date, admission date, the last
class, the date of leaving.

## As a PDF

Built on 02/01/2027 (branch `gaps`, stream S9 of the wave 3 plan; your yes of 31/12/2026: "dont wait for my approval after plan pick them"). An issued certificate or TC comes as a PDF in English and Hindi at once, as on paper: "Download PDF" in its box on the panel (`GET /certificates/{id}/pdf`, `ISSUE_CERTIFICATES`), and on the phone for the parents of the child (`POST /me/certificates/{id}/pdf-link`, a link that works once within five minutes). One that waits, was refused or taken back has none. Made fresh each time from what is stored, never kept.

## Screens

- Phone, parents: "Certificates": each child, what was asked and its state, and "Ask for a certificate".
- Panel: "Certificates and TC" in the menu (waiting and issued, Issue, Do not issue, Print, Make a certificate), "Issue TC" in the
  list of students, a to-do line "Certificates asked for: n".
