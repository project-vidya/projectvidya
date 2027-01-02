import { Failure, dayText, get, localName, monthText, periodMonths, rupees, type Schema } from "@vidya/shared";
import { useQuery } from "@tanstack/react-query";
import { router, useLocalSearchParams } from "expo-router";
import ChevronRight from "lucide-react-native/icons/chevron-right";
import { useTranslation } from "react-i18next";
import { StyleSheet, View } from "react-native";
import { api } from "@/api";
import { c } from "@/colors";
import { icons } from "@/icons";
import { PdfButton } from "@/PdfButton";
import { ChildSwitch, useChosenChild } from "@/Today";
import { TopBar } from "@/TopBar";
import { Box, ErrorLine, Heading, Loading, Picture, Press, Problem, Rise, Screen, Shine, T, black, usePull } from "@/ui";

// Fees of a child of mine: what is open, the late fee, and the receipts. Paying in the app is not built: the school takes it at its
// fee desk. Plan: docs/FEES.md

type Due = Schema["DueView"];

/** A school that does not keep its fees here, or no more: nothing to show. */
const off = (e: unknown) => {
  if (e instanceof Failure && (e.code === "module_off" || e.code === "not_found")) return null;
  throw e;
};
export const loadMyFees = (student: number) => get(api.GET("/api/v1/me/fees", { params: { query: { student } } })).catch(off);
const loadReceipt = (id: number) => get(api.GET("/api/v1/me/fee-receipts/{id}", { params: { path: { id } } }));

export function usePeriod() {
  const { t } = useTranslation();
  return (d: Pick<Due, "cycle" | "period_start">) => {
    const months = periodMonths(d.cycle, d.period_start);
    return months ? months.map(monthText).join(" - ") : t(`fees.cycle.${d.cycle}`);
  };
}

/** The fees of the chosen child. With `receipt` one receipt. */
export default function Fees() {
  const { receipt } = useLocalSearchParams<{ receipt?: string }>();
  return receipt ? <OneReceipt key={receipt} id={Number(receipt)} /> : <All />;
}

function All() {
  const { t } = useTranslation();
  const child = useChosenChild();
  const period = usePeriod();
  const id = child?.id ?? 0;
  const q = useQuery({ queryKey: ["fees", "mine", id], queryFn: () => loadMyFees(id), enabled: !!child, refetchOnMount: "always" });
  const d = q.data;
  // The late fee that comes next: of the first due that is not late yet
  const coming = d?.dues.find((x) => !x.late && x.late_fee_after > 0);
  return (
    <Screen row={<TopBar />} title={t("home.fees")} refreshControl={usePull(q.refetch)}>
      <ChildSwitch />
      {q.isPending ? <Loading /> : q.isError && d === undefined ? <Problem error={q.error} retry={() => void q.refetch()} /> : !d ? (
        <Empty text={t("fees.notKept")} />
      ) : (
        <>
          <ErrorLine error={q.error} />
          <View style={[black, s.top]}>
            <Shine />
            <T kind="small" color={c.line}>{t("fees.toPayOf", { name: localName(d) })}</T>
            <T color={c.white} numberOfLines={1} adjustsFontSizeToFit style={s.big}>{rupees(d.to_pay.now)}</T>
            {d.to_pay.last_day && <T color={c.white}>{t(d.to_pay.late ? "fees.wasDue" : "fees.dueBy", { date: dayText(d.to_pay.last_day) })}</T>}
            {d.to_pay.late_fee > 0 && <T color={c.white}>{t("fees.lateIn", { fee: rupees(d.to_pay.late_fee) })}</T>}
            {coming && <T color={c.line}>{t("fees.lateAfter", { fee: rupees(coming.late_fee_after), date: dayText(coming.last_day) })}</T>}
            {d.to_pay.next_on && d.to_pay.next_amount != null && <T color={c.line}>{t("fees.next", { amount: rupees(d.to_pay.next_amount), date: dayText(d.to_pay.next_on) })}</T>}
            <T kind="small" color={c.line}>{t("fees.payAtSchool")}</T>
          </View>
          <View style={s.part}>
            <Heading>{t("fees.dues")}</Heading>
            {d.dues.length ? (
              <Box>
                {d.dues.map((x) => (
                  <View key={x.id} style={s.line} accessible>
                    <View style={s.fill}>
                      <T kind="strong">{localName({ name: x.head, name_hi: x.head_hi })}</T>
                      <T kind="small" color={c.muted}>{period(x)} · {t(x.late ? "fees.wasDue" : "fees.dueBy", { date: dayText(x.last_day) })}</T>
                      {x.late_fee > 0 && <T kind="small" color={c.muted}>{t("fees.lateIn", { fee: rupees(x.late_fee) })}</T>}
                    </View>
                    <T kind="strong">{rupees(x.to_pay)}</T>
                  </View>
                ))}
              </Box>
            ) : <Box><T color={c.muted}>{t("fees.nothingToPay")}</T></Box>}
          </View>
          <View style={s.part}>
            <Heading>{t("fees.receipts")}</Heading>
            {d.receipts.length ? d.receipts.map((r, i) => (
              <Rise key={r.id} at={Math.min(i, 6)}>
                <Press onPress={() => router.push({ pathname: "/fees", params: { receipt: r.id } })} style={s.row}>
                  <View style={s.fill}>
                    <T kind="strong">{r.receipt_no}</T>
                    <T kind="small" color={c.muted}>{dayText(r.paid_on)} · {t(`fees.modes.${r.mode}`)}{r.cancelled ? ` · ${t("fees.cancelled")}` : ""}</T>
                  </View>
                  <T kind="strong">{rupees(r.amount)}</T>
                  <ChevronRight size={20} color={c.muted} />
                </Press>
              </Rise>
            )) : <Box><T color={c.muted}>{t("fees.noReceipts")}</T></Box>}
          </View>
        </>
      )}
    </Screen>
  );
}

function Empty({ text }: { text: string }) {
  return (
    <View style={s.empty}>
      <Picture of={icons.fees} style={s.picture} />
      <T color={c.muted} style={s.center}>{text}</T>
    </View>
  );
}

function OneReceipt({ id }: { id: number }) {
  const { t } = useTranslation();
  const period = usePeriod();
  const q = useQuery({ queryKey: ["fees", "receipt", id], queryFn: () => loadReceipt(id) });
  const r = q.data;
  return (
    <Screen row={<TopBar />} title={t("fees.receipt")} refreshControl={usePull(q.refetch)}>
      {q.isPending ? <Loading /> : !r ? <Problem error={q.error} retry={() => void q.refetch()} /> : (
        <>
          <View style={[black, s.top]}>
            <Shine />
            <T kind="small" color={c.line}>{t("fees.receiptTitle")}</T>
            <T kind="heading" color={c.white}>{r.receipt_no}</T>
            <T color={c.white} style={s.big}>{rupees(r.amount)}</T>
            <T color={c.white}>{localName(r)} · {dayText(r.paid_on)} · {t(`fees.modes.${r.mode}`)}</T>
            {r.cancelled_at && <T kind="strong" color={c.white}>{t("fees.receiptCancelledShort")}</T>}
          </View>
          <Box>
            {r.lines.map((l, i) => (
              <View key={i} style={s.line} accessible>
                <View style={s.fill}>
                  <T kind="strong">{localName({ name: l.head, name_hi: l.head_hi })}</T>
                  <T kind="small" color={c.muted}>{period(l)}{l.late_fee > 0 ? ` · ${t("fees.lateIn", { fee: rupees(l.late_fee) })}` : ""}</T>
                </View>
                <T kind="strong">{rupees(l.amount)}</T>
              </View>
            ))}
          </Box>
          <PdfButton link={(lang) => get(api.POST("/api/v1/me/fee-receipts/{id}/pdf-link", { params: { path: { id }, query: { lang } } }))} />
        </>
      )}
    </Screen>
  );
}

const s = StyleSheet.create({
  fill: { flex: 1 },
  part: { gap: 12 },
  top: { borderRadius: 32, padding: 22, gap: 6, overflow: "hidden" },
  big: { fontSize: 36, lineHeight: 50, fontWeight: "700" },
  line: { flexDirection: "row", alignItems: "center", gap: 12, paddingVertical: 10 },
  row: { minHeight: 76, borderRadius: 28, borderCurve: "continuous", borderWidth: 1, borderColor: c.line, backgroundColor: c.white, paddingHorizontal: 20, paddingVertical: 12, flexDirection: "row", alignItems: "center", gap: 12 },
  empty: { alignItems: "center", gap: 12, paddingVertical: 40 },
  picture: { width: 88, height: 88 },
  center: { textAlign: "center" },
});
