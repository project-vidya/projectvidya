# Class tests

Status: **built** on 31/12/2026 (branch `results`), from the proposed prototype (changes 24 and 25, flow 4.3). The app screens and the Hindi texts were not yet checked by the owner.

## How it works

- A subject teacher plans a test from the page of the class, "Class tests": subject (an own subject of that section), day in this school year, topic, out of how many marks, and whether to tell the students and their parents now. Told, they get one message and see the test under "Coming" until its day.
- Marks are entered like a register: a number, or AB for absent. Each save sends the version of the test; a save that sends an older one is refused (`marks_changed`). Until the results are shared only the teachers who see marks there (`SEE_MARKS`) and the office see them.
- "Share results" needs a mark or AB for every student who takes the subject (`marks_missing`). Then each student and the parents get one message with the own mark ("Maths test result: 16 out of 20" or "Maths test: absent"), and the marks do not change any more (`test_shared`). A test that was not shared can be taken back with its marks.
- Families: the Report card page has a tab "Class tests" with what is coming and the results: the own mark and the class average, absent left out. Class tests never count on the report card.
- Rights: planning, entering and sharing need `ENTER_MARKS` for that subject in that section, looking `SEE_MARKS`, as for term marks.
- Routes: `GET/POST /sections/{id}/class-tests`, `GET/DELETE /class-tests/{id}`, `PUT /class-tests/{id}/marks`, `POST /class-tests/{id}/share`, `GET /me/class-tests`.

## On the panel

Built on 02/01/2027 (branch `gaps`, stream S9 of the wave 3 plan; your yes of 31/12/2026: "dont wait for my approval after plan pick them"). "Class tests" on the page of a class, and "Class tests of 5-A" on the gradebook of a class, open the same list as on the phone: plan a test, enter its marks (a number or AB, Enter goes down), share the results, take a test back. Through the same routes and rights; nothing changed on the server.

## Left for later

- The line "Class tests coming" on the Today card of the phone home, once that card is on main.
- Class tests in the homework diary on their day.
