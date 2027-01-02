# Fees records: the plan

Status: **built** on 31/12/2026 and 01/01/2027: the server (branch `fees-server`) and the screens (branch `fees-screens`): the panel page Fees (who has to pay, fee desk, set-up, a student's account, printable receipt), the phone pages Fees for families and Fee desk for the accountant. The screens on the phone and the panel were not yet seen by you. Part of phase 6 in [PLAN.md](PLAN.md), stream S1 of the wave 3 plan. You said yes on 31/12/2026: "dont wait for my approval after plan pick them", for every feature of that plan with the defaults below. Online payment (Razorpay, UPI in the app) is **not** built: it needs each school's own payment account first.

Schools keep their fees in Vidya: dues with a last day and a late fee, a fee desk for cash and other payments with receipts, reminders, and families seeing what to pay.

## Defaults, each can change on your word

| # | Question | Default |
| --- | --- | --- |
| 1 | What is billed? | Fee heads per school (Tuition, Transport…). A fee per class and year: cycle (monthly, quarterly, half-yearly, yearly, one time), amount and the day of the month to pay by (default 10). The office presses **Make dues** for a year: one due for every fee, period and student who has not left. Pressing it again adds only what is missing, such as a new student. A period that was over before a child came is not billed; a one-time fee always is |
| 2 | Optional fees | A head marked optional (transport) is billed only for the students ticked, each at the fee's amount or one of their own (0 is allowed). Who stops loses the dues of later periods that nobody has paid on |
| 3 | Late fee | After the last day plus grace days: a flat amount once, or so much a day up to a cap. It is worked out each time from the rule and the day, and written into the due only when a payment covers it. The rule can change after dues are made; cycle, amount and day cannot (give a concession instead) |
| 4 | Paying | Part payments allowed. A payment covers the oldest due first, with its late fee on the day it was paid. Cash, cheque (number), UPI or bank transfer received outside the app (reference/UTR). Never more than is left to pay. Up to 60 days back |
| 5 | Mistakes | Nothing is deleted. A wrong payment gets a **reversal**: the same amount below zero, at most once, and the receipt shows as cancelled with the reason (only the office sees the reason) |
| 6 | Concessions | Percent or flat, for one head or all, with a reason (up to 200 letters); who enters it approved it. It counts on every due of the year that nobody has paid on yet, made or made later |
| 7 | Receipts | One number per school and year without gaps: `R-2026-27-0001`. A printable page, and a PDF (below). A payment entered after the year changed, for a day of the old year, gets a number of the old year. The number is always given; the part Receipts only opens the pages |
| 8 | Reminders | By hand from the panel or the fee desk, as a message in the app to the parents, for what is due now or within 7 days. A parent gets at most one a day; brothers and sisters share one. It names the child and the last day, never an amount. No SMS, no automatic sending yet |
| 9 | Who | Families see their own children's dues and receipts. A student's own login never sees fees, and gets no fee message. Rights: See fees, Take fees at the fee desk, Set up fees. Start: admin all; accountant all three; principal See fees; others none |

## Rights and modules

- `SEE_FEES`: dues, receipts, the day's payments, every student's account. Whoever gives new passwords or links parents needs it too (a parent's login shows the children's fees); migration 0027 gives it to whoever had those rights for the whole school.
- `COLLECT_FEES` (needs See fees and See students): take a payment, send reminders.
- `MANAGE_FEES` (needs See fees, See school and See students): heads, fees of the classes, Make dues, concessions, reversals.
- Module **Fee records** has every route; the receipt pages need **Receipts** too.

## The server

- `fee_rules.rs` is the arithmetic without database: periods, late fee, concession, how a payment spreads, the receipt number. `packages/shared/src/fees.ts` repeats the late fee, the spreading and the receipt number with the same test cases.
- `fees.rs`: heads, fees of the classes, who takes an optional fee, Make dues, concessions, the list of who has to pay, the day at a glance, a student's account, the family's page.
- `fee_desk.rs`: payments with the idempotency key, receipts, reversals, the payments of a day, reminders.
- Held in this order: the year (alone for writes into the current year), the fees of the year, the student's dues by id, the receipt counter, the logins.
- Money is `Decimal`. The log and messages never have an amount or a reason.

## Not built

Online payment (Razorpay: the school's own account and KYC, an order, the checkout, a webhook that adds the payment), autopay, SMS.

## The receipt as a PDF

Built on 02/01/2027 (branch `gaps`, stream S9 of the wave 3 plan; your yes of 31/12/2026: "dont wait for my approval after plan pick them"). The receipt page of the panel has "PDF in English" and "PDF in Hindi" (`GET /fee-receipts/{id}/pdf?lang=`, `SEE_FEES`). A family opens it from the receipt on the phone, through a one-time link (`POST /me/fee-receipts/{id}/pdf-link?lang=`, never with a student's login), which works once within five minutes and asks again whether the login is still a parent of the child. It shows what the printed receipt shows, made fresh each time, never stored; a cancelled receipt says so on top. What is still to pay stays out, because it changes after the day of the receipt.
