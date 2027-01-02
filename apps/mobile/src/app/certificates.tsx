import { get, keepClientId, localName, when, type Schema } from "@vidya/shared";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { uuid } from "expo";
import { router, useLocalSearchParams } from "expo-router";
import Plus from "lucide-react-native/icons/plus";
import Send from "lucide-react-native/icons/send";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { StyleSheet, View } from "react-native";
import { api } from "@/api";
import { c } from "@/colors";
import { useAsk } from "@/homework";
import { PdfButton } from "@/PdfButton";
import { useMe } from "@/session";
import { TopBar } from "@/TopBar";
import { Box, Button, Choice, ErrorLine, Field, Heading, Loading, Popup, Problem, Screen, T, usePull } from "@/ui";

// Certificates of my children: ask for a Bonafide, a character certificate or the TC, and see what became of it. The office issues
// them, and the family collects them there. With `form` a new request. Plan and rules: docs/CERTIFICATES.md

type Child = Schema["ChildCertificates"];
type One = Schema["FamilyCertificate"];
type Kind = Schema["CertificateKind"];

const KINDS: Kind[] = ["BONAFIDE", "CHARACTER", "TC"];
const PURPOSE_MAX = 200;

const loadMine = () => get(api.GET("/api/v1/me/certificates"));
const useMine = () => useQuery({ queryKey: ["certificates"], queryFn: loadMine });

export default function CertificatesPage() {
  const { form } = useLocalSearchParams<{ form?: string }>();
  return form ? <AskForm /> : <Mine />;
}

function Mine() {
  const { t } = useTranslation();
  const me = useMe();
  const q = useMine();
  const [back, setBack] = useState<One | null>(null);
  const d = q.data;
  return (
    <Screen row={<TopBar />} title={t("desk.certTitle")} refreshControl={usePull(q.refetch)}>
      <T color={c.muted}>{t("desk.certIntro")}</T>
      {q.isPending ? <Loading /> : !d ? <Problem error={q.error} retry={() => void q.refetch()} /> : (
        <>
          <ErrorLine error={q.error} />
          {me.modules.includes("CERTIFICATES") && d.some((x) => x.kinds.length > 0) && <Button icon={Plus} text={t("desk.ask")} onPress={() => router.push({ pathname: "/certificates", params: { form: "new" } })} />}
          {!d.length && <Box><T>{t("home.noChildren")}</T></Box>}
          {d.map((child) => (
            <View key={child.id} style={s.part}>
              <Heading>{localName(child)}</Heading>
              {!child.kinds.includes("BONAFIDE") && <T color={c.muted}>{t("desk.childLeft", { name: localName(child) })}</T>}
              {child.certificates.length ? child.certificates.map((x) => <Certificate key={x.id} x={x} onBack={() => setBack(x)} />) : <T>{t("desk.noCertificates")}</T>}
            </View>
          ))}
        </>
      )}
      {back && <TakeBack key={back.id} x={back} onClose={() => setBack(null)} />}
    </Screen>
  );
}

function Certificate({ x, onBack }: { x: One; onBack: () => void }) {
  const { t } = useTranslation();
  return (
    <Box>
      <T kind="strong">{t(`desk.certKind.${x.kind}`)}</T>
      <T kind="small" color={c.muted}>{t(`desk.certState.${x.state}`)}</T>
      {x.state === "ISSUED" && x.number && <T kind="strong">{t("desk.readyCollect", { number: x.number })}</T>}
      {x.state === "ISSUED" && <PdfButton link={() => get(api.POST("/api/v1/me/certificates/{id}/pdf-link", { params: { path: { id: x.id } } }))} />}
      <T>{x.purpose}</T>
      {!!x.note && (
        <View style={s.note} accessible>
          <T kind="strong">{t("desk.schoolWrote", { note: x.note })}</T>
        </View>
      )}
      <T kind="small" color={c.muted}>{t("desk.askedOn", { day: when(x.created_at) })}</T>
      {x.may_take_back && <Button kind="quiet" text={t("desk.takeBack")} onPress={onBack} />}
    </Box>
  );
}

function AskForm() {
  const { t } = useTranslation();
  const q = useMine();
  return (
    <Screen row={<TopBar />} title={t("desk.ask")}>
      {q.data ? <Form all={q.data} /> : q.isError ? <Problem error={q.error} retry={() => void q.refetch()} /> : <Loading />}
    </Screen>
  );
}

function Form({ all }: { all: Child[] }) {
  const { t } = useTranslation();
  const client = useQueryClient();
  const children = all.filter((x) => x.kinds.length > 0);
  const [chosen, setChild] = useState<number | undefined>();
  const [chosenKind, setKind] = useState<Kind>("BONAFIDE");
  const [purpose, setPurpose] = useState("");
  const [missing, setMissing] = useState(false);
  const sent = useRef<{ student_id: number; kind: Kind; purpose: string; client_id: string }>(undefined);
  // Where there is only one, nobody has to choose
  const child = children.length === 1 ? children[0] : children.find((x) => x.id === chosen);
  // A child who has left gets no Bonafide, and a TC only once
  const kinds = KINDS.filter((k) => !child || child.kinds.includes(k));
  const kind = kinds.includes(chosenKind) ? chosenKind : kinds[0]!;
  const m = useMutation({
    mutationFn: () => {
      // A lost answer and a second press are one request on the server
      sent.current = keepClientId(sent.current, { student_id: child!.id, kind, purpose: purpose.trim() }, uuid.v4);
      return get(api.POST("/api/v1/me/certificates", { body: sent.current }));
    },
    onSettled: () => void client.invalidateQueries({ queryKey: ["certificates"] }),
  });
  const { question, free } = useAsk(!m.isSuccess && !!purpose.trim(), m.isPending);
  const send = () => m.mutate(undefined, { onSuccess: () => { free(); router.back(); } });
  const edit = <V,>(set: (v: V) => void) => (v: V) => { if (m.isPending) return; if (m.isError) m.reset(); setMissing(false); set(v); };
  if (!children.length) return <Box><T>{t("home.noChildren")}</T></Box>;
  return (
    <>
      <Box>
        <T kind="small" style={s.strong}>{t("studentLeave.child")}</T>
        {children.length === 1 ? <T kind="heading">{localName(child!)}</T> : (
          <View style={s.choices} accessibilityRole="radiogroup">
            {children.map((x) => <Choice key={x.id} text={localName(x)} on={x === child} onPress={() => edit(setChild)(x.id)} />)}
          </View>
        )}
      </Box>
      <Box>
        <T kind="small" style={s.strong}>{t("desk.which")}</T>
        <View style={s.choices} accessibilityRole="radiogroup">
          {kinds.map((k) => <Choice key={k} text={t(`desk.certKind.${k}`)} on={kind === k} onPress={() => edit(setKind)(k)} />)}
        </View>
        {kind === "TC" && <T kind="strong">{t("desk.tcWarning")}</T>}
      </Box>
      <Box>
        <Field
          label={t(kind === "TC" ? "desk.purposeTc" : "desk.purpose")} help={t("desk.purposeHelp")} value={purpose} onChangeText={edit(setPurpose)}
          maxLength={PURPOSE_MAX} autoCapitalize="sentences" autoCorrect multiline style={s.long}
        />
      </Box>
      <ErrorLine error={missing ? t(child ? "error.purpose_needed" : "studentLeave.child") : m.error} />
      <Button icon={Send} text={t("desk.askSend")} busy={m.isPending} onPress={() => (child && purpose.trim() ? send() : setMissing(true))} />
      {question}
    </>
  );
}

function TakeBack({ x, onClose }: { x: One; onClose: () => void }) {
  const { t } = useTranslation();
  const client = useQueryClient();
  const m = useMutation({
    mutationFn: () => get(api.PUT("/api/v1/me/certificates/{id}/cancel", { params: { path: { id: x.id } } })),
    onSettled: () => void client.invalidateQueries({ queryKey: ["certificates"] }),
  });
  return (
    <Popup open title={t("desk.takeBack")} onClose={() => !m.isPending && onClose()}>
      <T kind="strong">{t(`desk.certKind.${x.kind}`)}</T>
      <ErrorLine error={m.error} />
      <Button kind="danger" text={t("desk.takeBack")} busy={m.isPending} onPress={() => m.mutate(undefined, { onSuccess: onClose })} />
      <Button kind="quiet" text={t("leave.keep")} onPress={() => !m.isPending && onClose()} />
    </Popup>
  );
}

const s = StyleSheet.create({
  part: { gap: 14 },
  strong: { fontWeight: "600" },
  choices: { flexDirection: "row", flexWrap: "wrap", gap: 10 },
  long: { minHeight: 90, textAlignVertical: "top" },
  note: { borderLeftWidth: 3, borderColor: c.ink, paddingLeft: 12 },
});
