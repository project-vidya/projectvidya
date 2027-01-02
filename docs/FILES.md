# Files and PDF

Status: **built** on 31/12/2026 (branch `files-and-pdf`), stream S2 of wave 3 (`/mnt/project-files/vidya/plan-wave3.md` in the project). The owner said yes to wave 3 on 31/12/2026 ("dont wait for my approval after plan pick them"), with the defaults below. The app and panel screens and the Hindi texts were not yet checked by the owner.

It takes over the branch `photos-in-s3` (27/12/2026, never merged), brought over by hand into today's code. Its logo part was left out: the logo stays in `school_logos` (migration 0017, `look.rs`). Its migration `0004_staff_photo.sql` became part of `0028_files_and_pdf.sql`; 0004 stays a gap.

## What was decided

| Question | Default |
| --- | --- |
| Where photos are kept | Development and Docker: a folder (`FILES_DIR`, in Docker the volume `files`). Production: a private S3-compatible bucket, all four `S3_` settings in `.env.example`; production does not start without them. Which provider is the owner's choice before launch |
| What is kept of a photo | The middle square, 512 and 128 pixels, as WebP. Nothing else of the upload: no place, no camera, no file name |
| Who adds and removes one | `CHANGE_STUDENTS` for the students it covers, `CHANGE_STAFF` for staff it covers (`must_cover`) |
| Who sees a student's photo | Whoever sees the student (`SEE_STUDENTS`, a teacher only the own sections), the student's parents and the student |
| Who sees a staff photo | The person and whoever sees the staff (`SEE_STAFF`). Never a student login, and not the parents |
| PDF | Made on request with Typst and Noto Sans with Noto Sans Devanagari, the fonts inside the server. Nothing is stored |
| PDF on the phone | A link that works once, for five minutes, opened in the phone's browser. No new library, so no new test app |

## How it works

- `files.rs`: storage (`Storage`, `Files`, through `object_store`), pictures (`image` and `webp`: at most 8000 pixels a side and 200 MB of memory, two at a time), the photo routes and the PDF routes. A new photo is made and stored while no database connection is held (`Auth::away`), then the row in `files` is written, the person points at it, the old row goes and, after the commit, the old pictures. A photo is served with `private, no-cache` and an ETag: the browser asks each time, so the next person on a shared computer never gets it.
- `users.photo_file_id` (new) is the photo of somebody who works here, also of one who does not teach; `students.photo_file_id` is from 0001. Lists and pages give `photo` (the file id): a new photo has a new address.
- `pdf.rs`: a small Typst world that can read only its template (`apps/api/assets/report-card.typ`), its data and the logo. What a card says reaches Typst as data, never as markup. Two at a time, each on a thread with a big stack. The texts are those of `results` in `packages/shared/src/en.json` and `hi.json`; a test keeps them the same.
- Report card: `GET /report-cards/{id}/pdf?lang=en|hi` for whoever may open that version; `POST /me/report-cards/{id}/pdf-link?lang=` for the family, only the latest version of an own child's card. It answers with a path `/api/v1/pdf/{token}`; only the hash of the token is kept (`pdf_links`), and `GET /pdf/{token}` gives the PDF once, within five minutes. Old links are deleted when a new one is made. Since 02/01/2027 (migration 0037) a link opens a fee receipt or a certificate too (`documents.rs`, see [FEES.md](FEES.md) and [CERTIFICATES.md](CERTIFICATES.md)): each link names exactly one of the three.

## The panel

Students and Staff: the page of a person shows the photo, with "Add a photo", "New photo" and "Remove photo" for whoever may change the person. A big photo from a phone is made smaller in the browser first. The lists show the small photo beside the name. Report cards: the card of a student has "PDF in English" and "PDF in Hindi" for the version published last.

## The app

The family's Today card shows the photo of the chosen child, a class's list of students shows each photo and a bigger one on tap, and My account shows the own photo. Report card: "Download PDF" opens it in the phone's browser, in the language of the app. Photos are never kept on the phone.

## Not built yet

- Photos taken on the phone (it would need the camera library and a new test app).
- Other PDFs: the fee receipt, certificates and TC come in stream S9.
- A sweep of pictures in storage that no row names (after a failed save).
