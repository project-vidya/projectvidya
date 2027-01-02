import { useMutation, useQuery } from "@tanstack/react-query";
import { ArrowLeft, CalendarDays, ClipboardList, Plus, Ruler, Settings2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate, useSearchParams } from "react-router";
import { get, school, type Schema } from "@/api";
import { Heading } from "@/common/DataTable";
import { Note } from "@/common/modules";
import { Empty, FormError, Load } from "@/common/states";
import { YearChoice } from "@/common/YearChoice";
import { Badge } from "@/components/ui/badge";
import { Button, buttonVariants } from "@/components/ui/button";
import { localName, number } from "@/i18n";
import { cn } from "@/lib/utils";
import { DateSheet } from "./DateSheet";
import { GradeScales, GradebookSetup } from "./GradebookSetup";
import { MarksSheet } from "./GradebookSheet";
import { may, useMe, useReload, uses } from "./session";

type State = Schema["SheetState"];

export const useGradebook = (id: number) => useQuery({
  queryKey: ["admin", "gradebook", id],
  queryFn: () => get(school.GET("/api/v1/gradebooks/{id}", { params: { path: { id } } })),
});

/** Where the page is, kept in the address so that the way back leads to the same place */
export function useWhere() {
  const [params] = useSearchParams();
  const n = (key: string) => Number(params.get(key)) || undefined;
  const where = { year: n("year"), book: n("book"), exam: n("exam"), section: n("section"), subject: n("subject"), part: params.get("part") ?? undefined };
  /** The same page with these changed. `undefined` takes one away */
  const to = (more: Partial<Record<keyof typeof where, string | number | undefined>>) => {
    const next = new URLSearchParams(params);
    for (const [key, value] of Object.entries(more)) {
      if (value === undefined) next.delete(key);
      else next.set(key, String(value));
    }
    return { pathname: "/admin/gradebook", search: next.toString() };
  };
  return { ...where, to };
}

export function StateBadge({ state }: { state: State }) {
  const { t } = useTranslation();
  return <Badge variant={state === "OPEN" ? "outline" : "default"}>{t(`gradebookPanel.state.${state}`)}</Badge>;
}

const Back = ({ to, text }: { to: ReturnType<ReturnType<typeof useWhere>["to"]>; text: string }) => (
  <Link to={to} className={cn(buttonVariants({ variant: "outline" }), "h-11 justify-self-start")}><ArrowLeft aria-hidden /> {text}</Link>
);

export function GradebookPage() {
  const { t } = useTranslation();
  const me = useMe();
  const w = useWhere();
  const off = !uses(me, "EXAMS");
  const top = <Heading title={t("nav.gradebook")} text={t("gradebookPanel.text")} />;
  const offNote = off && <p className="rounded-xl bg-black p-5 text-white">{t("moduleOff.look")}</p>;
  if (w.part === "scales" && may(me, "MANAGE_EXAMS")) return <>{top}<Back to={w.to({ part: undefined })} text={t("gradebookPanel.classes")} /><GradeScales /></>;
  if (!w.book) return <>{top}{offNote}<Classes /></>;
  return <>{top}{offNote}<Book id={w.book} /></>;
}

// ── The classes of a year ───────────────────────────────────────────────────

function Classes() {
  const { t } = useTranslation();
  const me = useMe();
  const w = useWhere();
  const navigate = useNavigate();
  const reload = useReload();
  const sets = may(me, "MANAGE_EXAMS") && uses(me, "EXAMS");
  const list = useQuery({
    queryKey: ["admin", "gradebooks", w.year ?? "current"],
    queryFn: () => get(school.GET("/api/v1/gradebooks", { params: { query: { year: w.year } } })),
  });
  const start = useMutation({
    mutationFn: ({ classId, year }: { classId: number; year: number }) =>
      get(school.PUT("/api/v1/classes/{id}/gradebook", { params: { path: { id: classId } }, body: { year, grade_scale_id: null } })),
    onSuccess: (made) => {
      void reload();
      void navigate(w.to({ book: made.id, part: "setup" }));
    },
  });
  return (
    <Load q={list}>
      {(l) => (
        <div className="grid gap-5">
          <div className="flex flex-wrap items-end justify-between gap-3">
            <YearChoice years={l.years} value={l.year_id} onChange={(year) => void navigate(w.to({ year }))} />
            {sets && <Link to={w.to({ part: "scales" })} className={buttonVariants({ variant: "outline", className: "h-11" })}><Ruler aria-hidden /> {t("gradebookPanel.scales")}</Link>}
          </div>
          {l.closed && <Note>{t("gradebookPanel.closed")}</Note>}
          <FormError error={start.error} />
          {l.classes.length ? (
            <ul className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
              {l.classes.map((c) => (
                <li key={c.class_id} className="grid content-between gap-3 rounded-xl border p-4">
                  <div>
                    <p className="text-lg font-semibold">{t("gradebookPanel.class", { name: c.class_name })}</p>
                    <p className="text-muted-foreground">
                      {c.gradebook_id === null || c.gradebook_id === undefined ? t("gradebookPanel.notSetUp")
                        : c.exams.length ? c.exams.map(localName).join(", ") : t("gradebookPanel.noExams")}
                    </p>
                  </div>
                  {c.gradebook_id ? (
                    <Link to={w.to({ book: c.gradebook_id })} className={buttonVariants({ className: "h-11 justify-self-start" })}>{t("gradebookPanel.open")}</Link>
                  ) : sets && !l.closed ? (
                    <Button className="h-11 justify-self-start" disabled={start.isPending} onClick={() => start.mutate({ classId: c.class_id, year: l.year_id })}>
                      <Plus aria-hidden /> {t("gradebookPanel.setUp")}
                    </Button>
                  ) : null}
                </li>
              ))}
            </ul>
          ) : <Empty title={t("gradebookPanel.noClasses")} text={t("gradebookPanel.noClassesText")} />}
        </div>
      )}
    </Load>
  );
}

// ── One gradebook ───────────────────────────────────────────────────────────

function Book({ id }: { id: number }) {
  const { t } = useTranslation();
  const me = useMe();
  const w = useWhere();
  const book = useGradebook(id);
  return (
    <Load q={book}>
      {(b) => {
        const sets = may(me, "MANAGE_EXAMS") && uses(me, "EXAMS") && !b.closed;
        const exam = b.exams.find((e) => e.id === w.exam);
        const name = t("gradebookPanel.class", { name: b.class_name });
        if (w.part === "setup" && sets) return <><Back to={w.to({ part: undefined })} text={name} /><GradebookSetup book={b} /></>;
        if (exam && w.part === "dates") return <><Back to={w.to({ part: undefined, exam: undefined })} text={name} /><DateSheet book={b} exam={exam} sets={sets} /></>;
        if (exam && w.section) {
          const section = b.sections.find((s) => s.id === w.section);
          const page = `${b.class_name}-${section?.name ?? ""} · ${localName(exam)}`;
          if (w.subject) return <><Back to={w.to({ subject: undefined })} text={page} /><MarksSheet key={`${exam.id}-${w.section}-${w.subject}`} exam={exam.id} section={w.section} subject={w.subject} /></>;
          return <><Back to={w.to({ section: undefined, exam: undefined })} text={name} /><SectionPage exam={exam.id} section={w.section} title={page} /></>;
        }
        return (
          <div className="grid gap-5">
            <Back to={w.to({ book: undefined, exam: undefined, section: undefined, subject: undefined, part: undefined })} text={t("gradebookPanel.classes")} />
            <div className="flex flex-wrap items-center justify-between gap-3">
              <h2 className="text-xl font-bold">{name}</h2>
              {sets && <Link to={w.to({ part: "setup" })} className={buttonVariants({ variant: "outline", className: "h-11" })}><Settings2 aria-hidden /> {t("gradebookPanel.setUpExams")}</Link>}
            </div>
            {b.closed && <Note>{t("gradebookPanel.closed")}</Note>}
            {!b.closed && b.sections.length > 0 && (
              <section className="grid gap-3 rounded-xl border p-4">
                <h3 className="text-lg font-semibold">{t("gradebookPanel.testsTitle")} <span className="block text-sm font-normal text-muted-foreground">{t("gradebookPanel.testsText")}</span></h3>
                <div className="flex flex-wrap gap-2">
                  {b.sections.map((s) => (
                    <Link key={s.id} to={`/admin/class-tests?section=${s.id}`} className={buttonVariants({ variant: "outline", className: "h-11" })}>
                      <ClipboardList aria-hidden /> {t("gradebookPanel.testsOf", { section: `${b.class_name}-${s.name}` })}
                    </Link>
                  ))}
                </div>
              </section>
            )}
            {!b.exams.length && <Empty title={t("gradebookPanel.noExams")} text={sets ? t("gradebookPanel.noExamsText") : undefined} />}
            {b.exams.map((e) => (
              <section key={e.id} className="grid gap-3 rounded-xl border p-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <h3 className="text-lg font-semibold">{localName(e)} <span className="font-normal text-muted-foreground">{t("gradebookPanel.counts", { n: number(e.weight) })}</span></h3>
                  <Link to={w.to({ exam: e.id, part: "dates" })} className={buttonVariants({ variant: "outline", className: "h-11" })}><CalendarDays aria-hidden /> {t("gradebookPanel.dateSheet")}</Link>
                </div>
                {e.subjects.length ? (
                  <div className="flex flex-wrap gap-2">
                    {b.sections.map((s) => (
                      <Link key={s.id} to={w.to({ exam: e.id, section: s.id, part: undefined })} className={buttonVariants({ className: "h-11" })}>
                        {t("gradebookPanel.marksOf", { section: `${b.class_name}-${s.name}` })}
                      </Link>
                    ))}
                  </div>
                ) : <p className="text-muted-foreground">{t("gradebookPanel.noSubjects")}</p>}
              </section>
            ))}
          </div>
        );
      }}
    </Load>
  );
}

// ── The page of a section ───────────────────────────────────────────────────

function SectionPage({ exam, section, title }: { exam: number; section: number; title: string }) {
  const { t } = useTranslation();
  const w = useWhere();
  const page = useQuery({
    queryKey: ["admin", "gradebook-section", exam, section],
    queryFn: () => get(school.GET("/api/v1/exams/{id}/sections/{section}", { params: { path: { id: exam, section } } })),
  });
  return (
    <Load q={page}>
      {(p) => (
        <div className="grid gap-4">
          <h2 className="text-xl font-bold">{title}</h2>
          {p.sheets.length ? (
            <ul className="divide-y rounded-xl border">
              {p.sheets.map((s) => (
                <li key={s.subject_id} className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
                  <div className="grid gap-1">
                    <b>{localName({ name: s.subject, name_hi: s.subject_hi })}</b>
                    <span className={cn(s.entered < s.students ? "text-destructive" : "text-muted-foreground")}>
                      {t("gradebookPanel.entered", { n: number(s.entered), of: number(s.students) })}
                    </span>
                  </div>
                  <div className="flex items-center gap-3">
                    <StateBadge state={s.state} />
                    <Link to={w.to({ subject: s.subject_id })} className={buttonVariants({ variant: s.may_enter ? "default" : "outline", className: "h-11" })}>
                      {t(s.may_enter ? "gradebookPanel.enter" : "gradebookPanel.look")}
                    </Link>
                  </div>
                </li>
              ))}
            </ul>
          ) : <Empty title={t("gradebookPanel.noSheets")} />}
        </div>
      )}
    </Load>
  );
}
