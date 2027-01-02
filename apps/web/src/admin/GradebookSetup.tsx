import { useMutation, useQuery } from "@tanstack/react-query";
import { Copy, Pencil, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { get, school, type Schema } from "@/api";
import { AskDialog, type Ask } from "@/common/AskDialog";
import { AreaField, Field, SelectField } from "@/common/fields";
import { Empty, FormError, Load } from "@/common/states";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { localName, number } from "@/i18n";
import { useClassSubjects } from "./ClassSubjects";
import { useReload } from "./session";

type Book = Schema["Gradebook"];
type Exam = Schema["Exam"];
type Scale = Schema["GradeScale"];

const useScales = () => useQuery({ queryKey: ["admin", "grade-scales"], queryFn: () => get(school.GET("/api/v1/grade-scales")) });

/** The set-up of one gradebook: its grade scale, its exams and their subjects. */
export function GradebookSetup({ book }: { book: Book }) {
  const { t } = useTranslation();
  const reload = useReload();
  const scales = useScales();
  const [ask, setAsk] = useState<Ask | null>(null);
  const scale = useMutation({
    mutationFn: (id: number | null) => get(school.PUT("/api/v1/classes/{id}/gradebook", { params: { path: { id: book.class_id } }, body: { year: book.year_id, grade_scale_id: id } })),
    onSuccess: () => { toast.success(t("app.saved")); void reload(); },
  });
  const examFields = (e?: Exam) => (
    <div className="grid gap-3">
      <Field name="name" label={t("gradebookPanel.examName")} defaultValue={e?.name} required maxLength={80} />
      <Field name="name_hi" label={t("gradebookPanel.examNameHi")} defaultValue={e?.name_hi ?? ""} maxLength={80} />
      <Field name="weight" label={t("gradebookPanel.weight")} help={t("gradebookPanel.weightHelp")} type="number" min={0} max={100} step="0.01" defaultValue={e ? e.weight : 50} required />
    </div>
  );
  const read = (f: FormData) => ({ name: String(f.get("name")), name_hi: String(f.get("name_hi") || "") || null, weight: Number(f.get("weight")) });
  const addExam = () => setAsk({
    title: t("gradebookPanel.addExam"),
    fields: examFields(),
    run: (f) => get(school.POST("/api/v1/gradebooks/{id}/exams", { params: { path: { id: book.id } }, body: read(f) })),
    done: () => void reload(),
  });
  const changeExam = (e: Exam) => setAsk({
    title: t("gradebookPanel.changeExam"),
    fields: examFields(e),
    run: (f) => get(school.PUT("/api/v1/exams/{id}", { params: { path: { id: e.id } }, body: read(f) })),
    done: () => void reload(),
  });
  const deleteExam = (e: Exam) => setAsk({
    title: t("gradebookPanel.deleteExam", { name: localName(e) }),
    text: t("gradebookPanel.deleteExamText"),
    danger: true,
    yes: t("gradebookPanel.delete"),
    run: () => get(school.DELETE("/api/v1/exams/{id}", { params: { path: { id: e.id } } })),
    done: () => void reload(),
  });
  return (
    <div className="grid gap-6">
      <h2 className="text-xl font-bold">{t("gradebookPanel.setUpOf", { name: book.class_name })}</h2>
      <Load q={scales}>
        {(all) => (
          <div className="grid max-w-md gap-2">
            <SelectField label={t("gradebookPanel.scale")} value={book.grade_scale_id ?? ""} disabled={scale.isPending}
              onChange={(e) => scale.mutate(e.target.value ? Number(e.target.value) : null)}>
              <NativeSelectOption value="">{t("gradebookPanel.noScale")}</NativeSelectOption>
              {all.map((s) => <NativeSelectOption key={s.id} value={s.id}>{s.name}</NativeSelectOption>)}
            </SelectField>
            <p className="text-sm text-muted-foreground">{t("gradebookPanel.scaleHelp")}</p>
            <FormError error={scale.error} />
          </div>
        )}
      </Load>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h3 className="text-lg font-semibold">{t("gradebookPanel.exams")}</h3>
        <Button className="h-11" onClick={addExam}><Plus aria-hidden /> {t("gradebookPanel.addExam")}</Button>
      </div>
      {!book.exams.length && <Empty title={t("gradebookPanel.noExams")} text={t("gradebookPanel.noExamsText")} />}
      {!book.exams.length && <CopySetup book={book} />}
      {book.exams.map((e) => (
        <section key={e.id} className="grid gap-3 rounded-xl border p-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h4 className="text-lg font-semibold">{localName(e)} <span className="font-normal text-muted-foreground">{t("gradebookPanel.counts", { n: number(e.weight) })}</span></h4>
            <div className="flex gap-2">
              <Button variant="outline" className="h-11" onClick={() => changeExam(e)}><Pencil aria-hidden /> {t("gradebookPanel.change")}</Button>
              <Button variant="outline" className="h-11" onClick={() => deleteExam(e)}><Trash2 aria-hidden /> {t("gradebookPanel.delete")}</Button>
            </div>
          </div>
          <ExamSubjects key={`${e.id}-${e.subjects.map((s) => `${s.id}${s.max_marks}${s.passing_marks}`).join()}`} book={book} exam={e} />
        </section>
      ))}
      <AskDialog ask={ask} onClose={() => setAsk(null)} />
    </div>
  );
}

/** An empty gradebook takes the set-up of another class of this year, or of this class in an earlier year. Never marks. */
function CopySetup({ book }: { book: Book }) {
  const { t } = useTranslation();
  const reload = useReload();
  const sources = useQuery({
    queryKey: ["admin", "gradebook-copy-sources", book.id],
    queryFn: () => get(school.GET("/api/v1/gradebooks/{id}/copy-sources", { params: { path: { id: book.id } } })),
  });
  const [from, setFrom] = useState<number>();
  const copy = useMutation({
    mutationFn: (id: number) => get(school.POST("/api/v1/gradebooks/{id}/copy", { params: { path: { id: book.id } }, body: { from: id } })),
    onSuccess: (c) => {
      toast.success(t("gradebookPanel.copied", { exams: number(c.exams), parts: number(c.parts) }));
      if (c.left_out.length) toast.info(t("gradebookPanel.copiedLeftOut", { names: c.left_out.join(", ") }));
      void reload();
    },
  });
  const name = (x: Schema["CopySource"]) => (x.same_year ? t("gradebookPanel.copyThisYear", { name: x.class_name }) : t("gradebookPanel.copyEarlier", { name: x.class_name, year: x.year }));
  return (
    <section className="grid gap-3 rounded-xl border p-4">
      <h3 className="text-lg font-semibold">{t("gradebookPanel.copyTitle", { name: book.class_name })}</h3>
      <p className="text-muted-foreground">{t("gradebookPanel.copyText")}</p>
      <Load q={sources}>
        {(all) => all.length ? (
          <div className="flex flex-wrap items-end gap-3">
            <div className="w-full sm:w-80">
              <SelectField label={t("gradebookPanel.copyFrom")} value={from ?? all[0]!.gradebook_id} onChange={(e) => setFrom(Number(e.target.value))}>
                {all.map((x) => <NativeSelectOption key={x.gradebook_id} value={x.gradebook_id}>{name(x)}: {x.exams.map(localName).join(", ")}</NativeSelectOption>)}
              </SelectField>
            </div>
            <Button className="h-11" disabled={copy.isPending} onClick={() => copy.mutate(from ?? all[0]!.gradebook_id)}><Copy aria-hidden /> {t("gradebookPanel.copyButton")}</Button>
          </div>
        ) : <p>{t("gradebookPanel.copyNone")}</p>}
      </Load>
      <FormError error={copy.error} />
    </section>
  );
}

type Row = { subject_id: number; part: string; max: string; pass: string; graded: boolean };

function ExamSubjects({ book, exam }: { book: Book; exam: Exam }) {
  const { t } = useTranslation();
  const reload = useReload();
  const offered = useClassSubjects(book.class_id, book.year_id);
  const [rows, setRows] = useState<Row[]>(() => exam.subjects.map((s) => ({
    subject_id: s.subject_id,
    part: s.part,
    max: s.max_marks === null || s.max_marks === undefined ? "" : String(s.max_marks),
    pass: s.passing_marks === null || s.passing_marks === undefined ? "" : String(s.passing_marks),
    graded: s.max_marks === null || s.max_marks === undefined,
  })));
  const change = (i: number, more: Partial<Row>) => setRows(rows.map((r, j) => (j === i ? { ...r, ...more } : r)));
  const save = useMutation({
    mutationFn: () => get(school.PUT("/api/v1/exams/{id}/subjects", {
      params: { path: { id: exam.id } },
      body: { subjects: rows.map((r) => ({ subject_id: r.subject_id, part: r.part, max_marks: r.graded || !r.max.trim() ? null : Number(r.max), passing_marks: r.graded || !r.pass.trim() ? null : Number(r.pass) })) },
    })),
    onSuccess: () => { toast.success(t("app.saved")); void reload(); },
  });
  return (
    <Load q={offered}>
      {(subjects) => subjects.length ? (
        <div className="grid gap-3">
          {rows.length > 0 && (
            <div className="overflow-x-auto">
              <table className="w-full text-left">
                <thead>
                  <tr className="text-sm text-muted-foreground">
                    <th className="px-2 py-1">{t("gradebookPanel.subject")}</th>
                    <th className="px-2 py-1">{t("gradebookPanel.part")}</th>
                    <th className="px-2 py-1">{t("gradebookPanel.gradeOnly")}</th>
                    <th className="px-2 py-1">{t("gradebookPanel.max")}</th>
                    <th className="px-2 py-1">{t("gradebookPanel.pass")}</th>
                    <th />
                  </tr>
                </thead>
                <tbody>
                  {rows.map((r, i) => (
                    <tr key={i}>
                      <td className="px-2 py-1">
                        <NativeSelect aria-label={t("gradebookPanel.subject")} value={r.subject_id} onChange={(e) => change(i, { subject_id: Number(e.target.value) })}>
                          {subjects.map((s) => <NativeSelectOption key={s.subject_id} value={s.subject_id}>{localName(s)}</NativeSelectOption>)}
                        </NativeSelect>
                      </td>
                      <td className="px-2 py-1"><Input aria-label={t("gradebookPanel.part")} className="h-11 w-36" placeholder={t("gradebookPanel.partHint")} value={r.part} maxLength={40} onChange={(e) => change(i, { part: e.target.value })} /></td>
                      <td className="px-2 py-1"><Checkbox aria-label={t("gradebookPanel.gradeOnly")} checked={r.graded} onCheckedChange={(c) => change(i, { graded: c === true })} /></td>
                      <td className="px-2 py-1"><Input aria-label={t("gradebookPanel.max")} className="h-11 w-24" inputMode="decimal" disabled={r.graded} value={r.max} onChange={(e) => change(i, { max: e.target.value })} /></td>
                      <td className="px-2 py-1"><Input aria-label={t("gradebookPanel.pass")} className="h-11 w-24" inputMode="decimal" disabled={r.graded} value={r.pass} onChange={(e) => change(i, { pass: e.target.value })} /></td>
                      <td className="px-2 py-1"><Button variant="outline" size="icon" aria-label={t("gradebookPanel.remove")} onClick={() => setRows(rows.filter((_, j) => j !== i))}><Trash2 aria-hidden /></Button></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <div className="flex flex-wrap gap-3">
            <Button variant="outline" className="h-11" onClick={() => setRows([...rows, { subject_id: subjects[0]!.subject_id, part: "", max: "100", pass: "33", graded: false }])}>
              <Plus aria-hidden /> {t("gradebookPanel.addSubject")}
            </Button>
            <Button className="h-11" disabled={save.isPending || rows.some((r) => !r.graded && (!r.max.trim() || !r.pass.trim()))} onClick={() => save.mutate()}>{t("gradebookPanel.saveSubjects")}</Button>
          </div>
          <FormError error={save.error} />
        </div>
      ) : <p className="text-muted-foreground">{t("gradebookPanel.noClassSubjects")}</p>}
    </Load>
  );
}

// ── Grade scales ────────────────────────────────────────────────────────────

/** One band a line: lowest percentage, grade, and a remark if wanted, such as "91 A1 Outstanding". */
const bandsText = (s?: Scale) => (s?.bands ?? []).map((b) => [b.min_percent, b.grade, b.remark].filter((x) => x !== null && x !== undefined && x !== "").join(" ")).join("\n");
const readBands = (text: string) => text.split("\n").map((l) => l.trim()).filter(Boolean).map((l) => {
  const [min, grade, ...remark] = l.split(/\s+/);
  return { min_percent: Number(min), grade: grade ?? "", remark: remark.join(" ") || null };
});

export function GradeScales() {
  const { t } = useTranslation();
  const reload = useReload();
  const scales = useScales();
  const [ask, setAsk] = useState<Ask | null>(null);
  const fields = (s?: Scale) => (
    <div className="grid gap-3">
      <Field name="name" label={t("gradebookPanel.scaleName")} defaultValue={s?.name} required maxLength={60} />
      <AreaField name="bands" label={t("gradebookPanel.bands")} help={t("gradebookPanel.bandsHelp")} rows={8} defaultValue={bandsText(s) || "91 A1\n81 A2\n71 B1\n61 B2\n51 C1\n41 C2\n33 D\n0 E"} required />
    </div>
  );
  const body = (f: FormData) => ({ name: String(f.get("name")), bands: readBands(String(f.get("bands"))) });
  const add = () => setAsk({ title: t("gradebookPanel.addScale"), fields: fields(), run: (f) => get(school.POST("/api/v1/grade-scales", { body: body(f) })), done: () => void reload() });
  const change = (s: Scale) => setAsk({ title: t("gradebookPanel.changeScale"), fields: fields(s), run: (f) => get(school.PUT("/api/v1/grade-scales/{id}", { params: { path: { id: s.id } }, body: body(f) })), done: () => void reload() });
  return (
    <div className="grid gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="text-xl font-bold">{t("gradebookPanel.scales")}</h2>
        <Button className="h-11" onClick={add}><Plus aria-hidden /> {t("gradebookPanel.addScale")}</Button>
      </div>
      <Load q={scales}>
        {(all) => all.length ? (
          <ul className="grid gap-3 sm:grid-cols-2">
            {all.map((s) => (
              <li key={s.id} className="grid gap-2 rounded-xl border p-4">
                <div className="flex items-center justify-between gap-3">
                  <b>{s.name}</b>
                  <Button variant="outline" className="h-11" onClick={() => change(s)}><Pencil aria-hidden /> {t("gradebookPanel.change")}</Button>
                </div>
                <p className="text-muted-foreground">{s.bands.map((b) => `${b.grade} ${t("gradebookPanel.fromPercent", { n: number(b.min_percent) })}`).join(", ")}</p>
              </li>
            ))}
          </ul>
        ) : <Empty title={t("gradebookPanel.noScales")} text={t("gradebookPanel.noScalesText")} />}
      </Load>
      <AskDialog ask={ask} onClose={() => setAsk(null)} />
    </div>
  );
}
