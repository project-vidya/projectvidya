import { changedTestMarks, dayText, marksText, startsFromClasses, testMarkText, testState } from "@vidya/shared";
import { useMutation, useQuery } from "@tanstack/react-query";
import { ArrowLeft, Plus, Save, Send, Trash2 } from "lucide-react";
import { useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate, useSearchParams } from "react-router";
import { toast } from "sonner";
import { Failure, get, school, type Schema } from "@/api";
import { AskDialog, type Ask } from "@/common/AskDialog";
import { Heading } from "@/common/DataTable";
import { Field, SelectField } from "@/common/fields";
import { today as todayInIndia } from "@/common/modules";
import { Empty, FormError, Load } from "@/common/states";
import { Badge } from "@/components/ui/badge";
import { Button, buttonVariants } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { NativeSelectOption } from "@/components/ui/native-select";
import { localName, number } from "@/i18n";
import { cn } from "@/lib/utils";
import { useMe, useReload } from "./session";

// Class tests of a section on the panel, as on the phone: plan one, enter its marks like a register, share the results.
// Through the routes of class_tests.rs, with their rights. Plan and rules: docs/CLASS_TESTS.md

type Test = Schema["ClassTest"];
type Row = Schema["ClassTestRow"];

const path = (section: number, test?: number) => `/admin/class-tests?${new URLSearchParams({ section: String(section), ...(test ? { test: String(test) } : {}) })}`;

export function ClassTestsPage() {
  const { t } = useTranslation();
  const me = useMe();
  const [params] = useSearchParams();
  const section = Number(params.get("section")) || 0;
  const test = Number(params.get("test")) || 0;
  const back = test ? path(section) : startsFromClasses(me) ? `/admin/class?id=${section}` : "/admin/gradebook";
  return (
    <>
      <Link to={back} className={cn(buttonVariants({ variant: "outline" }), "h-11 justify-self-start")}><ArrowLeft aria-hidden /> {t("app.back")}</Link>
      {test ? <Marks key={test} id={test} /> : <List key={section} section={section} />}
    </>
  );
}

function StateBadge({ row }: { row: Pick<Row, "shared_at" | "students" | "entered"> }) {
  const { t } = useTranslation();
  const state = testState(row);
  return <Badge variant={state === "SHARED" ? "default" : "outline"}>{t(`classTests.state.${state}`)}</Badge>;
}

// ── The tests of a section ──────────────────────────────────────────────────

function List({ section }: { section: number }) {
  const { t } = useTranslation();
  const reload = useReload();
  const navigate = useNavigate();
  const q = useQuery({
    queryKey: ["admin", "class-tests", "section", section],
    queryFn: () => get(school.GET("/api/v1/sections/{id}/class-tests", { params: { path: { id: section } } })),
  });
  const [ask, setAsk] = useState<Ask | null>(null);
  const plan = (x: Schema["SectionTests"]) => {
    const today = todayInIndia();
    // A year on; from 29/02 that is 01/03
    const ahead = new Date(`${today}T00:00:00Z`);
    ahead.setUTCFullYear(ahead.getUTCFullYear() + 1);
    const last = ahead.toISOString().slice(0, 10);
    setAsk({
      title: t("classTests.plan"),
      fields: (
        <div className="grid gap-3">
          <SelectField label={t("classTests.subject")} name="subject" defaultValue={x.may_plan[0]?.id}>
            {x.may_plan.map((s) => <NativeSelectOption key={s.id} value={s.id}>{localName(s)}</NativeSelectOption>)}
          </SelectField>
          <Field label={t("classTests.day")} name="held_on" type="date" min={today} max={last} defaultValue={today} required />
          <Field label={t("classTests.topic")} help={t("classTests.topicHelp")} name="topic" maxLength={150} required />
          <Field label={t("classTests.max")} name="max" type="number" min={1} max={1000} step="0.5" defaultValue={20} required />
          <label className="flex items-start gap-3">
            <input type="checkbox" name="tell" defaultChecked className="mt-1 size-5 shrink-0 accent-primary" aria-describedby="tell-help" />
            <span className="grid gap-0.5">
              <span className="font-semibold">{t("classTests.tell")}</span>
              <span id="tell-help" className="text-sm text-muted-foreground">{t("classTests.tellHelp")}</span>
            </span>
          </label>
        </div>
      ),
      yes: t("classTests.plan"),
      said: t("classTests.planned"),
      run: async (f) => {
        const body = { subject_id: Number(f.get("subject")), held_on: String(f.get("held_on")), topic: String(f.get("topic")), max_marks: Number(f.get("max")), tell: f.get("tell") === "on" };
        const made = await get(school.POST("/api/v1/sections/{id}/class-tests", { params: { path: { id: section } }, body }));
        void reload();
        void navigate(path(section, made.id));
      },
    });
  };
  return (
    <Load q={q}>
      {(x) => (
        <div className="grid gap-5">
          <Heading title={`${t("classTests.title")} · ${x.class_name}-${x.section_name}`} text={t("gradebookPanel.testsText")}>
            {x.may_plan.length > 0 && <Button className="h-11" onClick={() => plan(x)}><Plus aria-hidden /> {t("classTests.plan")}</Button>}
          </Heading>
          {!x.may_plan.length && <p className="text-muted-foreground">{t("classTests.notYours")}</p>}
          {x.tests.length ? (
            <ul className="divide-y rounded-xl border">
              {x.tests.map((r) => (
                <li key={r.id}>
                  <Link to={path(section, r.id)} className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 hover:bg-muted">
                    <span className="grid min-w-0 gap-0.5">
                      <span className="text-sm text-muted-foreground tabular-nums">
                        {localName({ name: r.subject, name_hi: r.subject_hi })} · {dayText(r.held_on)} · {t("classTests.outOf", { max: marksText(r.max_marks) })}
                      </span>
                      <b className="break-words">{r.topic}</b>
                      {!r.shared_at && <span className="text-sm text-muted-foreground tabular-nums">{t("classTests.entered", { n: number(r.entered), of: number(r.students) })}</span>}
                    </span>
                    <StateBadge row={r} />
                  </Link>
                </li>
              ))}
            </ul>
          ) : <div className="rounded-xl border"><Empty title={t("classTests.none")} text={t("classTests.noneText")} /></div>}
          <AskDialog ask={ask} onClose={() => setAsk(null)} />
        </div>
      )}
    </Load>
  );
}

// ── The marks of one test ───────────────────────────────────────────────────

function Marks({ id }: { id: number }) {
  const q = useQuery({
    queryKey: ["admin", "class-tests", "one", id],
    // Never from memory: saving would send an old version
    gcTime: 0,
    queryFn: () => get(school.GET("/api/v1/class-tests/{id}", { params: { path: { id } } })),
  });
  return <Load q={q}>{(x) => <Entry key={x.version} test={x} reload={() => void q.refetch()} />}</Load>;
}

function Entry({ test: x, reload }: { test: Test; reload: () => void }) {
  const { t } = useTranslation();
  const reloadAll = useReload();
  const navigate = useNavigate();
  const table = useRef<HTMLTableElement>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const stored = new Map(x.students.map((s) => [s.id, { marks: s.marks, absent: s.absent }]));
  const [draft, setDraft] = useState(() => new Map(x.students.map((s) => [s.id, testMarkText(stored.get(s.id)!)])));
  const { marks, wrong } = changedTestMarks(draft, stored, x.max_marks);
  const done = () => { void reloadAll(); reload(); };
  const save = useMutation({
    mutationFn: () => get(school.PUT("/api/v1/class-tests/{id}/marks", { params: { path: { id: x.id } }, body: { version: x.version, marks } })),
    onSuccess: () => { toast.success(t("app.saved")); done(); },
  });
  const filled = x.students.filter((s) => (draft.get(s.id) ?? "").trim()).length;
  const subject = localName({ name: x.subject, name_hi: x.subject_hi });
  const askShare = () => setAsk({
    title: t("classTests.shareSure"), text: t("classTests.shareText"), yes: t("classTests.share"), said: t("classTests.state.SHARED"),
    run: () => get(school.POST("/api/v1/class-tests/{id}/share", { params: { path: { id: x.id } }, body: { version: x.version } })),
    done,
  });
  const askBack = () => setAsk({
    title: t("classTests.takeBackSure"), text: t("classTests.takeBackText"), yes: t("classTests.takeBack"), danger: true, said: t("classTests.takeBack"),
    run: () => get(school.DELETE("/api/v1/class-tests/{id}", { params: { path: { id: x.id }, query: { version: x.version } } })),
    done: () => { void reloadAll(); void navigate(path(x.section_id)); },
  });
  /** Enter goes down a row, as on paper */
  const down = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    const all = [...(table.current?.querySelectorAll<HTMLElement>("[data-cell]") ?? [])];
    all[all.indexOf(e.currentTarget) + 1]?.focus();
  };
  return (
    <div className="grid gap-4">
      <Heading title={`${x.class_name}-${x.section_name} · ${subject}`} text={`${dayText(x.held_on)} · ${t("classTests.outOf", { max: marksText(x.max_marks) })}`} />
      <div className="grid gap-1">
        <p className="text-lg font-semibold break-words">{x.topic}</p>
        {x.told && <p className="text-muted-foreground">{t("classTests.told")}</p>}
        {x.shared_at ? <p className="font-semibold">{t("classTests.state.SHARED")}</p> : <p className="text-muted-foreground">{t("classTests.onlyYou")}</p>}
        {x.average != null && <p>{t("results.average", { n: marksText(x.average) })}</p>}
      </div>
      {x.may_enter && <p className="text-muted-foreground">{t("classTests.howToEnter")}</p>}
      {x.students.length ? (
        <div className="overflow-x-auto rounded-xl border">
          <table ref={table} className="w-full text-left">
            <thead className="bg-muted">
              <tr>
                <th className="px-3 py-2">{t("gradebookPanel.roll")}</th>
                <th className="px-3 py-2">{t("gradebookPanel.student")}</th>
                <th className="px-3 py-2">{t("gradebookPanel.marks")}<span className="block text-sm font-normal text-muted-foreground">{t("classTests.outOf", { max: marksText(x.max_marks) })}</span></th>
              </tr>
            </thead>
            <tbody className="divide-y">
              {x.students.map((s) => {
                const value = draft.get(s.id) ?? "";
                const bad = wrong.includes(s.id);
                return (
                  <tr key={s.id}>
                    <td className="px-3 py-2 tabular-nums">{s.roll_no ?? ""}</td>
                    <td className="px-3 py-2">{localName(s)} <span className="text-muted-foreground">({s.student_id})</span></td>
                    <td className="px-3 py-1">
                      {x.may_enter ? (
                        <Input data-cell aria-label={`${localName(s)}, ${t("classTests.max")} ${marksText(x.max_marks)}`} className={cn("h-11 w-24 uppercase", bad && "border-destructive")}
                          aria-invalid={bad || undefined} maxLength={7} value={value} onKeyDown={down} onChange={(e) => setDraft(new Map(draft).set(s.id, e.target.value))} />
                      ) : <b>{s.absent ? t("results.absent") : s.marks != null ? marksText(s.marks) : "—"}</b>}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      ) : <p className="text-muted-foreground">{t("classTests.noStudents")}</p>}
      {wrong.length > 0 && <p role="alert" className="font-medium text-destructive">{t("classTests.wrong", { n: number(wrong.length), max: marksText(x.max_marks) })}</p>}
      <FormError error={save.error} />
      {save.error instanceof Failure && save.error.code === "marks_changed" && <Button variant="outline" className="h-11 justify-self-start" onClick={reload}>{t("gradebookPanel.loadAgain")}</Button>}
      {x.may_enter && (
        <div className="flex flex-wrap items-center gap-3">
          <Button className="h-11" disabled={!marks.length || wrong.length > 0 || save.isPending} onClick={() => save.mutate()}>
            <Save aria-hidden /> {t("classTests.save", { n: number(marks.length) })}
          </Button>
          <Button variant="outline" className="h-11" disabled={marks.length > 0 || filled < x.students.length || !x.students.length} onClick={askShare}><Send aria-hidden /> {t("classTests.share")}</Button>
          <Button variant="outline" className="h-11" onClick={askBack}><Trash2 aria-hidden /> {t("classTests.takeBack")}</Button>
          <span className="text-muted-foreground tabular-nums">{t("classTests.entered", { n: number(filled), of: number(x.students.length) })}</span>
        </div>
      )}
      <AskDialog ask={ask} onClose={() => setAsk(null)} />
    </div>
  );
}
