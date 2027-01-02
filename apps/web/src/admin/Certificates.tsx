import { keepPreviousData, useMutation, useQuery } from "@tanstack/react-query";
import { FileBadge, FileDown, Plus, Printer, UserRoundPen, X } from "lucide-react";
import { useState } from "react";
import { flushSync } from "react-dom";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";
import { get, saveFile, school, type Schema } from "@/api";
import { AskDialog, type Ask } from "@/common/AskDialog";
import { DataTable, Heading, PAGE_SIZE, Pager, type Columns } from "@/common/DataTable";
import { AreaField, Field, SelectField } from "@/common/fields";
import { Empty, FormError, Load } from "@/common/states";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { NativeSelectOption } from "@/components/ui/native-select";
import { localName, number, when } from "@/i18n";
import { Box } from "./Attendance";
import { Paper } from "./CodeSlip";
import { useAbout } from "./ParentRequests";
import { may, orNothing, useMe, useReload, uses } from "./session";
import { FindStudent, type Student } from "./StudentLeave";

// Certificates and the TC: families ask in the app, the office issues them with a number, or makes one itself.
// A TC ends the student's place. Plan and rules: docs/CERTIFICATES.md

type Row = Schema["CertificateRow"];
type State = Schema["CertificateState"];
type Kind = Schema["CertificateKind"];
type Query = { state?: State; kind?: Kind; student_id?: number; page?: number; size?: number };
type Page = Schema["CertificatePage"];

const STATES: State[] = ["WAITING", "ISSUED", "REFUSED", "CANCELLED"];
const KINDS: Kind[] = ["BONAFIDE", "CHARACTER", "TC"];
const PURPOSE_MAX = 200;
const NOTE_MAX = 300;

/** With the part off the office can still look at what is there. All queries begin with "certificates" */
export const loadCertificates = (off: boolean, query: Query) =>
  get(school.GET("/api/v1/certificates", { params: { query } })).catch(orNothing<Schema["Certificates"]>(off, { rows: [], total: 0, waiting: 0 }));

const loadPage = (id: number) => get(school.GET("/api/v1/certificates/{id}", { params: { path: { id } } }));

/** 2027-03-31 as 31/03/2027 */
const day = (iso?: string | null) => (iso ? iso.slice(0, 10).split("-").reverse().join("/") : "—");

/** A TC needs the right to change students too, as the server asks. */
export const issuesTc = (me: ReturnType<typeof useMe>) => uses(me, "CERTIFICATES") && may(me, "ISSUE_CERTIFICATES") && may(me, "CHANGE_STUDENTS", true);

function StateBadge({ state }: { state: State }) {
  const { t } = useTranslation();
  return <Badge variant={state === "WAITING" ? "default" : "outline"} className={state === "ISSUED" ? "h-7 border-black bg-black px-3 text-sm text-white" : "h-7 px-3 text-sm"}>{t(`desk.certState.${state}`)}</Badge>;
}

export function CertificatesPage() {
  const { t } = useTranslation();
  const me = useMe();
  const off = !uses(me, "CERTIFICATES");
  const reload = useReload();
  const [params, setParams] = useSearchParams();
  const [shown, setShown] = useState<Row | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const [printing, setPrinting] = useState<Page | null>(null);
  const state = STATES.find((s) => s === params.get("state")) ?? "WAITING";
  const kind = KINDS.find((k) => k === params.get("kind"));
  const page = Number(params.get("page")) || 1;
  const query = { state, kind, page, size: PAGE_SIZE };
  const q = useQuery({ queryKey: ["admin", "certificates", "list", query, off], queryFn: () => loadCertificates(off, query), placeholderData: keepPreviousData });
  const set = (change: Record<string, string>) => setParams((old) => {
    const next = new URLSearchParams(old);
    if (!("page" in change)) next.delete("page");
    for (const [k, v] of Object.entries(change)) {
      if (v) next.set(k, v);
      else next.delete(k);
    }
    return next;
  }, { replace: true });
  const print = async (id: number) => {
    const p = await loadPage(id);
    flushSync(() => setPrinting(p));
    window.print();
  };
  const askMake = () => {
    // One certificate, however often it is sent: a lost answer must not give a second number
    const client_id = crypto.randomUUID();
    setAsk({
      title: t("desk.make"), text: t("desk.makeText"), fields: <MakeFields tc={issuesTc(me)} />, yes: t("desk.issue"), said: t("desk.issue"),
      run: (f) => get(school.POST("/api/v1/certificates", {
        body: { client_id, student_id: Number(f.get("student")), kind: f.get("kind") as Kind, purpose: f.get("purpose") as string, dues_reason: (f.get("dues") as string) || null },
      })).finally(() => void reload()),
    });
  };
  return (
    <>
      <Heading title={t("nav.certificates")} text={t("desk.certPanelText")}>
        {!off && may(me, "ISSUE_CERTIFICATES") && <Button className="h-11" onClick={askMake}><Plus aria-hidden /> {t("desk.make")}</Button>}
      </Heading>
      {off && <p className="rounded-xl bg-black p-5 text-white">{t("moduleOff.look")}</p>}
      <div className="flex flex-wrap items-end gap-3">
        <div className="w-full sm:w-56">
          <SelectField label={t("audit.field.status")} value={state} onChange={(e) => set({ state: e.target.value })}>
            {STATES.map((s) => <NativeSelectOption key={s} value={s}>{t(`desk.certState.${s}`)}</NativeSelectOption>)}
          </SelectField>
        </div>
        <div className="w-full sm:w-72">
          <SelectField label={t("desk.kindLabel")} value={kind ?? ""} onChange={(e) => set({ kind: e.target.value })}>
            <NativeSelectOption value="">{t("desk.all")}</NativeSelectOption>
            {KINDS.map((k) => <NativeSelectOption key={k} value={k}>{t(`desk.certKind.${k}`)}</NativeSelectOption>)}
          </SelectField>
        </div>
      </div>
      <Load q={q}>
        {(d) => d.rows.length || page > 1 ? (
          <>
            <List rows={d.rows} stale={q.isPlaceholderData} onOpen={setShown} />
            <Pager page={page} total={d.total} onPage={(p) => set({ page: String(p) })} />
          </>
        ) : <Box>{state === "WAITING" ? <Empty title={t("desk.noneCert")} text={off ? undefined : t("desk.noneCertText")} /> : <Empty title={t("desk.none")} />}</Box>}
      </Load>
      <Dialog open={!!shown} onOpenChange={(o) => !o && setShown(null)}>
        <DialogContent className="max-h-[90vh] overflow-auto">{shown && <One key={shown.id} row={shown} off={off} onPrint={print} onClose={() => setShown(null)} />}</DialogContent>
      </Dialog>
      <AskDialog ask={ask} onClose={() => setAsk(null)} />
      <Paper>{printing && <Printed p={printing} />}</Paper>
    </>
  );
}

function List({ rows, stale, onOpen }: { rows: Row[]; stale: boolean; onOpen: (r: Row) => void }) {
  const { t } = useTranslation();
  const about = useAbout();
  const columns: Columns<Row> = [
    {
      id: "name", header: t("people.name"),
      cell: ({ row: { original: r } }) => (
        <button className="min-h-11 max-w-64 min-w-36 text-left whitespace-normal" onClick={() => onOpen(r)} aria-label={t("desk.openCert", { name: localName(r.student) })}>
          <span className="block font-semibold break-words text-primary underline underline-offset-4">{about(r.student)}</span>
          <span className="block text-sm text-muted-foreground tabular-nums">{r.student.admission_no}</span>
        </button>
      ),
    },
    { id: "kind", header: t("desk.kindLabel"), cell: ({ row: { original: r } }) => t(`desk.certKind.${r.kind}`) },
    { id: "purpose", header: t("desk.purpose"), cell: ({ row: { original: r } }) => <p className="max-w-80 min-w-40 break-words whitespace-normal">{r.purpose}</p> },
    { id: "asked", header: t("desk.writtenBy"), cell: ({ row: { original: r } }) => <>{r.asked_by}<p className="text-sm text-muted-foreground tabular-nums">{when(r.created_at)}</p></> },
    { id: "number", header: t("desk.number"), cell: ({ row: { original: r } }) => <span className="tabular-nums">{r.number ?? "—"}</span> },
    { id: "state", header: t("audit.field.status"), cell: ({ row: { original: r } }) => <StateBadge state={r.state} /> },
  ];
  return <DataTable columns={columns} rows={rows} id={(r) => r.id} stale={stale} />;
}

function One({ row: r, off, onPrint, onClose }: { row: Row; off: boolean; onPrint: (id: number) => Promise<void>; onClose: () => void }) {
  const { t } = useTranslation();
  const me = useMe();
  const reload = useReload();
  const about = useAbout();
  const [ask, setAsk] = useState<Ask | null>(null);
  const waits = r.state === "WAITING" && !off && may(me, "ISSUE_CERTIFICATES");
  // A TC shows whether fees are open before it is issued
  const page = useQuery({ queryKey: ["admin", "certificates", "one", r.id], queryFn: () => loadPage(r.id), enabled: waits && r.kind === "TC" });
  const name = localName(r.student);
  const what = t(`desk.certKind.${r.kind}`);
  const askIssue = () => setAsk({
    title: t("desk.issueAsk", { kind: what, name }), text: r.kind === "TC" ? t("desk.issueTcText", { name }) : t("desk.issueText"), danger: r.kind === "TC",
    fields: page.data?.fees_open ? <DuesFields name={name} /> : undefined,
    yes: t("desk.issue"), said: t("desk.issue"),
    run: (f) => get(school.PUT("/api/v1/certificates/{id}/issue", { params: { path: { id: r.id } }, body: { version: r.version, dues_reason: (f.get("dues") as string) || null } }))
      .finally(() => void reload()),
    done: onClose,
  });
  // In English and Hindi at once, as on paper
  const pdf = useMutation({
    mutationFn: async () => {
      const call = school.GET("/api/v1/certificates/{id}/pdf", { params: { path: { id: r.id } }, parseAs: "blob" });
      const file = await get(call as Promise<{ data?: Blob; error?: unknown; response: Response }>);
      saveFile(file, `${(r.number ?? `certificate-${r.id}`).replace(/[^A-Za-z0-9-]+/g, "_")}.pdf`);
    },
  });
  const askRefuse = () => setAsk({
    title: t("desk.refuseAsk", { kind: what, name }),
    fields: <AreaField label={`${t("parents.reason")} *`} help={t("desk.refuseHelp")} name="note" maxLength={NOTE_MAX} required />,
    yes: t("desk.refuse"), said: t("desk.refused"),
    run: (f) => get(school.PUT("/api/v1/certificates/{id}/refuse", { params: { path: { id: r.id } }, body: { version: r.version, note: f.get("note") as string } }))
      .finally(() => void reload()),
    done: onClose,
  });
  return (
    <>
      <DialogHeader>
        <DialogTitle className="pr-8 break-words">{what}: {name}</DialogTitle>
        <DialogDescription className="break-words">{about(r.student)}. {t("people.studentId")}: {r.student.admission_no}</DialogDescription>
      </DialogHeader>
      <div className="grid gap-2">
        <StateBadge state={r.state} />
        {r.number && <p className="text-lg font-bold tabular-nums">{r.number}</p>}
        <p className="text-sm text-muted-foreground tabular-nums">{t("desk.askedBy", { name: r.asked_by })}, {when(r.created_at)}</p>
        {r.decided_by && r.decided_at && <p className="text-sm text-muted-foreground tabular-nums">{t("desk.decidedBy", { state: t(`desk.certState.${r.state}`), name: r.decided_by })}, {when(r.decided_at)}</p>}
      </div>
      <div className="min-w-0 rounded-xl border p-4">
        <h3 className="text-sm text-muted-foreground">{r.kind === "TC" ? t("desk.reasonLeaving") : t("desk.purpose")}</h3>
        <p className="break-words whitespace-pre-line">{r.purpose}</p>
      </div>
      {r.note && <div className="min-w-0 rounded-xl border p-4 break-words"><p className="text-sm text-muted-foreground">{t("parents.reason")}</p><p className="whitespace-pre-line">{r.note}</p></div>}
      {r.dues_reason && <div className="min-w-0 rounded-xl border border-dashed p-4 break-words"><p className="text-sm text-muted-foreground">{t("desk.duesReason")}</p><p className="whitespace-pre-line">{r.dues_reason}</p></div>}
      {page.data?.fees_open && <p className="rounded-xl bg-black p-4 font-semibold text-white">{t("desk.feesOpen", { name })}</p>}
      <div className="flex flex-wrap gap-2">
        {waits && (r.kind !== "TC" || issuesTc(me)) && <Button className="h-11" disabled={r.kind === "TC" && page.isPending} onClick={askIssue}><FileBadge aria-hidden /> {t("desk.issue")}</Button>}
        {waits && (r.kind !== "TC" || issuesTc(me)) && <Button variant="outline" className="h-11" onClick={askRefuse}><X aria-hidden /> {t("desk.refuse")}</Button>}
        {r.state === "ISSUED" && <Button variant="outline" className="h-11" onClick={() => void onPrint(r.id)}><Printer aria-hidden /> {t("desk.print")}</Button>}
        {r.state === "ISSUED" && <Button variant="outline" className="h-11" disabled={pdf.isPending} onClick={() => pdf.mutate()}><FileDown aria-hidden /> {t("app.pdf")}</Button>}
      </div>
      <FormError error={pdf.error} />
      <AskDialog ask={ask} onClose={() => setAsk(null)} />
    </>
  );
}

function DuesFields({ name }: { name: string }) {
  const { t } = useTranslation();
  return (
    <>
      <p className="font-semibold">{t("desk.feesOpen", { name })}</p>
      <AreaField label={`${t("desk.duesReason")} *`} help={t("desk.duesReasonHelp")} name="dues" maxLength={NOTE_MAX} required />
    </>
  );
}

/** Who, which certificate, and what for. The form has `student`, `kind`, `purpose` and, when the server asks, `dues`. */
function MakeFields({ tc, student: first, kind: fixed }: { tc: boolean; student?: Student; kind?: Kind }) {
  const { t } = useTranslation();
  const [student, setStudent] = useState<Student | null>(first ?? null);
  const [kind, setKind] = useState<Kind>(fixed ?? "BONAFIDE");
  const kinds = KINDS.filter((k) => k !== "TC" || tc);
  return (
    <>
      {student ? (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border p-4">
          <p className="min-w-0 break-words">
            <b className="text-base">{student.name}</b>
            <span className="block text-sm text-muted-foreground tabular-nums">{student.student_id}{student.class_name && `, ${t("people.class")} ${student.class_name}-${student.section_name}`}</span>
          </p>
          <input type="hidden" name="student" value={student.id} />
          {!first && <Button type="button" variant="outline" className="h-11" autoFocus onClick={() => setStudent(null)}><UserRoundPen aria-hidden /> {t("studentLeave.otherStudent")}</Button>}
        </div>
      ) : <FindStudent onChoose={setStudent} />}
      {fixed ? <input type="hidden" name="kind" value={fixed} /> : (
        <SelectField label={t("desk.which")} name="kind" value={kind} onChange={(e) => setKind(e.target.value as Kind)}>
          {kinds.map((k) => <NativeSelectOption key={k} value={k}>{t(`desk.certKind.${k}`)}</NativeSelectOption>)}
        </SelectField>
      )}
      {kind === "TC" ? (
        <>
          <Field label={`${t("desk.reasonLeaving")} *`} help={t("desk.reasonLeavingHelp")} name="purpose" maxLength={PURPOSE_MAX} required />
          <p className="font-semibold">{t("desk.issueTcText", { name: student?.name ?? "" })}</p>
          <AreaField label={t("desk.duesReason")} help={t("desk.duesReasonHelp")} name="dues" maxLength={NOTE_MAX} rows={2} />
        </>
      ) : <Field label={`${t("desk.purpose")} *`} help={t("desk.purposeHelp")} name="purpose" maxLength={PURPOSE_MAX} required />}
    </>
  );
}

/** "Issue TC" in the list of students: the same as Make a certificate, with the student and the kind chosen. */
export function useIssueTc() {
  const { t } = useTranslation();
  const me = useMe();
  const reload = useReload();
  return (student: Student, done?: () => void): Ask => {
    const client_id = crypto.randomUUID();
    return {
      title: t("desk.issueTcAsk", { name: student.name }), fields: <MakeFields tc={issuesTc(me)} student={student} kind="TC" />, yes: t("desk.issueTc"), danger: true, said: t("desk.issueTc"),
      run: (f) => get(school.POST("/api/v1/certificates", {
        body: { client_id, student_id: student.id, kind: "TC", purpose: f.get("purpose") as string, dues_reason: (f.get("dues") as string) || null },
      })).finally(() => void reload()),
      done,
    };
  };
}

// ── On paper ────────────────────────────────────────────────────────────────

/** One certificate as printed, in English and in Hindi, with the school on top. Never on the screen. */
function Printed({ p }: { p: Page }) {
  const { t, i18n } = useTranslation();
  const brand = useMe().school;
  const en = i18n.getFixedT("en");
  const hi = i18n.getFixedT("hi");
  const parents = p.parents.map((x) => x.name).join(", ");
  const facts = {
    name: p.student.name, relation: parents ? en("desk.printChildOf", { names: parents }) : "", admission: p.student.admission_no, birth: day(p.date_of_birth),
    class: p.last_class ?? "—", year: p.last_year ?? "—",
  };
  const hiFacts = { ...facts, name: p.student.name_hi ?? p.student.name, relation: parents ? hi("desk.printChildOf", { names: parents }) : "" };
  const issued = day(p.decided_at);
  const text = (f: typeof en, v: typeof facts) => (p.kind === "BONAFIDE" ? f("desk.printBonafide", v) : f("desk.printCharacter", v));
  return (
    <div className="p-[14mm] text-[11pt] leading-relaxed">
      <header className="mb-[6mm] flex items-center gap-[4mm] border-b-2 border-black pb-[4mm]">
        {brand.logo && <img src={brand.logo} alt="" className="size-[18mm] shrink-0 object-contain" />}
        <div className="min-w-0">
          <p className="text-[16pt] leading-tight font-bold">{p.school.name}</p>
          {p.school.name_hi && <p className="text-[14pt] leading-tight" lang="hi">{p.school.name_hi}</p>}
          <p>{[p.school.address, p.school.district, p.school.board].filter(Boolean).join(", ")}</p>
        </div>
      </header>
      <h1 className="text-center text-[15pt] font-bold uppercase">{en(`desk.printTitle.${p.kind}`)}</h1>
      <p className="text-center text-[13pt]" lang="hi">{hi(`desk.printTitle.${p.kind}`)}</p>
      <p className="mt-[4mm] flex justify-between tabular-nums">
        <span>{en("desk.printNo", { number: p.number ?? "" })}</span>
        <span>{en("desk.printDate", { day: issued })}</span>
      </p>
      {p.kind === "TC" ? (
        <table className="mt-[6mm] w-full border-collapse">
          <tbody>
            {[
              ["name", `${p.student.name}${p.student.name_hi ? ` / ${p.student.name_hi}` : ""}`],
              ["parents", p.parents.map((x) => `${t(`relation.${x.relation}`, x.relation)}: ${x.name}`).join(", ") || "—"],
              ["admission", p.student.admission_no],
              ["birth", day(p.date_of_birth)],
              ["admitted", day(p.admitted_on)],
              ["lastClass", [p.last_class, p.last_year].filter(Boolean).join(", ") || "—"],
              ["left", day(p.left_on ?? p.decided_at)],
              ["reason", p.purpose],
              ["conduct", `${en("desk.tcRows.conductGood")} / ${hi("desk.tcRows.conductGood")}`],
            ].map(([k, v], i) => (
              <tr key={k} className="border border-black">
                <td className="w-[10mm] border border-black px-[2mm] py-[1.5mm] align-top tabular-nums">{number(i + 1)}</td>
                <td className="w-[70mm] border border-black px-[2mm] py-[1.5mm] align-top">{en(`desk.tcRows.${k}`)}<br /><span lang="hi">{hi(`desk.tcRows.${k}`)}</span></td>
                <td className="border border-black px-[2mm] py-[1.5mm] align-top break-words">{v}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <>
          <p className="mt-[8mm]">{text(en, facts)}</p>
          <p className="mt-[4mm]" lang="hi">{text(hi, hiFacts)}</p>
          <p className="mt-[4mm]">{en("desk.printPurpose", { purpose: p.purpose })}</p>
        </>
      )}
      <footer className="mt-[24mm] flex justify-between">
        <p>{en("desk.seal")}<br /><span lang="hi">{hi("desk.seal")}</span></p>
        <p className="text-right">{en("desk.signature")}<br /><span lang="hi">{hi("desk.signature")}</span></p>
      </footer>
    </div>
  );
}
