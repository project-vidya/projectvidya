import { dayText, rupees } from "@vidya/shared";
import { useMutation, useQuery } from "@tanstack/react-query";
import { FileDown, Printer } from "lucide-react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { useParams } from "react-router";
import { get, saveFile, school, type Schema } from "@/api";
import { Heading } from "@/common/DataTable";
import { FormError, Load } from "@/common/states";
import { Button } from "@/components/ui/button";
import { localName, when } from "@/i18n";
import { usePeriod } from "./Fees";
import { BackTo } from "./PayParts";
import { useMe } from "./session";

// A receipt, on the screen, on paper and as a PDF that the server makes, in English or Hindi

function Paper({ r }: { r: Schema["Receipt"] }) {
  const { t } = useTranslation();
  const me = useMe();
  const period = usePeriod();
  return (
    <article className="grid gap-5 text-black">
      <header className="grid gap-1 border-b pb-4">
        <p className="text-xl font-bold">{localName(me.school)}</p>
        <p className="text-lg font-semibold">{t("fees.receiptTitle")} {r.receipt_no}</p>
        {r.cancelled_at && <p className="text-lg font-bold">{t("fees.receiptCancelled", { when: when(r.cancelled_at) })}</p>}
      </header>
      <dl className="grid grid-cols-[10rem_minmax(0,1fr)] gap-x-4 gap-y-2">
        <dt className="text-muted-foreground">{t("people.name")}</dt><dd className="font-semibold">{localName(r)}</dd>
        <dt className="text-muted-foreground">{t("fees.admissionNo")}</dt><dd className="tabular-nums">{r.admission_no}</dd>
        {r.section_name && <><dt className="text-muted-foreground">{t("people.class")}</dt><dd>{r.section_name}</dd></>}
        <dt className="text-muted-foreground">{t("fees.paidOn")}</dt><dd className="tabular-nums">{dayText(r.paid_on)}</dd>
        <dt className="text-muted-foreground">{t("fees.mode")}</dt><dd>{t(`fees.modes.${r.mode}`)}{r.reference && ` · ${r.reference}`}</dd>
        {r.received_by && <><dt className="text-muted-foreground">{t("fees.takenBy")}</dt><dd>{r.received_by}</dd></>}
      </dl>
      <table className="w-full border-collapse">
        <thead>
          <tr className="border-b text-left"><th className="py-2">{t("fees.head")}</th><th className="py-2 text-right">{t("fees.amount")}</th></tr>
        </thead>
        <tbody>
          {r.lines.map((l, i) => (
            <tr key={i} className="border-b">
              <td className="py-2">{localName({ name: l.head, name_hi: l.head_hi })} · {period(l)}{l.late_fee > 0 && <span className="block text-sm text-muted-foreground">{t("fees.lateIn", { fee: rupees(l.late_fee) })}</span>}</td>
              <td className="py-2 text-right tabular-nums">{rupees(l.amount)}</td>
            </tr>
          ))}
        </tbody>
        <tfoot>
          <tr><th className="py-2 text-left">{t("fees.total")}</th><th className="py-2 text-right text-lg tabular-nums">{rupees(r.amount)}</th></tr>
        </tfoot>
      </table>
    </article>
  );
}

/** The receipt as a PDF, made by the server with the logo. */
function PdfButtons({ r }: { r: Schema["Receipt"] }) {
  const { t } = useTranslation();
  const m = useMutation({
    mutationFn: async (lang: "en" | "hi") => {
      const call = school.GET("/api/v1/fee-receipts/{id}/pdf", { params: { path: { id: r.id }, query: { lang } }, parseAs: "blob" });
      const pdf = await get(call as Promise<{ data?: Blob; error?: unknown; response: Response }>);
      saveFile(pdf, `${r.receipt_no.replace(/[^A-Za-z0-9-]+/g, "_")}-${lang}.pdf`);
    },
  });
  return (
    <>
      <Button variant="outline" size="lg" disabled={m.isPending} onClick={() => m.mutate("en")}><FileDown aria-hidden /> {t("app.pdfEnglish")}</Button>
      <Button variant="outline" size="lg" disabled={m.isPending} onClick={() => m.mutate("hi")}><FileDown aria-hidden /> {t("app.pdfHindi")}</Button>
      <FormError error={m.error} />
    </>
  );
}

export function FeeReceiptPage() {
  const { t } = useTranslation();
  const id = Number(useParams().id) || 0;
  const q = useQuery({ queryKey: ["admin", "fees", "receipt", id], queryFn: () => get(school.GET("/api/v1/fee-receipts/{id}", { params: { path: { id } } })) });
  return (
    <Load q={q}>
      {(r) => (
        <>
          <BackTo to={`/admin/fees/students/${r.student_id}`}>{localName(r)}</BackTo>
          <Heading title={`${t("fees.receiptTitle")} ${r.receipt_no}`} text={t("fees.toPayNow", { amount: rupees(r.to_pay_today) })}>
            <div className="flex flex-wrap gap-2">
              <Button size="lg" onClick={() => window.print()}><Printer aria-hidden /> {t("app.print")}</Button>
              <PdfButtons r={r} />
            </div>
          </Heading>
          {r.cancelled_at && r.cancel_reason && <p className="rounded-xl bg-black p-5 text-white">{t("fees.cancelReason", { reason: r.cancel_reason })}</p>}
          <div className="w-full max-w-[210mm] min-w-0 justify-self-center rounded-xl border p-4 sm:p-[12mm]"><Paper r={r} /></div>
          {/* The same once more, outside of the page: `data-print` in index.css hides everything else when printing */}
          {createPortal(<div data-print="page" className="hidden bg-white p-[12mm] text-black print:block"><Paper r={r} /></div>, document.body)}
        </>
      )}
    </Load>
  );
}
